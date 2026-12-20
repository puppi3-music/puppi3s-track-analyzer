//! `stems --make` (2.1 stems, Phase 5-3; docs/notes/stems.md "Stems made for Traktor"): our stem files written where
//! Traktor 4 looks for a track's generated stems (`<stems folder>/<shard>/<ID>.stem.mp4`, ID from its AUDIO_ID:
//! library::stems) and the track's "has stems" flag set. Tracks with no stem file get one; with --replace-traktors
//! so do those whose stem file is Traktor's own (no maker tag), each original moved to `Stems backup/` beside the
//! stems folder first, kept until `--keep`. NUO Stems' files and ours are never touched. Stems not made yet are made
//! first (as Make stems makes them: while Traktor is closed unless --run-anyway); the stem files and flags are written
//! only while Traktor is closed, the run waiting for it. One run is one undo (`stems --undo`): our files deleted (one
//! changed since kept), the originals moved back, and only the flags this run set cleared.

use super::stemcache::{self, fail, Quality};
use super::stems::{rename, scan, target, LAST, BACKUP_PREFIX};
use super::webread::{obj, s};
use super::*;
use library::stems as st;
use std::collections::HashSet;

/// A line of the answer: on stdout, or in a page's job in its log.
macro_rules! say {
    ($($t:tt)*) => {{
        let m = format!($($t)*);
        if host::job_mode() { host::log(&m) } else { println!("{m}") }
    }};
}

/// Where the originals a run replaced wait, beside the stems folder, in the same shard folders.
pub(crate) const BACKUP_DIR: &str = "Stems backup";
/// About how many bytes a minute of a stem file takes: five streams at 320 kbps.
const BYTES_PER_MINUTE: f64 = 5.0 * 320.0 * 1000.0 / 8.0 * 60.0;

/// About how long measuring one stem file against its track takes (`stems --sound`), before the run has its own pace.
const SOUND_SECS: f64 = 1.3;

/// The tracks a run has stems for and hasn't written yet, for the panel's player (stemcache::for_player): it plays
/// these, as four, while the run waits for Traktor to close. Saved again every few seconds while the run waits and at
/// each track; removed when the run ends. One not saved for WAITING_ALIVE_SECS is a run that's gone.
pub(crate) const WAITING: &str = "stems-waiting.json";
pub(crate) const WAITING_ALIVE_SECS: u64 = 120;

/// The run's waiting list: `tracks` (each its place in the run and its stems' cache key), those before `from` done.
struct Waiting {
    tracks: Vec<(usize, String, ::stems::Key)>,
    from: std::cell::Cell<usize>,
}

impl Waiting {
    fn save(&self) {
        let l: Vec<Json> = self.tracks.iter().filter(|t| t.0 >= self.from.get()).map(|(_, p, k)| obj(vec![("path", s(p)), ("audio", s(&k.audio)),
            ("model", s(&k.model)), ("model_sha", s(&k.model_sha)), ("overlap", Json::Int(k.overlap as i64)), ("add_up", Json::Bool(k.add_up))])).collect();
        let _ = std::fs::write(host::home().join(WAITING), pyjson::dumps_indent_n(&obj(vec![("tracks", Json::List(l))]), false, 1));
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(host::home().join(WAITING));
    }
}

/// Who made a stem file, by its encoder tag (`©too`): Traktor's own have none.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Maker {
    Traktor,
    Nuo,
    Ours,
    /// another app's, or a file whose tags can't be read: left alone
    Other,
}

pub(crate) fn maker(f: &Path) -> Maker {
    let Ok(Some(t)) = tags::TagFile::open(f, false) else { return Maker::Other };
    let too = t.raw_first("\u{a9}too").ok().flatten().unwrap_or_default();
    let too = too.trim();
    if too.is_empty() {
        Maker::Traktor
    } else if ::stems::stemfile::is_ours(f) {
        Maker::Ours
    } else if too.contains("\"nuoStemsVersion\"") {
        Maker::Nuo
    } else {
        Maker::Other
    }
}

pub(crate) fn backup_dir(root: &Path) -> PathBuf {
    root.parent().unwrap_or(root).join(BACKUP_DIR)
}

fn backup_of(root: &Path, id: &str) -> PathBuf {
    backup_dir(root).join(st::shard_of_id(id).unwrap_or_default()).join(format!("{id}{}", st::STEM_EXT))
}

/// A track the run writes a stem file for.
struct Todo {
    path: String,
    id: String,
    audio_id: Option<String>,
    target: PathBuf,
    /// Traktor's own stem file is there: moved to the backup first
    replace: bool,
}

/// What the collection's tracks have, for the plan, the page and the words.
#[derive(Default)]
struct Counts {
    fill: usize,
    replace: usize,
    traktor: usize,
    nuo: usize,
    ours: usize,
    other: usize,
    no_id: usize,
    not_on_disk: usize,
    /// in Traktor's samples or recordings folders (`skip_folders`): one-shots and sets, no stems wanted
    in_folders: usize,
    /// an orphan of theirs would be relinked by the fix: that first
    relink: usize,
    /// asked for by name and not in Traktor's collection
    not_in: usize,
}

/// The folders whose tracks get no stems: Traktor's samples (Browser.Dir.Loops) and recordings folders, as the scan
/// leaves them out (2026-12-20, the user: "we shouldn't make stems for tracks in the samples folder").
fn skip_folders(sc: &super::stems::Scan) -> Vec<String> {
    library::find::recording_dirs(&tk::settings(), sc.coll.to_str(), &["Browser.Dir.Recordings".into(), "Browser.Dir.Loops".into()])
        .unwrap_or_default()
}

/// The tracks to write for (the ones asked for, else every track in the collection), in the collection's order;
/// none in `skip` (folders).
fn plan(sc: &super::stems::Scan, asked: Option<&HashSet<String>>, replace: bool, skip: &[String]) -> (Vec<Todo>, Counts) {
    let mut c = Counts::default();
    let relink: HashSet<usize> = sc.check.moves.iter().flat_map(|m| m.entries.iter().copied())
        .chain(sc.check.ambiguous.iter().flat_map(|(_, ms)| ms.iter().flat_map(|m| m.entries.iter().copied()))).collect();
    let mut seen = HashSet::new();
    let mut out = vec![];
    if let Some(a) = asked {
        let have: HashSet<String> = sc.entries.iter().map(|e| library::text::nfc(&e.path)).collect();
        c.not_in = a.iter().filter(|p| !have.contains(*p)).count();
    }
    for (i, e) in sc.entries.iter().enumerate() {
        if asked.is_some_and(|a| !a.contains(&library::text::nfc(&e.path))) {
            continue;
        }
        let Some(id) = &e.id else {
            c.no_id += 1;
            continue;
        };
        if !Path::new(&e.path).is_file() {
            c.not_on_disk += 1;
            continue;
        }
        if skip.iter().any(|d| library::collection::under(&e.path, d, cfg!(windows))) {
            c.in_folders += 1;
            continue;
        }
        if !seen.insert(id.clone()) {
            continue; // one AUDIO_ID on two entries: one stem file
        }
        let t = target(&sc.root, id);
        let todo = |replace| Todo { path: e.path.clone(), id: id.clone(), audio_id: e.audio_id.clone(), target: t.clone(), replace };
        if !t.exists() {
            if relink.contains(&i) {
                c.relink += 1;
            } else {
                c.fill += 1;
                out.push(todo(false));
            }
            continue;
        }
        match maker(&t) {
            Maker::Traktor if replace => {
                c.replace += 1;
                out.push(todo(true));
            }
            Maker::Traktor => c.traktor += 1,
            Maker::Nuo => c.nuo += 1,
            Maker::Ours => c.ours += 1,
            Maker::Other => c.other += 1,
        }
    }
    (out, c)
}

fn plural(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// Waits while Traktor is open (it rewrites collection.nml when it quits, and reads its stems folder): false when
/// stopped while waiting. `beat`: every few seconds while it waits (the waiting list saved again).
fn wait_traktor_closed(beat: &dyn Fn()) -> bool {
    let mut said = false;
    while tk::running_state() == Some(true) {
        beat();
        if !said {
            say!("Traktor is open: the stem files and their flags are written only while it's closed. Waiting for it to quit…");
            said = true;
        }
        for _ in 0..50 {
            if crate::workers::stopped() {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    if said {
        say!("Traktor closed: going on.");
    }
    true
}

/// The run's record (`stems-last.json`, the fix's too: `stems --undo` takes back the last of either), saved after each
/// file so a run cut short can be undone.
fn record(coll: &Path, written: &[PathBuf], replaced: &[(PathBuf, PathBuf)], flagged: &[String]) -> std::io::Result<()> {
    let p = |x: &PathBuf| s(x.display().to_string());
    let rec = obj(vec![("kind", s("make")), ("collection", s(coll.display().to_string())),
                       ("written", Json::List(written.iter().map(p).collect())),
                       ("replaced", Json::List(replaced.iter().map(|(t, b)| Json::List(vec![p(t), p(b)])).collect())),
                       ("flagged", Json::List(flagged.iter().map(|i| s(i)).collect()))]);
    std::fs::write(host::home().join(LAST), pyjson::dumps_indent_n(&rec, false, 1))
}

/// The quality asked for; else Best+ when SW is there, else Best: Fast's stems only when asked for.
fn quality(ns: &Namespace) -> Result<Quality, Error> {
    match text(ns, "quality") {
        "" if stemcache::pick(Quality::BestPlus).is_ok() => Ok(Quality::BestPlus),
        "" if stemcache::pick(Quality::Best).is_ok() => Ok(Quality::Best),
        "" => Err(fail("Stems for Traktor are made at Best+ (BS-RoFormer SW) or Best (SubRoformer): download one on the Setup tab, under \"Stems on the GPU\" (or gpu --download sw). Fast's are rougher: --quality fast makes them anyway.")),
        q if q == stemcache::TRAKTOR => Err(fail("--quality traktor reads the stems Traktor has: for stems made for Traktor, pick fast, best or best+")),
        q => stemcache::quality(q),
    }
}

/// `stems --make`.
pub(crate) fn make(ns: &Namespace, dry: bool) -> Result<Json, Error> {
    let sc = scan(text_opt(ns, "nml"))?;
    tk::refuse_if_tempo_view(&sc.coll)?;
    let replace = truthy(ns, "replace_traktors");
    let (paths, missing) = stemcache::selection(ns)?;
    let asked: Option<HashSet<String>> = (!paths.is_empty() || missing > 0).then(|| paths.iter().map(|p| library::text::nfc(p)).collect());
    // a track named on its own (the player's Make stems for Traktor…) is made wherever it is
    let named = !paths.is_empty() && opt_str(ns, "playlist")?.is_none() && !truthy(ns, "all");
    let skip = if named { vec![] } else { skip_folders(&sc) };
    let (mut todo, c) = plan(&sc, asked.as_ref(), replace, &skip);
    let limit = match number(get(ns, "limit")) {
        Some(n) if n >= 1.0 => Some(n as usize),
        Some(n) => return Err(fail(format!("--limit takes 1 or more, not {n}"))),
        None => None,
    };
    let all = todo.len();
    if let Some(n) = limit {
        todo.truncate(n);
    }
    let q = quality(ns)?;
    let mins = stemcache::minutes(&todo.iter().map(|t| t.path.clone()).collect::<Vec<_>>());
    let bytes = (mins * BYTES_PER_MINUTE) as u64;
    let free = host::free_bytes(&sc.root);
    let mut out: Vec<(String, Json)> = vec![("stems_dir".into(), s(sc.root.display().to_string())),
        ("fill".into(), Json::Int(c.fill as i64)), ("replace".into(), Json::Int(c.replace as i64)),
        ("traktor_own".into(), Json::Int(c.traktor as i64)), ("nuo".into(), Json::Int(c.nuo as i64)), ("ours".into(), Json::Int(c.ours as i64)),
        ("other".into(), Json::Int(c.other as i64)), ("no_audio_id".into(), Json::Int(c.no_id as i64)), ("in_folders".into(), Json::Int(c.in_folders as i64)),
        ("not_on_disk".into(), Json::Int(c.not_on_disk as i64)), ("relink_first".into(), Json::Int(c.relink as i64)),
        ("not_in_collection".into(), Json::Int(c.not_in as i64)),
        ("tracks".into(), Json::Int(todo.len() as i64)), ("left_after".into(), Json::Int((all - todo.len()) as i64)),
        ("quality".into(), s(q.label())), ("bytes".into(), Json::Int(bytes as i64)),
        ("free".into(), free.map_or(Json::Null, |f| Json::Int(f as i64)))];
    say!("Stems for Traktor, into {}:", sc.root.display());
    say!("  {} without a stem file{}", plural(c.fill, "track", "tracks"),
         if c.relink > 0 { format!(" ({} more whose stem file only needs relinking: Fix the links first)", c.relink) } else { String::new() });
    if replace {
        say!("  {} with Traktor's own stems: replaced, each original moved to {} first", plural(c.replace, "track", "tracks"),
             backup_dir(&sc.root).display());
    } else if c.traktor > 0 {
        say!("  {} with Traktor's own stems: kept (--replace-traktors replaces them)", plural(c.traktor, "track", "tracks"));
    }
    if c.nuo + c.ours + c.other > 0 {
        say!("  left alone: {} by NUO Stems, {} by this app, {} by another app", c.nuo, c.ours, c.other);
    }
    if c.no_id + c.not_on_disk > 0 {
        say!("  skipped: {} Traktor hasn't analysed (no AUDIO_ID: load each once in Traktor), {} not on disk", c.no_id, c.not_on_disk);
    }
    if c.not_in > 0 {
        say!("  left out: {} not in Traktor's collection (add {} to Traktor first)", plural(c.not_in, "track", "tracks"),
             if c.not_in == 1 { "it" } else { "them" });
    }
    if c.in_folders > 0 {
        say!("  left out: {} in Traktor's samples or recordings folders (no stems for samples and sets)", plural(c.in_folders, "track", "tracks"));
    }
    if todo.is_empty() {
        say!("Nothing to write.");
        out.extend([("dry_run".into(), Json::Bool(dry)), ("changed".into(), Json::Bool(false))]);
        return Ok(Json::Object(out));
    }
    for t in todo.iter().take(NAMED) {
        say!("    {}{}", library::write::path_name(&t.path), if t.replace { " (in place of Traktor's own)" } else { "" });
    }
    if todo.len() > NAMED {
        say!("    and {} more", todo.len() - NAMED);
    }
    say!("This run: {}{} at {} quality, about {} of stem files{}.", plural(todo.len(), "track", "tracks"),
         if all > todo.len() { format!(" (of {all}: --limit)") } else { String::new() }, q.label(), stemcache::gb(bytes),
         free.map_or(String::new(), |f| format!("; the drive has {} free", stemcache::gb(f))));
    if q == Quality::Fast {
        say!("Fast (SC-Former) stems are the roughest of the three: Best or Best+ are worth the wait for stems you play out.");
    }
    if let Some(f) = free
        && f < bytes + stemcache::KEEP_FREE
    {
        return Err(fail(format!("Not enough space: the stem files take about {} and the drive has {} free; 15 GB should stay free. Pick fewer tracks (--limit).",
                                stemcache::gb(bytes), stemcache::gb(f))));
    }
    // the stems: made first where the cache hasn't got them (Make stems' checks, waits and dry run)
    let mut b = stemcache::new_batch(ns, todo.iter().map(|t| t.path.clone()).collect())?;
    b.quality = q;
    let picked = stemcache::pick(q).map_err(fail)?;
    let opt = separate::Options { add_up: b.add_up, overlap: b.overlap };
    let cache = stemcache::cache();
    let entry_of = |p: &str| ::stems::key(&cache, Path::new(p), &picked.sidecar, &picked.sha, &opt).ok().and_then(|k| cache.has(&k));
    let mut lacking = vec![];
    for t in &todo {
        match entry_of(&t.path) {
            Some(e) if !dry => cache.mark_used(&e),
            Some(_) => {}
            None => lacking.push(t.path.clone()),
        }
    }
    if !lacking.is_empty() {
        say!("{} no {} stems yet: making them first.", plural(lacking.len(), "has", "have"), q.label());
        stemcache::make(ns, b.clone().for_export(lacking))?;
    }
    if dry {
        say!("Dry run: nothing written.");
        out.extend([("dry_run".into(), Json::Bool(true)), ("changed".into(), Json::Bool(true))]);
        return Ok(Json::Object(out));
    }
    let version = super::webjobs::installed_version().unwrap_or_default();
    let mut con = super::db()?;
    let cancel = || crate::workers::stopped();
    crate::workers::STOP.store(false, std::sync::atomic::Ordering::SeqCst);
    crate::workers::catch_ctrl_c();
    let (mut written, mut replaced, mut fills): (Vec<PathBuf>, Vec<(PathBuf, PathBuf)>, Vec<String>) = (vec![], vec![], vec![]);
    let mut skipped: Vec<(String, String)> = vec![];
    let started = std::time::Instant::now();
    let mut stopped = false;
    // the tracks the player plays these stems for until each is written (todo's order: one at a time)
    let wait = Waiting { tracks: todo.iter().enumerate().filter_map(|(i, t)| Some((i, t.path.clone(), entry_of(&t.path)?.key))).collect(),
                         from: 0.into() };
    let beat = || wait.save();
    for (i, t) in todo.iter().enumerate() {
        wait.from.set(i);
        wait.save();
        if cancel() || !wait_traktor_closed(&beat) {
            stopped = true;
            break;
        }
        let name = library::write::path_name(&t.path).to_string();
        // the time left: the files still to write at the pace so far (at first, about 3 s per minute of audio)
        let left = if i > 0 { started.elapsed().as_secs_f64() / i as f64 * (todo.len() - i) as f64 }
                   else { stemcache::minutes(&todo.iter().map(|t| t.path.clone()).collect::<Vec<_>>()) * 3.0 };
        host::progress(i, todo.len(), left);
        let Some(entry) = entry_of(&t.path) else {
            skipped.push((name, format!("it has no {} stems (they couldn't be made: see above)", q.label())));
            continue;
        };
        // what's there now: Traktor or NUO Stems may have made one since the plan
        if t.replace {
            if !t.target.exists() || maker(&t.target) != Maker::Traktor {
                skipped.push((name, "its stem file changed since the plan: left alone".into()));
                continue;
            }
            let b = backup_of(&sc.root, &t.id);
            if b.exists() {
                skipped.push((name, format!("{} holds an earlier original of it: Keep the new stems or undo that run first", b.display())));
                continue;
            }
            if let Err(e) = rename(&t.target, &b) {
                skipped.push((name, format!("couldn't move Traktor's stem file to {}: {e}", b.display())));
                continue;
            }
            replaced.push((t.target.clone(), b));
        } else if t.target.exists() {
            skipped.push((name, "a stem file is there now (made since the plan): left alone".into()));
            continue;
        }
        let track = super::stemexport::track_of(&mut con, &t.path);
        let made = ::stems::stemfile::maker(&version, &picked.sidecar.model, q.label(), &super::stemexport::utc_now(),
                                            t.audio_id.as_deref(), entry.samples, entry.rate);
        let o = ::stems::stemfile::Options { kbps: ::stems::stemfile::KBPS, offset: super::grids::audio_offset(&t.path).unwrap_or(0),
                                            maker: &made, replace: false };
        say!("[{}/{}] writing Traktor's stem file: {name}", i + 1, todo.len());
        host::log(&format!("  → {}", t.target.display()));
        match ::stems::stemfile::write(&::stems::export::Source::Cache(&cache), &entry, &track, &o, &t.target, &cancel) {
            Ok(_) => {
                written.push(t.target.clone());
                if !t.replace {
                    fills.push(t.id.clone());
                }
            }
            Err(e) => {
                // the original back where it was
                // (kept in the record when it can't be moved back, so the undo still can)
                if t.replace
                    && let Some((tg, b)) = replaced.pop()
                    && let Err(x) = std::fs::rename(&b, &tg)
                {
                    host::log(&format!("Couldn't move {} back to {}: {x}", b.display(), tg.display()));
                    replaced.push((tg, b));
                    record(&sc.coll, &written, &replaced, &[])?;
                }
                if e == ::stems::export::STOPPED {
                    stopped = true;
                    break;
                }
                skipped.push((name, e));
                continue;
            }
        }
        record(&sc.coll, &written, &replaced, &[])?;
    }
    // the flags: on the collection as it is now (Traktor may have saved it while the stems were made)
    let mut flags_set = 0;
    let mut flagged: Vec<String> = vec![];
    wait.from.set(todo.len());
    wait.save();
    if !fills.is_empty() {
        if wait_traktor_closed(&beat) {
            let now = library::traktor::read_text(&sc.coll)?;
            let ids: HashSet<String> = fills.iter().cloned().collect();
            let (new, paths) = st::set_has_stems(&now, &ids)?;
            if let Some(new) = new.filter(|n| *n != now) {
                let mut stats = vec![];
                tk::save(&sc.coll, &now, &new, &mut stats, false, BACKUP_PREFIX)?;
                if let Some((_, b)) = stats.iter().find(|(k, _)| k == "backup") {
                    out.push(("backup".into(), b.clone()));
                }
            }
            flags_set = paths.len();
            // only those this run set: an entry flagged already keeps its flag on undo
            let had: HashSet<String> = st::read_entries(&now, &|x: &str| x.to_string()).into_iter()
                .filter(|e| e.flags & st::HAS_STEMS != 0).filter_map(|e| e.id).collect();
            flagged = fills.iter().filter(|i| !had.contains(*i)).cloned().collect();
        } else {
            say!("Stopped before the stems flags were set: Stem links in Traktor's Fix sets them (stems --fix, Traktor closed).");
        }
    }
    // a run that wrote nothing leaves the last run's undo as it was (an empty record would lose it)
    if !written.is_empty() || !replaced.is_empty() {
        record(&sc.coll, &written, &replaced, &flagged)?;
    }
    for (n, why) in &skipped {
        say!("Skipped {n}: {why}");
    }
    host::progress(todo.len(), todo.len(), 0.0);
    say!("{} {} stem file{} into Traktor's stems folder in {}{}{}. Undo takes them back{}.",
         if stopped { "Stopped: wrote" } else { "Wrote" }, written.len(), if written.len() == 1 { "" } else { "s" },
         analysis::fmt_time(started.elapsed().as_secs_f64()),
         if replaced.is_empty() { String::new() } else { format!(" ({} replacing Traktor's own, kept in {})", replaced.len(), backup_dir(&sc.root).display()) },
         if flags_set > 0 { format!("; {} stems flag{} set", flags_set, if flags_set == 1 { "" } else { "s" }) } else { String::new() },
         if replaced.is_empty() { "" } else { "; Keep the new stems deletes the originals" });
    out.extend([("dry_run".into(), Json::Bool(false)), ("changed".into(), Json::Bool(!written.is_empty())),
                ("written".into(), Json::Int(written.len() as i64)), ("replaced_files".into(), Json::Int(replaced.len() as i64)),
                ("flags_set".into(), Json::Int(flags_set as i64)), ("skipped".into(), Json::Int(skipped.len() as i64))]);
    if stopped {
        host::exit_interrupted();
    }
    Ok(Json::Object(out))
}

fn text_opt<'a>(ns: &'a Namespace, k: &str) -> Option<&'a str> {
    match get(ns, k) {
        Json::Str(v) if !v.is_empty() => Some(v),
        _ => None,
    }
}

fn number(v: &Json) -> Option<f64> {
    stemcache::number(v)
}

fn paths_of(rec: &Json, k: &str) -> Vec<PathBuf> {
    match field(rec, k) {
        Some(Json::List(l)) => l.iter().filter_map(|v| if let Json::Str(p) = v { Some(PathBuf::from(p)) } else { None }).collect(),
        _ => vec![],
    }
}

fn pairs_of(rec: &Json, k: &str) -> Vec<(PathBuf, PathBuf)> {
    match field(rec, k) {
        Some(Json::List(l)) => l.iter().filter_map(|p| match p {
            Json::List(p) => match p.as_slice() {
                [Json::Str(a), Json::Str(b)] => Some((PathBuf::from(a), PathBuf::from(b))),
                _ => None,
            },
            _ => None,
        }).collect(),
        _ => vec![],
    }
}

/// The undo of the last `stems --make` (`rec`, its record): our files deleted (one that isn't ours any more kept),
/// the originals moved back, and the flags it set cleared where the track has no stem file now.
pub(crate) fn undo(rec: &Json, coll: &Path, dry: bool) -> Result<Json, Error> {
    let written = paths_of(rec, "written");
    let replaced = pairs_of(rec, "replaced");
    let flagged: HashSet<String> = paths_of(rec, "flagged").into_iter().map(|p| p.display().to_string()).collect();
    if let Some((_, b)) = replaced.iter().find(|(_, b)| !b.is_file()) {
        return tk::exit(format!("Traktor's original stem file {} is gone (Keep the new stems deletes them), so this run can't be undone. Nothing was changed.",
                                b.display()));
    }
    tk::refuse_if_tempo_view(coll)?;
    if !flagged.is_empty() {
        tk::check_closed(dry, "the undo")?;
    }
    let ours: Vec<&PathBuf> = written.iter().filter(|p| p.is_file() && maker(p) == Maker::Ours).collect();
    let kept = written.iter().filter(|p| p.is_file()).count() - ours.len();
    let mut out: Vec<(String, Json)> = vec![("dry_run".into(), Json::Bool(dry)), ("deleted".into(), Json::Int(ours.len() as i64)),
        ("moved_back".into(), Json::Int(replaced.len() as i64)), ("kept".into(), Json::Int(kept as i64))];
    if dry {
        say!("Dry run, would undo the stems made for Traktor: {} deleted{}, {} originals moved back, the flags it set cleared.",
             plural(ours.len(), "stem file", "stem files"), if kept > 0 { format!(" ({kept} changed since and kept)") } else { String::new() },
             replaced.len());
        out.push(("changed".into(), Json::Bool(true)));
        return Ok(Json::Object(out));
    }
    for p in &ours {
        std::fs::remove_file(p).map_err(|e| fail(format!("{}: {e}", p.display())))?;
    }
    let mut back = 0;
    let mut stuck: Vec<(PathBuf, PathBuf)> = vec![];
    for (t, b) in &replaced {
        if t.exists() {
            host::log(&format!("Kept {} in {}: a stem file is at {} again", b.display(), BACKUP_DIR, t.display()));
            continue;
        }
        match std::fs::rename(b, t) {
            Ok(()) => back += 1,
            Err(e) => {
                host::log(&format!("Couldn't move {} back to {}: {e}", b.display(), t.display()));
                stuck.push((t.clone(), b.clone()));
            }
        }
    }
    // the flags: only where the stem file is gone now
    let root = written.first().and_then(|p| p.parent()?.parent()).map(Path::to_path_buf);
    let clear: HashSet<String> = flagged.into_iter().filter(|id| root.as_ref().is_none_or(|r| !target(r, id).exists())).collect();
    let mut cleared = 0;
    if !clear.is_empty() {
        let now = library::traktor::read_text(coll)?;
        let (new, paths) = st::clear_has_stems(&now, &clear)?;
        if let Some(new) = new.filter(|n| *n != now) {
            let mut stats = vec![];
            tk::save(coll, &now, &new, &mut stats, false, BACKUP_PREFIX)?;
            if let Some((_, b)) = stats.iter().find(|(k, _)| k == "backup") {
                out.push(("backup".into(), b.clone()));
            }
        }
        cleared = paths.len();
    }
    // an original that couldn't go back stays recorded, so undo can try again (and Keep doesn't take it for a kept one)
    if stuck.is_empty() {
        let _ = std::fs::remove_file(host::home().join(LAST));
    } else {
        record(coll, &[], &stuck, &[])?;
        say!("{} couldn't be moved back from {}: undo again to retry.", plural(stuck.len(), "original", "originals"), BACKUP_DIR);
    }
    say!("Undid the stems made for Traktor: {} deleted{}, {} moved back, {} cleared.", plural(ours.len(), "stem file", "stem files"),
         if kept > 0 { format!(" ({kept} changed since and kept)") } else { String::new() }, plural(back, "original", "originals"),
         plural(cleared, "stems flag", "stems flags"));
    out.extend([("flags_cleared".into(), Json::Int(cleared as i64)), ("changed".into(), Json::Bool(true))]);
    Ok(Json::Object(out))
}

/// `stems --keep`: the originals in `Stems backup/` deleted (the last run's undo with them, when it replaced any).
pub(crate) fn keep(ns: &Namespace, dry: bool) -> Result<Json, Error> {
    let coll = tk::find_collection(text_opt(ns, "nml"))?;
    let Some(root) = super::stems::stems_dir(&coll)? else {
        return tk::exit("Traktor has no stems folder yet (Preferences → File Management → Generated Stems), or it isn't there");
    };
    let dir = backup_dir(&root);
    let mut files = vec![];
    for d in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        for f in std::fs::read_dir(d.path()).into_iter().flatten().flatten() {
            if f.file_name().to_string_lossy().ends_with(st::STEM_EXT) {
                files.push(f.path());
            }
        }
    }
    let bytes: u64 = files.iter().filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum();
    let mut out: Vec<(String, Json)> = vec![("dry_run".into(), Json::Bool(dry)), ("deleted".into(), Json::Int(files.len() as i64)),
        ("bytes".into(), Json::Int(bytes as i64)), ("folder".into(), s(dir.display().to_string()))];
    if files.is_empty() {
        say!("No originals kept in {}.", dir.display());
        out.push(("changed".into(), Json::Bool(false)));
        return Ok(Json::Object(out));
    }
    if dry {
        say!("Dry run, would delete {} ({}) in {}.", plural(files.len(), "original stem file", "original stem files"), stemcache::gb(bytes), dir.display());
        out.push(("changed".into(), Json::Bool(true)));
        return Ok(Json::Object(out));
    }
    for f in &files {
        std::fs::remove_file(f).map_err(|e| fail(format!("{}: {e}", f.display())))?;
        if let Some(d) = f.parent() {
            let _ = std::fs::remove_dir(d); // empty shard folders
        }
    }
    let _ = std::fs::remove_dir(&dir);
    if let Some(rec) = super::stems::last(&coll)
        && !pairs_of(&rec, "replaced").is_empty()
    {
        let _ = std::fs::remove_file(host::home().join(LAST));
    }
    say!("Kept the new stems: {} deleted ({}).", plural(files.len(), "original", "originals"), stemcache::gb(bytes));
    out.push(("changed".into(), Json::Bool(true)));
    Ok(Json::Object(out))
}

/// The Stem links dialog's "Make stems for Traktor" part: what the collection's tracks have, and the minutes of audio
/// of those without a stem file (for the time it takes).
pub(crate) fn counts(sc: &super::stems::Scan) -> Json {
    let (todo, c) = plan(sc, None, false, &skip_folders(sc));
    let mins = stemcache::minutes(&todo.iter().map(|t| t.path.clone()).collect::<Vec<_>>());
    // which ones, when they're few enough to read (the dialog lists them)
    let names: Vec<Json> = todo.iter().take(NAMED).map(|t| obj(vec![("path", s(&t.path)), ("file", s(library::write::path_name(&t.path)))])).collect();
    obj(vec![("fill", Json::Int(c.fill as i64)), ("fill_tracks", Json::List(names)), ("fill_minutes", Json::Float((mins * 10.0).round() / 10.0)),
             ("traktor_own", Json::Int(c.traktor as i64)), ("nuo", Json::Int(c.nuo as i64)), ("ours", Json::Int(c.ours as i64)),
             ("other", Json::Int(c.other as i64)), ("relink_first", Json::Int(c.relink as i64)), ("kept", Json::Int(kept(&sc.root) as i64)),
             ("in_folders", Json::Int(c.in_folders as i64)), ("backup_folder", s(backup_dir(&sc.root).display().to_string()))])
}

/// How many of the tracks a run would make stems for are named (the dialog's list, the dry run's lines).
const NAMED: usize = 10;

/// Setup's row: how many originals wait in the backup (for Keep).
pub(crate) fn kept(root: &Path) -> usize {
    std::fs::read_dir(backup_dir(root)).into_iter().flatten().flatten()
        .map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten().filter(|f| f.file_name().to_string_lossy().ends_with(st::STEM_EXT)).count())
        .sum()
}

/// How a linked track's stem file sounds against the track (`stems --sound`, the Stem links dialog).
enum Sound {
    Fine,
    /// off Traktor's time of the track by this many ms (+: late)
    Off(f64),
    /// another version of the track, too short, drifting: `line_up`'s why
    Unfit(String),
}

fn judged(p: &str, stem: &Path, r: Result<super::stemexport::LinedUp, String>) -> Sound {
    match r {
        Ok(l) => {
            let d = l.lead - super::stemexport::traktor_lag(p, stem, &l);
            if d.abs() <= 2 { Sound::Fine } else { Sound::Off((d as f64 * 10_000.0 / f64::from(l.rate)).round() / 10.0) }
        }
        Err(why) => Sound::Unfit(why),
    }
}

/// The linked tracks (a stem file at their ID's name), once per stem file: (path, stem file).
fn linked(sc: &super::stems::Scan) -> Vec<(String, PathBuf)> {
    let mut seen = HashSet::new();
    sc.check.linked.iter().chain(&sc.check.flag_missing).filter_map(|&i| {
        let e = &sc.entries[i];
        let id = e.id.as_ref()?;
        (Path::new(&e.path).is_file() && seen.insert(id.clone())).then(|| (e.path.clone(), target(&sc.root, id)))
    }).collect()
}

fn row(p: &str, stem: &Path) -> Vec<(&'static str, Json)> {
    vec![("path", s(p)), ("file", s(library::write::path_name(p))), ("stem", s(stem.display().to_string())),
         ("maker", s(super::stemexport::stem_maker(stem).0))]
}

/// The verdicts as the page lists them: counts, and the off and unfit ones.
fn verdicts(all: Vec<(String, PathBuf, Option<Sound>)>) -> Vec<(String, Json)> {
    let (mut fine, mut unchecked) = (0, 0);
    let (mut off, mut unfit) = (vec![], vec![]);
    for (p, stem, v) in all {
        match v {
            Some(Sound::Fine) => fine += 1,
            Some(Sound::Off(ms)) => {
                let mut r = row(&p, &stem);
                r.push(("ms", Json::Float(ms)));
                off.push(obj(r));
            }
            Some(Sound::Unfit(why)) => {
                let mut r = row(&p, &stem);
                r.push(("why", s(why)));
                unfit.push(obj(r));
            }
            None => unchecked += 1,
        }
    }
    vec![("fine".into(), Json::Int(fine)), ("unchecked".into(), Json::Int(unchecked)), ("off".into(), Json::List(off)),
         ("unfit".into(), Json::List(unfit))]
}

/// The Stem links dialog's "How they sound": what's kept from the last check, nothing measured (a track whose files
/// changed since counts as not checked).
pub(crate) fn sound_kept(sc: &super::stems::Scan) -> Json {
    let all = super::stemexport::kept_line_ups();
    Json::Object(verdicts(linked(sc).into_iter().map(|(p, stem)| {
        let v = super::stemexport::kept_for(&all, &p, &stem).map(|r| judged(&p, &stem, r));
        (p, stem, v)
    }).collect()))
}

/// `stems --sound`: each linked track's stem file against the track (its mix lined up, `stemexport::lined_up`, kept
/// so a track measured before and unchanged isn't measured again): fine, off Traktor's time of the track, or not
/// matching it. Only listed: nothing is changed.
pub(crate) fn sound(ns: &Namespace) -> Result<Json, Error> {
    let sc = scan(text_opt(ns, "nml"))?;
    let (paths, missing) = stemcache::selection(ns)?;
    let asked: Option<HashSet<String>> = (!paths.is_empty() || missing > 0).then(|| paths.iter().map(|p| library::text::nfc(p)).collect());
    let todo: Vec<(String, PathBuf)> = linked(&sc).into_iter().filter(|(p, _)| asked.as_ref().is_none_or(|a| a.contains(&library::text::nfc(p)))).collect();
    let kept = super::stemexport::kept_line_ups();
    let fresh = todo.iter().filter(|(p, stem)| super::stemexport::kept_for(&kept, p, stem).is_none()).count();
    say!("Listening to {} stem files against their tracks ({} measured before and unchanged; the others take about a second each)…",
         todo.len(), todo.len() - fresh);
    crate::workers::STOP.store(false, std::sync::atomic::Ordering::SeqCst);
    crate::workers::catch_ctrl_c();
    let started = std::time::Instant::now();
    let mut all = vec![];
    let mut failed = vec![];
    // the time left: the files still to measure (one measured before and unchanged takes no time), at the pace so far
    let is_fresh: Vec<bool> = todo.iter().map(|(p, stem)| super::stemexport::kept_for(&kept, p, stem).is_none()).collect();
    let (mut fresh_done, mut fresh_secs) = (0usize, 0f64);
    for (i, (p, stem)) in todo.iter().enumerate() {
        if crate::workers::stopped() {
            host::exit_interrupted();
        }
        let per = if fresh_done > 0 { fresh_secs / fresh_done as f64 } else { SOUND_SECS };
        host::progress(i, todo.len(), is_fresh[i..].iter().filter(|f| **f).count() as f64 * per);
        host::log(&format!("[{}/{}] {}", i + 1, todo.len(), library::write::path_name(p)));
        let t = std::time::Instant::now();
        match super::stemexport::lined_up(p, stem) {
            Err(e) if super::stemexport::unfit(p, stem).is_none() => {
                failed.push(format!("{}: {e}", library::write::path_name(p))); // a file couldn't be read
                all.push((p.clone(), stem.clone(), None));
            }
            r => {
                let v = judged(p, stem, r);
                all.push((p.clone(), stem.clone(), Some(v)));
            }
        }
        if is_fresh[i] {
            fresh_done += 1;
            fresh_secs += t.elapsed().as_secs_f64();
        }
    }
    host::progress(todo.len(), todo.len(), 0.0);
    let mut out = verdicts(all);
    let n = |k: &str| match out.iter().find(|(x, _)| x == k).map(|x| &x.1) { Some(Json::List(l)) => l.len(), Some(Json::Int(i)) => *i as usize, _ => 0 };
    say!("{} fine, {} off in time, {} not matching their track{} ({}).", n("fine"), n("off"), n("unfit"),
         if failed.is_empty() { String::new() } else { format!(", {} couldn't be read", failed.len()) },
         analysis::fmt_time(started.elapsed().as_secs_f64()));
    for (k, what) in [("off", "off"), ("unfit", "not matching")] {
        if let Some((_, Json::List(l))) = out.iter().find(|(x, _)| x == k) {
            for r in l {
                let f = |x: &str| match field(r, x) { Some(Json::Str(t)) => t.clone(), Some(Json::Float(v)) => format!("{v:+} ms"), _ => String::new() };
                say!("  {what}: {} ({}; {})", f("file"), if k == "off" { f("ms") } else { f("why") }, f("maker"));
            }
        }
    }
    for e in &failed {
        say!("  couldn't read: {e}");
    }
    out.push(("failed".into(), Json::List(failed.into_iter().map(Json::Str).collect())));
    out.push(("checked".into(), Json::Int(todo.len() as i64)));
    Ok(Json::Object(out))
}
