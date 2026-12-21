//! `stems`: Traktor 4's generated stems and their links (library::stems; docs/notes/core.md, "Generated stems"). The
//! check lists each track's state and the orphan stem files no track's AUDIO_ID names. The fix moves an orphan to the
//! name its track's AUDIO_ID gives now and sets the track's "has stems" flag (also where the stem is there and only
//! the flag is missing; the flag is never cleared). One undo moves the files back and puts collection.nml back.
//! Orphans that go to no track can be sent to the Trash.

use super::webread::{obj, s};
use super::*;
use library::stems::{self as st, Leftover, Move, StemFile};
use std::collections::HashSet;

/// The backup a fix leaves beside collection.nml (its own kind: the plain undo wouldn't move the files back).
pub(crate) const BACKUP_PREFIX: &str = "collection.nml.before-stems-";
/// The last fix, for its undo: {"collection", "backup" (or null: no flag changed), "moves": [[from, to], ...]}.
pub(crate) const LAST: &str = "stems-last.json";

/// Traktor's stem folder (Browser.Dir.GeneratedStems in its settings, beside the collection), if it's there.
pub(crate) fn stems_dir(coll: &Path) -> Result<Option<PathBuf>, Error> {
    let Some(v) = library::write::setting(coll, "Browser.Dir.GeneratedStems").filter(|v| !v.is_empty()) else { return Ok(None) };
    Ok(library::find::mac_path(&v)?.filter(|d| Path::new(d).is_dir()).map(PathBuf::from))
}

/// A stem file found, with its names as the file has them (shown on the page).
pub(crate) struct Found {
    pub(crate) file: StemFile,
    /// the ID its name says, also for one in the wrong shard folder (whose `file.id` names no track)
    name_id: String,
    artist: String,
    title: String,
}

/// The stem files in the shard folders (three digits), sorted by path. A file in the wrong shard folder is an orphan:
/// Traktor wouldn't find it there.
fn stem_files(root: &Path) -> Vec<Found> {
    let mut out = vec![];
    for d in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let shard = d.file_name().to_string_lossy().into_owned();
        if shard.len() != 3 || !shard.bytes().all(|c| c.is_ascii_digit()) || !d.path().is_dir() {
            continue;
        }
        for f in std::fs::read_dir(d.path()).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            let Some(id) = st::id_of_name(&name) else { continue };
            let placed = st::shard_of_id(id).as_deref() == Some(shard.as_str());
            let file = StemFile { path: f.path(), id: if placed { id.into() } else { format!("{id}@{shard}") }, ..Default::default() };
            out.push(Found { file, name_id: id.into(), artist: String::new(), title: String::new() });
        }
    }
    out.sort_by(|a, b| a.file.path.cmp(&b.file.path));
    out
}

pub(crate) struct Scan {
    pub(crate) coll: PathBuf,
    pub(crate) root: PathBuf,
    pub(crate) text: String,
    pub(crate) entries: Vec<st::Entry>,
    pub(crate) files: Vec<Found>,
    pub(crate) check: st::Check,
}

pub(crate) fn scan(nml: Option<&str>) -> Result<Scan, Error> {
    let coll = tk::find_collection(nml)?;
    let Some(root) = stems_dir(&coll)? else {
        return tk::exit("Traktor has no stems folder yet (Preferences → File Management → Generated Stems), or it isn't there");
    };
    let text = library::traktor::read_text(&coll)?;
    let entries = st::read_entries(&text, &grids::norm_name);
    let mut files = stem_files(&root);
    // names and length only for the orphans: the matching needs no more
    let ids: HashSet<&str> = entries.iter().filter_map(|e| e.id.as_deref()).collect();
    for f in files.iter_mut().filter(|f| !ids.contains(f.file.id.as_str())) {
        let (a, t) = grids::stem_names(&f.file.path).unwrap_or_default();
        (f.file.artist, f.file.title, f.file.length) = (grids::norm_name(&a), grids::norm_name(&t), tags::audio_length(&f.file.path));
        (f.artist, f.title) = (a, t);
    }
    let check = st::check(&entries, &files.iter().map(|f| f.file.clone()).collect::<Vec<_>>());
    Ok(Scan { coll, root, text, entries, files, check })
}

pub(crate) fn target(root: &Path, id: &str) -> PathBuf {
    root.join(st::shard_of_id(id).unwrap_or_default()).join(format!("{id}{}", st::STEM_EXT))
}

fn track(e: &st::Entry) -> Json {
    obj(vec![("path", s(&e.path)), ("file", s(library::write::path_name(&e.path)))])
}

fn orphan(f: &Found) -> Vec<(&'static str, Json)> {
    vec![("from", s(f.file.path.display().to_string())), ("id", s(&f.name_id)), ("artist", s(&f.artist)), ("title", s(&f.title)),
         ("length", f.file.length.map_or(Json::Null, Json::Float))]
}

fn way(sc: &Scan, m: &Move) -> Vec<(&'static str, Json)> {
    vec![("to_id", s(&m.to_id)), ("to", s(target(&sc.root, &m.to_id).display().to_string())),
         ("tracks", Json::List(m.entries.iter().map(|&i| track(&sc.entries[i])).collect()))]
}

/// The check as the page and the terminal get it.
fn report(sc: &Scan) -> Vec<(String, Json)> {
    let c = &sc.check;
    let n = |v: usize| Json::Int(v as i64);
    let flagged = c.no_stem.iter().filter(|&&i| sc.entries[i].flags & st::HAS_STEMS != 0).count();
    let mv = |m: &Move| obj([orphan(&sc.files[m.orphan]), way(sc, m)].concat());
    let out = vec![
        ("collection", s(sc.coll.display().to_string())), ("stems_dir", s(sc.root.display().to_string())),
        ("tracks", n(sc.entries.len())), ("linked", n(c.linked.len())),
        ("flag_missing", Json::List(c.flag_missing.iter().map(|&i| track(&sc.entries[i])).collect())),
        ("no_stem", n(c.no_stem.len())), ("no_stem_flagged", n(flagged)), ("no_audio_id", n(c.no_id.len())),
        ("stem_files", n(sc.files.len())), ("orphans", n(c.orphans.len())),
        ("moves", Json::List(c.moves.iter().map(mv).collect())),
        ("ambiguous", Json::List(c.ambiguous.iter().map(|(o, ways)| {
            let mut x = orphan(&sc.files[*o]);
            x.push(("ways", Json::List(ways.iter().map(|m| obj(way(sc, m))).collect())));
            obj(x)
        }).collect())),
        ("leftovers", Json::List(c.leftovers.iter().map(|(o, why)| {
            let mut x = orphan(&sc.files[*o]);
            let (w, had) = match why { Leftover::NoMatch => ("no_match", vec![]), Leftover::Replaced(h) => ("replaced", h.clone()) };
            x.push(("why", s(w)));
            x.push(("tracks", Json::List(had.iter().map(|&i| track(&sc.entries[i])).collect())));
            obj(x)
        }).collect())),
    ];
    out.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

fn say_check(o: &[(String, Json)]) {
    let int = |k: &str| match o.iter().find(|(n, _)| n == k) { Some((_, Json::Int(i))) => *i, Some((_, Json::List(l))) => l.len() as i64, _ => 0 };
    host::log(&format!("Stems: {} of {} tracks linked; {} with a stem but no stems flag; {} without a stem ({} flagged anyway).",
        int("linked"), int("tracks"), int("flag_missing"), int("no_stem"), int("no_stem_flagged")));
    host::log(&format!("Stem files: {}, orphans {}: {} to relink, {} with more than one way (pick with --only), {} left over.",
        int("stem_files"), int("orphans"), int("moves"), int("ambiguous"), int("leftovers")));
}

/// --only "OLD=NEW,...": the moves picked, each one the check offers (a clear or an unclear one).
fn picked(sc: &Scan, only: &str) -> Result<Vec<Move>, Error> {
    let c = &sc.check;
    let mut out: Vec<Move> = vec![];
    for p in only.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let Some((old, new)) = p.split_once('=') else { return tk::exit(format!("--only takes OLD=NEW pairs of stem IDs, not \"{p}\"")) };
        let m = c.moves.iter().chain(c.ambiguous.iter().flat_map(|(_, w)| w))
            .find(|m| sc.files[m.orphan].name_id == old && m.to_id == new);
        let Some(m) = m else {
            return tk::exit(format!("the stem {old} doesn't go to {new} (any more): check again and pick from what it lists. Nothing was changed."));
        };
        if out.iter().any(|x| x.orphan == m.orphan || x.to_id == m.to_id) {
            return tk::exit(format!("{p}: one stem per track and one track per stem. Nothing was changed."));
        }
        out.push(m.clone());
    }
    Ok(out)
}

/// A rename that makes the shard folder first; never over a file that's there.
pub(crate) fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() {
        return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, format!("{} is there already", to.display())));
    }
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::rename(from, to)
}

/// Moves each (from, to); on a failure puts back the ones moved and says which failed.
fn move_all(moves: &[(PathBuf, PathBuf)]) -> Result<(), Error> {
    for (k, (from, to)) in moves.iter().enumerate() {
        if let Err(e) = rename(from, to) {
            for (f, t) in moves[..k].iter().rev() {
                if let Err(b) = std::fs::rename(t, f) {
                    host::log(&format!("Couldn't move {} back to {}: {b}", t.display(), f.display()));
                }
            }
            return tk::exit(format!("Couldn't move {} to {}: {e}. Nothing was changed.", from.display(), to.display()));
        }
    }
    Ok(())
}

fn fix(ns: &Namespace, dry: bool) -> Result<Json, Error> {
    let sc = scan(opt(ns, "nml"))?;
    tk::refuse_if_tempo_view(&sc.coll)?;
    tk::check_closed(dry, "the stem links")?;
    let chosen = match get(ns, "only") {
        Json::Str(o) => picked(&sc, o)?,
        _ => sc.check.moves.clone(),
    };
    let mut ids: HashSet<String> = sc.check.flag_missing.iter().filter_map(|&i| sc.entries[i].id.clone()).collect();
    ids.extend(chosen.iter().map(|m| m.to_id.clone()));
    let (new, flagged) = st::set_has_stems(&sc.text, &ids)?;
    let new = new.unwrap_or_else(|| sc.text.clone());
    let moves: Vec<(PathBuf, PathBuf)> = chosen.iter().map(|m| (sc.files[m.orphan].file.path.clone(), target(&sc.root, &m.to_id))).collect();
    let mut out = report(&sc);
    let stem_row = |path: &str, from: &str, to: &str| library::changes::row(path, vec![library::changes::change("stems", from, to)]);
    let rows: Vec<Json> = chosen.iter().flat_map(|m| m.entries.iter().map(|&i| stem_row(&sc.entries[i].path, "(lost)", "relinked")))
        .chain(sc.check.flag_missing.iter().map(|&i| stem_row(&sc.entries[i].path, "no flag", "flag set"))).collect();
    out.push(("relinked".into(), Json::Int(moves.len() as i64)));
    out.push(("flags_set".into(), Json::Int(flagged.len() as i64)));
    if moves.is_empty() && new == sc.text {
        out.push(("dry_run".into(), Json::Bool(dry)));
        out.push(("changed".into(), Json::Bool(false)));
        return Ok(Json::Object(out));
    }
    if dry {
        out.extend([("dry_run".into(), Json::Bool(true)), ("changed".into(), Json::Bool(true)), ("track_changes".into(), Json::List(rows))]);
        return Ok(Json::Object(out));
    }
    move_all(&moves)?;
    let mut stats = vec![];
    if let Err(e) = tk::save(&sc.coll, &sc.text, &new, &mut stats, false, BACKUP_PREFIX) {
        for (f, t) in moves.iter().rev() {
            if let Err(b) = std::fs::rename(t, f) {
                host::log(&format!("Couldn't move {} back to {}: {b}", t.display(), f.display()));
            }
        }
        return Err(e);
    }
    let backup = stats.iter().find(|(k, _)| k == "backup").map_or(Json::Null, |(_, v)| v.clone());
    let pair = |(f, t): &(PathBuf, PathBuf)| Json::List(vec![s(f.display().to_string()), s(t.display().to_string())]);
    let rec = obj(vec![("collection", s(sc.coll.display().to_string())), ("backup", backup.clone()), ("moves", Json::List(moves.iter().map(pair).collect()))]);
    std::fs::write(host::home().join(LAST), pyjson::dumps_indent_n(&rec, false, 1))?;
    for (f, t) in &moves {
        host::log(&format!("Moved {} → {}", f.display(), t.display()));
    }
    out.extend([("dry_run".into(), Json::Bool(false)), ("changed".into(), Json::Bool(true)), ("backup".into(), backup),
                ("track_changes".into(), Json::List(rows))]);
    Ok(Json::Object(out))
}

/// The last fix's record, if it can still be undone (its collection is the one in use).
pub(crate) fn last(coll: &Path) -> Option<Json> {
    let r = pyjson::loads(&std::fs::read_to_string(host::home().join(LAST)).ok()?).ok()?;
    (matches!(field(&r, "collection"), Some(Json::Str(c)) if Path::new(c) == coll)).then_some(r)
}

fn undo(ns: &Namespace, dry: bool) -> Result<Json, Error> {
    let coll = tk::find_collection(opt(ns, "nml"))?;
    let Some(rec) = last(&coll) else { return tk::exit("nothing to undo: no stem fix recorded for this collection") };
    if matches!(field(&rec, "kind"), Some(Json::Str(k)) if k == "make") {
        #[cfg(feature = "ffmpeg")]
        return super::stemsmake::undo(&rec, &coll, dry);
        #[cfg(not(feature = "ffmpeg"))]
        return tk::exit("Undoing stems made for Traktor needs the app's decoder, which this build doesn't have.");
    }
    let moves: Vec<(PathBuf, PathBuf)> = match field(&rec, "moves") {
        Some(Json::List(l)) => l.iter().filter_map(|p| match p {
            Json::List(p) => match p.as_slice() {
                [Json::Str(f), Json::Str(t)] => Some((PathBuf::from(f), PathBuf::from(t))),
                _ => None,
            },
            _ => None,
        }).collect(),
        _ => vec![],
    };
    for (f, t) in &moves {
        if !t.is_file() || f.exists() {
            return tk::exit(format!("can't move {} back to {}: {}. Nothing was changed.", t.display(), f.display(),
                if f.exists() { "a file is there again" } else { "it's gone" }));
        }
    }
    let backup = match field(&rec, "backup") { Some(Json::Str(b)) => Some(PathBuf::from(b)), _ => None };
    if let Some(b) = &backup {
        if library::write::latest_backup(&coll, BACKUP_PREFIX).as_ref() != Some(b) {
            return tk::exit(format!("the stem fix's backup {} isn't the newest of its kind any more. Nothing was changed.", b.display()));
        }
    }
    tk::refuse_if_tempo_view(&coll)?;
    tk::check_closed(dry, "the undo")?;
    let mut out: Vec<(String, Json)> = vec![("dry_run".into(), Json::Bool(dry)), ("moved_back".into(), Json::Int(moves.len() as i64)),
        ("backup".into(), backup.as_ref().map_or(Json::Null, |b| s(b.display().to_string())))];
    if dry {
        out.push(("changed".into(), Json::Bool(true)));
        return Ok(Json::Object(out));
    }
    if backup.is_some() {
        let restored = library::write::undo(&coll, truthy(ns, "force"), BACKUP_PREFIX)?;
        host::log(&format!("Restored {} from {}", coll.display(), restored.display()));
    }
    let back: Vec<(PathBuf, PathBuf)> = moves.iter().rev().map(|(f, t)| (t.clone(), f.clone())).collect();
    move_all(&back)?;
    let _ = std::fs::remove_file(host::home().join(LAST));
    out.push(("changed".into(), Json::Bool(true)));
    Ok(Json::Object(out))
}

/// Sends a file to the system's Trash (macOS: ~/.Trash, the boot volume's; Windows: the Recycle Bin).
fn to_trash(f: &Path) -> Result<PathBuf, String> {
    if cfg!(target_os = "macos") {
        let bin = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from).ok_or("no home folder")?.join(".Trash");
        let name = f.file_name().ok_or("no file name")?.to_string_lossy().into_owned();
        let mut to = bin.join(&name);
        let mut n = 2;
        while to.exists() {
            to = bin.join(format!("{} {n}{}", name.trim_end_matches(st::STEM_EXT), st::STEM_EXT));
            n += 1;
        }
        std::fs::rename(f, &to).map_err(|e| e.to_string())?;
        return Ok(to);
    }
    if cfg!(windows) {
        let lit = f.display().to_string().replace('\'', "''");
        let ps = format!("Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile('{lit}', 'OnlyErrorDialogs', 'SendToRecycleBin')");
        let out = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &ps]).output().map_err(|e| e.to_string())?;
        if !out.status.success() || f.exists() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        return Ok(PathBuf::from("Recycle Bin"));
    }
    Err("no Trash on this system".into())
}

fn trash(ns: &Namespace, dry: bool) -> Result<Json, Error> {
    let sc = scan(opt(ns, "nml"))?;
    let want: Option<HashSet<&str>> = match get(ns, "only") {
        Json::Str(o) => Some(o.split(',').map(str::trim).filter(|x| !x.is_empty()).collect()),
        _ => None,
    };
    let files: Vec<&Found> = sc.check.leftovers.iter().map(|(o, _)| &sc.files[*o])
        .filter(|f| want.as_ref().is_none_or(|w| w.contains(f.name_id.as_str()))).collect();
    if let Some(w) = &want
        && let Some(x) = w.iter().find(|x| !files.iter().any(|f| f.name_id == **x))
    {
        return tk::exit(format!("{x} isn't a left-over stem (any more): check again. Nothing was moved."));
    }
    let mut out = report(&sc);
    out.push(("dry_run".into(), Json::Bool(dry)));
    out.push(("changed".into(), Json::Bool(!files.is_empty())));
    if dry || files.is_empty() {
        out.push(("would_trash".into(), Json::Int(files.len() as i64)));
        return Ok(Json::Object(out));
    }
    let (mut done, mut failed) = (0, vec![]);
    for f in files {
        match to_trash(&f.file.path) {
            Ok(to) => {
                host::log(&format!("To the Trash: {} ({})", f.file.path.display(), to.display()));
                done += 1;
            }
            Err(e) => failed.push(s(format!("{}: {e}", f.file.path.display()))),
        }
    }
    out.push(("trashed".into(), Json::Int(done)));
    out.push(("failed".into(), Json::List(failed)));
    Ok(Json::Object(out))
}

/// GET /api/stems: the check, as the page's "Check and repair…" dialog lists it, and whether the last fix can be undone.
pub fn check_route(_: &crate::web::Ctx, _: &crate::web::Query) -> Result<Json, Error> {
    let sc = scan(None)?;
    let mut out = report(&sc);
    out.push(("undo".into(), Json::Bool(last(&sc.coll).is_some())));
    #[cfg(feature = "ffmpeg")]
    out.push(("make".into(), super::stemsmake::counts(&sc)));
    #[cfg(feature = "ffmpeg")]
    out.push(("sound".into(), super::stemsmake::sound_kept(&sc)));
    Ok(Json::Object(out))
}

/// GET /api/stems/flagged (5-6): the stem files the check by itself found off or not matching, whether it's on and
/// running; the check started when it's due (stemsmake.rs).
pub fn flagged_route(_: &crate::web::Ctx, _: &crate::web::Query) -> Result<Json, Error> {
    #[cfg(feature = "ffmpeg")]
    return super::stemsmake::flagged_route();
    #[cfg(not(feature = "ffmpeg"))]
    Ok(obj(vec![("auto", Json::Bool(false)), ("checking", Json::Null), ("flagged", Json::List(vec![]))]))
}

/// POST /api/stems/auto {on}: the check by itself on or off.
pub fn auto_route(_: &crate::web::Ctx, b: &[(String, Json)]) -> Result<Json, Error> {
    #[cfg(feature = "ffmpeg")]
    return super::stemsmake::auto_route(b);
    #[cfg(not(feature = "ffmpeg"))]
    {
        let _ = b;
        Err(Error::Py("ValueError: checking the stems needs the app's decoder, which this build doesn't have".into()))
    }
}

/// The check by itself, started in the background (the page's start, after a job that may have changed the stems).
pub fn auto_check_start() {
    #[cfg(feature = "ffmpeg")]
    super::stemsmake::auto_check_start();
}

/// Setup's row: null without Traktor's stems folder; else {folder, undo}. No scan: that's the dialog's.
pub(crate) fn row(coll: &Path) -> Json {
    match stems_dir(coll) {
        Ok(Some(d)) => {
            let rec = last(coll);
            let kind = rec.as_ref().and_then(|r| match field(r, "kind") { Some(Json::Str(k)) => Some(k.clone()), _ => None }).unwrap_or_else(|| "fix".into());
            #[cfg(feature = "ffmpeg")]
            let kept = super::stemsmake::kept(&d);
            #[cfg(not(feature = "ffmpeg"))]
            let kept = 0;
            #[cfg(feature = "ffmpeg")]
            let (flagged, auto) = (super::stemsmake::flagged(), super::stemsmake::auto_on());
            #[cfg(not(feature = "ffmpeg"))]
            let (flagged, auto) = (vec![], false);
            obj(vec![("folder", s(d.display().to_string())), ("undo", Json::Bool(rec.is_some())), ("undo_kind", s(kind)),
                     ("kept", Json::Int(kept as i64)), ("flagged", Json::List(flagged)), ("auto", Json::Bool(auto))])
        }
        _ => Json::Null,
    }
}

fn opt<'a>(ns: &'a Namespace, k: &str) -> Option<&'a str> {
    match get(ns, k) {
        Json::Str(v) if !v.is_empty() => Some(v),
        _ => None,
    }
}

/// The `stems` command.
pub(super) fn stems(ns: &Namespace) -> R {
    let dry = truthy(ns, "dry_run");
    let making = truthy(ns, "make") || truthy(ns, "keep");
    #[cfg(not(feature = "ffmpeg"))]
    if making {
        return tk::exit("Making stems for Traktor needs the app's decoder, which this build doesn't have.");
    }
    let out = if truthy(ns, "undo") {
        undo(ns, dry)?
    } else if truthy(ns, "sound") {
        #[cfg(feature = "ffmpeg")]
        {
            super::stemsmake::sound(ns)?
        }
        #[cfg(not(feature = "ffmpeg"))]
        return tk::exit("Listening to the stems needs the app's decoder, which this build doesn't have.");
    } else if making {
        #[cfg(feature = "ffmpeg")]
        {
            if truthy(ns, "keep") { super::stemsmake::keep(ns, dry)? } else { super::stemsmake::make(ns, dry)? }
        }
        #[cfg(not(feature = "ffmpeg"))]
        unreachable!()
    } else if truthy(ns, "trash") {
        trash(ns, dry)?
    } else if truthy(ns, "fix") {
        fix(ns, dry)?
    } else {
        Json::Object(report(&scan(opt(ns, "nml"))?))
    };
    // the check's own counts (report's): stems --make's answer has a "tracks" count too, and nothing to say here
    if let Json::Object(o) = &out
        && o.iter().any(|(k, _)| k == "linked")
    {
        say_check(o);
    }
    print_json(&out);
    Ok(Done::Code(ExitCode::SUCCESS))
}
