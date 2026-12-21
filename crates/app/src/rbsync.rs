//! `sync` and `sync --copy` with Rekordbox chosen (docs/RUST.md stage 14-2, thirteenth part): rekordbox.py's writers
//! (_write with its backup and clock, sync, set_colors, set_genres, write_hype, write_playlists, write_cues,
//! write_grids, shift_grids, sync_tracks, undo) on crates/library's write session (rbwrite, stage 10), and the steps of
//! sync.run that call them (cues._apply_rekordbox, gridfix._apply_rekordbox, setplan.crates_to_traktor, sync._samples,
//! the copy's steps from Traktor). A child of native.rs: its helpers are used as they are.
//!
//! What would go to Python (a master.db the session or the reader can't take, trained genres, new cue approvals, a
//! saved sample not listed yet) is found before the first step writes, as for Traktor.

use super::*;
use library::rbwrite::{self as rw, Session, WErr};
use library::rekordbox::{self as rbl, Val};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};

pub(super) const BACKUPS: &str = "rekordbox-backups";
const PLAYLIST: i64 = 0;
const FOLDER: i64 = 1;
const SMART: i64 = 4;
/// rekordbox.OUR_TO_RB: our colour 1-7 as Rekordbox's colour ID.
const OUR_TO_RB: [i64; 7] = [2, 3, 4, 5, 7, 8, 1];
const CUE_COLOR_POINT: i64 = 1;
const CUE_COLOR_LOOP: i64 = 21;
/// rekordbox.CLOCK_ENV: "<epoch seconds>,<seed>", the native gate's clock on both sides.
const CLOCK_ENV: &str = "TRACK_ANALYZER_REKORDBOX_CLOCK";
static ENV_WRITES: AtomicI64 = AtomicI64::new(0);
const NOGRID: &str = "nogrid";
const RB_SAMPLES: &str = "Track Analyzer loops";
/// pyrekordbox's smart-list values as rekordbox._RsMaster passes them: LogicalOperator.ALL, auto update off,
/// Property.GENRE, Operator.CONTAINS / NOT_CONTAINS.
const SMART_ALL: &str = "1";
const OP_CONTAINS: i64 = 8;
const OP_NOT_CONTAINS: i64 = 9;

type Stats = Vec<(String, Json)>;
/// An ANLZ file's PQTZ beats: (beat in the bar, tempo × 100, time in ms).
type Beats = Vec<(u16, u16, u32)>;
/// One of Traktor's cue points or loops: (ms, loop, hotcue, name, bars).
pub(super) type TkCue = (f64, bool, i64, Option<String>, Option<f64>);
/// A grid fix written: (path, shift, bpm, new grid).
type GridDone = Vec<(String, i64, f64, f64)>;
/// A smart playlist's conditions: (operator, value).
type Conds = Vec<(i64, String)>;
/// run_steps's answer: (how it ended, the steps' reports, changed, (step, backup) for the undo).
type Ran = (Result<(), Error>, Stats, bool, Vec<(String, String)>);
/// sync._diff's changes: genres {path: (now, new)} and colours {path: (now, new)}.
type Diffs = (Vec<(String, (Option<String>, String))>, Vec<(String, (Option<i64>, i64))>);

fn werr(e: WErr) -> Error {
    match e {
        WErr::Unsupported(m) => Error::Unsupported(m),
        WErr::Py(m) => Error::Py(m),
    }
}

/// The message of an error rekordbox._RsMaster's caller sees as a ValueError (the Python bindings' werr, crates/py
/// until stage 15-9, mapped every kind but SystemExit, OSError and RuntimeError to one).
fn value_error(e: &WErr) -> Option<String> {
    let WErr::Py(m) = e else { return None };
    match m.split_once(": ") {
        Some((k, _)) if ["SystemExit", "OSError", "RuntimeError"].contains(&k) => None,
        Some((_, r)) => Some(r.to_string()),
        None => Some(m.clone()),
    }
}

fn strs(v: &[String]) -> Json {
    Json::List(v.iter().cloned().map(Json::Str).collect())
}

fn int(n: usize) -> Json {
    Json::Int(n as i64)
}

/// rekordbox.norm_path.
pub(super) fn norm(p: &str) -> String {
    let p = library::text::nfc(p);
    if cfg!(windows) && p.len() > 2 && p.as_bytes()[0].is_ascii_alphabetic() && p.get(1..3) == Some(":/") {
        return p.replace('/', "\\");
    }
    p
}

fn rb_to_our(c: i64) -> Option<i64> {
    super::rb_to_our(c)
}

/// rekordbox.color_id on a row's ColorID.
fn color_of(v: &Val) -> Result<i64, Error> {
    let n = rbl::color_id(v).map_err(Error::Unsupported)?;
    Ok(if (1..=8).contains(&n) { n } else { 0 })
}

/// Python's round(x) on a float: ties to even.
fn pround(x: f64) -> Result<i64, Error> {
    if !x.is_finite() || x.abs() > 9e15 {
        return bad_value();
    }
    Ok(x.round_ties_even() as i64)
}

fn name_of(p: &str) -> String {
    library::write::path_name(p).to_string()
}

// ---- finding master.db, Rekordbox running, the clock -----------------------------------------------------------

/// rekordbox.find_collection(db).
pub(super) fn find(db: Option<&str>) -> Result<PathBuf, Error> {
    library::find::find_database(&tk::settings(), db).map(PathBuf::from)
}

pub(super) fn running() -> Option<bool> {
    if std::env::var("TRACK_ANALYZER_CONTAINER").as_deref() == Ok("1") {
        return None;
    }
    if cfg!(windows) {
        let (code, text) = library::write::tasklist()?;
        return rw::running_from(true, code, &text);
    }
    let out = std::process::Command::new("pgrep").args(["-x", "rekordbox"]).output().ok()?;
    rw::running_from(false, out.status.code().unwrap_or(-1) as i64, &String::from_utf8_lossy(&out.stdout))
}

/// rekordbox.check_closed(dry_run, what). Unclear with nobody's answer: ConfirmClosed.
pub(super) fn check_closed(dry: bool, what: &str) -> Result<(), Error> {
    if dry {
        return Ok(());
    }
    match running() {
        Some(true) => tk::exit(format!("Rekordbox is running. Quit Rekordbox first, then try {what} again.")),
        Some(false) => Ok(()),
        None if tk::closed_confirmed() => Ok(()),
        None => tk::confirm_closed("Rekordbox", false), // rekordbox.check_closed never asks in the terminal
    }
}

/// One write's clock: rekordbox.write_clock (now with no whole second; the gate's env clock a second later per write).
struct Clock {
    now: rw::Moment,
    stamp: String,
    date: String,
    seed: Option<u64>,
}

fn local(secs: i64) -> Result<[i64; 6], Error> {
    match library::localtime::local(secs) {
        Some(tm) => Ok(library::localtime::fields(&tm)),
        None => bad_value(),
    }
}

fn write_clock() -> Result<Clock, Error> {
    let (secs, us, seed) = match std::env::var(CLOCK_ENV) {
        Ok(e) if !e.is_empty() => {
            let Some((a, b)) = e.split_once(',') else { return bad_value() };
            let (Ok(a), Ok(b)) = (a.trim().parse::<i64>(), b.trim().parse::<i64>()) else { return bad_value() };
            let k = ENV_WRITES.fetch_add(1, Ordering::Relaxed);
            (a + k, 123456, Some((b + k) as u64))
        }
        _ => {
            let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(un)?;
            (d.as_secs() as i64, d.subsec_micros() as i64, None)
        }
    };
    let us = if us == 0 { 1 } else { us };
    let t = local(secs)?;
    Ok(Clock {
        now: rw::Moment { secs, us },
        stamp: format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t[0], t[1], t[2], t[3], t[4], t[5]),
        date: format!("{:04}-{:02}-{:02}", t[0], t[1], t[2]),
        seed,
    })
}

/// Before a sync's first step writes: master.db opens as a write session and reads (else Python's pyrekordbox would
/// take it: a hand-off). Not found: each step says so.
fn probe(db: Option<&str>) -> Result<(), Error> {
    let path = match find(db) {
        Ok(p) => p,
        Err(e) if system_exit(&e).is_some() => return Ok(()),
        Err(e) => return Err(e),
    };
    if !path.is_file() {
        return Ok(());
    }
    match Session::open(&path, rw::Moment { secs: 0, us: 1 }, rw::Ids::Seeded(0)) {
        Ok(s) => drop(s),
        Err(WErr::Unsupported(m)) => return Err(Error::Unsupported(m)),
        Err(_) => {}
    }
    rbl::load(&path).map_err(|e| Error::Py(format!("ValueError: Couldn't read Rekordbox's database: {e}")))?;
    Ok(())
}

// ---- _write ------------------------------------------------------------------------------------------------------

/// A track as the previews compare it.
struct TrackNow {
    id: String,
    path: String,
    genre: String,
    colour: &'static str,
    comment: String,
    key: String,
    cues: Vec<library::changes::Cue>,
}

fn tracks_now(s: &Session, cues: bool) -> Result<Vec<TrackNow>, Error> {
    use library::changes as ch;
    by_path(s)?.into_iter().map(|(path, c)| {
        let [genre, colour, comment] = cur_fields(&c)?;
        let cues = if cues { s.cues(&c.id).map_err(werr)? } else { vec![] };
        let cues = cues.into_iter().map(|q| {
            let (ms, out) = (q.in_ms.unwrap_or(0), q.out_ms.unwrap_or(-1));
            ch::Cue { loop_: out > ms, ms: ms as f64, len: if out > ms { (out - ms) as f64 } else { 0.0 }, name: String::new(),
                      hotcue: q.kind.and_then(|k| rbl::HOT_CUE_KINDS.iter().position(|x| *x == k)).map_or(-1, |i| i as i64) }
        }).collect();
        let key = s.key_of(&c.id).map_err(werr)?.unwrap_or_default();
        Ok(TrackNow { id: c.id, path, genre: genre.unwrap_or_default(), cues, comment: comment.unwrap_or_default(), key,
                      colour: ch::colour(colour.and_then(|c| c.parse().ok()).and_then(rb_to_our)) })
    }).collect()
}

/// GET /api/undo/preview's Rekordbox side: what putting `backup` (a backup folder) back changes in master.db, as the
/// writes' previews show it: tracks (file, genre, colour, comment, cues) and playlists by their place in the tree. Both
/// are read from copies in a temp folder, so neither the library nor the backup gets a journal file.
pub(super) fn undo_changes(backup: &Path) -> Result<Stats, Error> {
    let path = find(None)?;
    let tmp = std::env::temp_dir().join(format!("djta-undo-preview-{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())));
    let copy = |from: &Path, to: &str| -> Result<PathBuf, Error> {
        let d = tmp.join(to);
        std::fs::create_dir_all(&d)?;
        let db = from.join(path.file_name().unwrap_or_default());
        for name in std::iter::once(db.file_name().unwrap_or_default().to_string_lossy().into_owned()).chain(rw::SIDE_FILES.iter().map(|s| s.to_string())) {
            if from.join(&name).is_file() {
                std::fs::copy(from.join(&name), d.join(&name))?;
            }
        }
        Ok(d.join(db.file_name().unwrap_or_default()))
    };
    let read = || -> Result<Stats, Error> {
        let now = copy(path.parent().unwrap_or(Path::new(".")), "now")?;
        let then = copy(backup, "then")?;
        let clk = write_clock()?;
        let look = |p: &Path| -> Result<(Vec<TrackNow>, HashMap<(String, &'static str), Vec<String>>), Error> {
            let s = Session::open(p, clk.now, rw::Ids::Os).map_err(werr)?;
            let lists = s.playlists().map_err(werr)?;
            let names: HashMap<String, (String, Option<String>)> = lists.iter()
                .map(|l| (l.id.clone(), (l.name.text().unwrap_or_default().to_string(), l.parent.clone()))).collect();
            let place = |id: &str| {
                let mut parts = vec![];
                let mut at = Some(id.to_string());
                while let Some((name, parent)) = at.as_deref().and_then(|i| names.get(i)) {
                    parts.push(name.clone());
                    at = parent.clone().filter(|p| p != "root" && parts.len() < 64);
                }
                parts.reverse();
                parts.join(" / ")
            };
            let mut out = HashMap::new();
            for l in lists.iter().filter(|l| l.attribute != 1) {
                let kind = if l.attribute == 4 { "smartlist" } else { "playlist" };
                let tracks = if kind == "playlist" { s.playlist_tracks(&l.id).map_err(werr)? } else { vec![] };
                out.insert((place(&l.id), kind), tracks);
            }
            Ok((tracks_now(&s, true)?, out))
        };
        let (was, was_lists) = look(&now)?;
        let (back, back_lists) = look(&then)?;
        let mut keys: Vec<&(String, &'static str)> = was_lists.keys().chain(back_lists.keys()).collect();
        keys.sort();
        keys.dedup();
        let lists = keys.into_iter().filter_map(|k| match (was_lists.get(k), back_lists.get(k)) {
            (Some(a), Some(b)) if a == b => None,
            (a, b) => Some(library::changes::list(&k.0, k.1, a.map(Vec::len), b.map(Vec::len))),
        }).collect();
        let mut out = vec![];
        tk::put_changes(&mut out, tracks_changed(&was, &back), lists);
        Ok(out)
    };
    let r = read();
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

/// library::changes' rows for what a write changed in master.db.
fn tracks_changed(was: &[TrackNow], now: &[TrackNow]) -> Vec<Json> {
    use library::changes as ch;
    let old: HashMap<&str, &TrackNow> = was.iter().map(|t| (t.id.as_str(), t)).collect();
    now.iter().filter_map(|t| {
        let Some(o) = old.get(t.id.as_str()) else { return Some(ch::row(&t.path, vec![ch::change("track", "", "added")])) };
        let mut c = vec![];
        for (field, from, to) in [("file", o.path.as_str(), t.path.as_str()), ("genre", &o.genre, &t.genre), ("colour", o.colour, t.colour),
                                  ("key", &o.key, &t.key)] {
            if from != to {
                c.push(ch::change(field, from, to));
            }
        }
        if o.comment != t.comment {
            c.push(ch::comment(&o.comment, &t.comment));
        }
        c.extend(ch::cues(&o.cues, &t.cues));
        (!c.is_empty()).then(|| ch::row(&t.path, c))
    }).collect()
}

/// tk::refuse_if_tempo_view's twin for master.db: a tempo view loaded in Rekordbox refuses when it is in this
/// master.db (`tempo_view_in`). Every write but those in VIEW_WRITES goes through it (in `write`), and so do the reads
/// that would take the view's genres, colours and hype for yours (the colours read for training, the sync and the copy).
pub(super) fn refuse_if_tempo_view(path: &Path) -> Result<(), Error> {
    let Some(st) = tempo_view_in(path)? else { return Ok(()) };
    let bpm = tk::g(jget(&st, "bpm").unwrap_or(&Json::Null))?;
    tk::exit(format!("The {bpm} BPM view is loaded in Rekordbox. Switch back first (Switch Rekordbox back to normal on \
        the page, or: dj-track-analyzer tempo native)"))
}

/// tk::tempo_view_in's twin: the loaded view's record when it's in this master.db (the one it was loaded into; any one
/// when that file is gone or the state names none).
fn tempo_view_in(path: &Path) -> Result<Option<Json>, Error> {
    let Some(st) = tk::tempo_state()? else { return Ok(None) };
    let Json::Object(_) = &st else { return bad_value() };
    if !matches!(jget(&st, "app"), Some(Json::Str(a)) if a == "rekordbox") {
        return Ok(None);
    }
    if let Some(Json::Str(c)) = jget(&st, "collection")
        && !c.is_empty()
        && Path::new(c).exists()
        && path.to_str() != Some(c.as_str())
        && !matches!((std::fs::canonicalize(path), std::fs::canonicalize(c)), (Ok(a), Ok(b)) if a == b)
    {
        return Ok(None); // another master.db
    }
    Ok(Some(st))
}

/// The Rekordbox version tested with (its writes checked in the app; rekordbox.md), as traktor::TESTED_TRAKTOR.
pub(super) const TESTED_REKORDBOX: [u128; 3] = [7, 3, 0];

/// "7.3.0".
pub(super) fn dotted(v: [u128; 3]) -> String {
    v.map(|x| x.to_string()).join(".")
}

/// A Rekordbox newer than the one tested with (find::rekordbox_version), noted on every write and preview as
/// tk::untested_note does for Traktor.
pub(super) fn untested_note() -> Option<String> {
    let v = library::find::rekordbox_version()?;
    (v > TESTED_REKORDBOX).then(|| format!("Note: Rekordbox {} isn't verified with the analyzer yet (tested up to {}). If \
        anything looks wrong in Rekordbox, undo and report it.", dotted(v), dotted(TESTED_REKORDBOX)))
}

/// What may be written while a tempo view is loaded: the view itself, and set and crate playlists, as in Traktor (they
/// hold tracks, not the view's values: switching back leaves them, and the view's own, "@145", are for playing it).
const VIEW_WRITES: [&str; 6] = ["the tempo view", "switching back from the tempo view", "the set playlist", "removing the playlist",
                                "the crate playlists", "removing the crates"];

/// rekordbox._write: master.db found, no tempo view loaded in it (but for VIEW_WRITES), Rekordbox closed,
/// `collection` and `dry_run` in the stats, a backup (before opening), change(session, stats, today) says whether it
/// changed anything, then commit (or roll back), the mark for undo and the log lines.
fn write(db: Option<&str>, dry: bool, what: &str, stats: &mut Stats,
         change: impl FnOnce(&mut Session, &mut Stats, &str) -> Result<bool, Error>) -> Result<(), Error> {
    let path = find(db)?;
    if !VIEW_WRITES.contains(&what) {
        refuse_if_tempo_view(&path)?;
    }
    check_closed(dry, what)?;
    tk::put(stats, "collection", Json::Str(path.display().to_string()));
    tk::put(stats, "dry_run", Json::Bool(dry));
    if let Some(n) = untested_note() {
        tk::put(stats, "untested", Json::Str(n.clone()));
        host::log(&n);
    }
    let clk = write_clock()?;
    if !dry {
        super::webhistory::settle("rekordbox");  // rw::backup deletes the oldest ones
    }
    let saved = if dry { None } else { { let (keep, needed) = super::tidy::rb_keep(); Some(rw::backup(&path, &host::home().join(BACKUPS), &clk.stamp, keep, &needed).map_err(werr)?) } };
    if let Some(b) = &saved {
        // what `undo_allowed` goes by
        if VIEW_WRITES[..2].contains(&what) {
            rw::mark_view(b, rw::VIEW_ITSELF).map_err(werr)?;
        } else if let Some(st) = tempo_view_in(&path)? {
            rw::mark_view(b, &view_id(&st)?).map_err(werr)?;
        }
    }
    let ids = clk.seed.map(rw::Ids::Seeded).unwrap_or(rw::Ids::Os);
    let run = |stats: &mut Stats| -> Result<bool, Error> {
        let mut s = match Session::open(&path, clk.now, ids) {
            Ok(s) => s,
            Err(WErr::Unsupported(m)) => return Err(Error::Unsupported(m)),
            Err(e) => return Err(werr(e)),
        };
        let cues = what == "the cues";
        let was = tracks_now(&s, cues)?;
        let changed = change(&mut s, stats, &clk.date)?;
        tk::put(stats, "changed", Json::Bool(changed));
        if changed {
            tk::put_changes(stats, tracks_changed(&was, &tracks_now(&s, cues)?), vec![]);
        }
        if dry || !changed {
            drop(s);
        } else {
            s.commit().map_err(werr)?;
        }
        Ok(changed)
    };
    let changed = match run(stats) {
        Ok(c) => c,
        Err(e) => {
            // A failed write's backup: removed when nothing was written, else marked so undo can put it back (left
            // unmarked, it was the latest backup and undo refused to check it)
            if let Some(b) = &saved {
                let _ = rw::drop_if_unchanged(b, &path);
            }
            return Err(e);
        }
    };
    let Some(saved) = saved else { return Ok(()) };
    if !changed {
        std::fs::remove_dir_all(&saved)?;
        return Ok(());
    }
    rw::mark_written(&saved, &path).map_err(werr)?;
    tk::put(stats, "backup", Json::Str(saved.display().to_string()));
    host::log(&format!("Updated {}\nBackup: {}", path.display(), saved.display()));
    Ok(())
}

/// One loading of a tempo view, as a backup made over it names it.
fn view_id(st: &Json) -> Result<String, Error> {
    let at = match jget(st, "loaded_at") { Some(Json::Str(s)) => s.as_str(), _ => "" };
    Ok(format!("{} {at}", tk::g(jget(st, "bpm").unwrap_or(&Json::Null))?))
}

/// Refuses putting `backup` back (None: there is none) where it would mix up a tempo view, also with force: while one is
/// loaded only what was written over it (sets, crates) can be undone, and once it's switched back not even that, since
/// those backups hold the view's values.
fn undo_allowed(path: &Path, backup: Option<&Path>) -> Result<(), Error> {
    let loaded = match tempo_view_in(path)? { Some(st) => Some(view_id(&st)?), None => None };
    match (backup.and_then(rw::view_of), loaded) {
        (Some(v), Some(l)) if v == l => Ok(()),
        (Some(_), None) => tk::exit(super::OVER_A_VIEW),
        _ => refuse_if_tempo_view(path),
    }
}

/// rekordbox.undo(db, force): the backup restored.
pub(super) fn undo(db: Option<&str>, force: bool) -> Result<String, Error> {
    let path = find(db)?;
    undo_allowed(&path, rw::backups(&path, &host::home().join(BACKUPS)).map_err(werr)?.last().map(PathBuf::as_path))?;
    check_closed(false, "the undo")?;
    Ok(rw::undo(&path, &host::home().join(BACKUPS), force).map_err(werr)?.display().to_string())
}

/// rekordbox._content_by_path: {norm path: row} for tracks not deleted, as a dict (a later row takes an earlier
/// one's place).
fn by_path(s: &Session) -> Result<Vec<(String, rw::Content)>, Error> {
    let mut out: Vec<(String, rw::Content)> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    for c in s.contents().map_err(werr)? {
        if !c.path.truthy() || c.deleted.truthy() {
            continue;
        }
        let Val::Text(p) = &c.path else { return bad_value() };
        let k = norm(p);
        match at.get(&k) {
            Some(&i) => out[i].1 = c,
            None => {
                at.insert(k.clone(), out.len());
                out.push((k, c));
            }
        }
    }
    Ok(out)
}

/// rekordbox._genre_row: the genre's ID, made once per write.
fn genre_row(s: &mut Session, name: &str, made: &mut HashMap<String, String>) -> Result<String, Error> {
    if let Some(id) = made.get(name) {
        return Ok(id.clone());
    }
    let id = match s.genre_first(name).map_err(werr)? {
        Some(id) => id,
        None => s.add_genre(name).map_err(werr)?,
    };
    made.insert(name.to_string(), id.clone());
    Ok(id)
}

// ---- the writers -------------------------------------------------------------------------------------------------

/// rekordbox.set_colors(changes, None, dry_run): {path: (colour it must have now, new colour)}.
pub(super) fn set_colors(changes: &[(String, (Option<i64>, i64))], dry: bool) -> Result<Stats, Error> {
    // by_path's keys: a path as Rekordbox writes it ("C:/…", the copy's) finds its row on Windows too
    let want: HashMap<String, (Option<i64>, i64)> = changes.iter().map(|(p, c)| (norm(p), *c)).collect();
    let mut stats: Stats = vec![("colours_changed".into(), Json::Int(0)), ("skipped_changed_since".into(), Json::Int(0))];
    let (mut examples, mut done, mut changed) = (vec![], HashSet::new(), vec![]);
    write(None, dry, "the colours", &mut stats, |s, st, _| {
        let (mut n, mut skipped) = (0, 0);
        for (p, c) in by_path(s)? {
            let Some(&(expect, to)) = want.get(p.as_str()) else { continue };
            done.insert(p.clone());
            if rb_to_our(color_of(&c.color)?) != expect {
                skipped += 1;
                continue;
            }
            s.set_content(&c.id, "ColorID", &Val::Text(OUR_TO_RB[to as usize - 1].to_string())).map_err(werr)?;
            n += 1;
            examples.push(format!("{}: {} → {}", name_of(&p), expect.map_or("(none)", |e| COLOR_NAMES[e as usize - 1]),
                                  COLOR_NAMES[to as usize - 1]));
            changed.push(p);
        }
        tk::put(st, "colours_changed", int(n));
        tk::put(st, "skipped_changed_since", int(skipped));
        Ok(!changed.is_empty())
    })?;
    stats.push(("not_in_collection".into(), int(changes.len() - done.len())));
    stats.push(("changes".into(), strs(&examples)));
    if stats.iter().any(|(k, v)| k == "changed" && v.truthy()) && !dry && db_path().exists() {
        let mut con = Con::open(&db_path()).map_err(sql)?;
        let ps: Vec<Value> = changed.into_iter().map(Value::Text).collect();
        colledit::accept_guesses(&mut con, &ps)?;
        con.commit().map_err(sql)?;
    }
    Ok(stats)
}

/// rekordbox.set_genres(changes, None, dry_run): {path: (genre it must have now or None, new genre)}.
fn set_genres(changes: &[(String, (Option<String>, String))], dry: bool) -> Result<Stats, Error> {
    let want: HashMap<String, &(Option<String>, String)> = changes.iter().map(|(p, c)| (norm(p), c)).collect();
    let mut stats: Stats = vec![("genres_changed".into(), Json::Int(0)), ("skipped_changed_since".into(), Json::Int(0))];
    let (mut examples, mut done) = (vec![], HashSet::new());
    write(None, dry, "the genres", &mut stats, |s, st, _| {
        let mut made = HashMap::new();
        let (mut n, mut skipped) = (0, 0);
        for (p, c) in by_path(s)? {
            let Some((expect, to)) = want.get(p.as_str()) else { continue };
            done.insert(p.clone());
            let cur = c.genre.as_deref().map(library::py::strip).filter(|g| !g.is_empty());
            if cur != expect.as_deref() {
                skipped += 1;
                continue;
            }
            let g = genre_row(s, to, &mut made)?;
            s.set_genre(&c.id, Some(&g)).map_err(werr)?;
            n += 1;
            examples.push(format!("{}: {} → {to}", name_of(&p), expect.as_deref().unwrap_or("(none)")));
        }
        tk::put(st, "skipped_changed_since", int(skipped));
        tk::put(st, "genres_changed", int(n));
        Ok(n > 0)
    })?;
    stats.push(("not_in_collection".into(), int(changes.len() - done.len())));
    stats.push(("changes".into(), strs(&examples)));
    Ok(stats)
}

/// rekordbox.write_hype(hype, None, dry_run, remove, comment2_only): 'Hype NN' at the end of Comments (remove: taken
/// out again; comment2_only: Rekordbox has no Comment 2, nothing changes).
pub(super) fn write_hype(hype: &HashMap<String, i64>, dry: bool, remove: bool, comment2_only: bool) -> Result<Stats, Error> {
    let mut stats: Stats = ["comment_updated", "already_up_to_date", "kept_your_text"].iter().map(|k| (k.to_string(), Json::Int(0))).collect();
    let mut examples: Vec<String> = vec![];
    write(None, dry, "the hype", &mut stats, |s, st, _| {
        if comment2_only {
            return Ok(false);
        }
        let (mut upd, mut same, mut kept) = (0, 0, 0);
        for (p, c) in by_path(s)? {
            let want = if remove { None } else { hype.get(&p).copied() };
            if want.is_none() && !remove {
                continue;
            }
            let cur = match &c.comment {
                Val::Null => String::new(),
                Val::Text(t) => t.clone(),
                _ => return bad_value(),
            };
            let new = library::text::with_hype(Some(&cur), want);
            if new == cur {
                same += want.is_some() as usize;
                continue;
            }
            s.set_content(&c.id, "Commnt", &Val::Text(new.clone())).map_err(werr)?;
            upd += 1;
            kept += !library::py::strip(library::text::hype_sub(&cur)).is_empty() as usize;
            if examples.len() < 15 {
                examples.push(format!("{}: {} → {}", name_of(&p), if cur.is_empty() { "(empty)" } else { &cur },
                                      if new.is_empty() { "(empty)" } else { &new }));
            }
        }
        tk::put(st, "comment_updated", int(upd));
        tk::put(st, "already_up_to_date", int(same));
        tk::put(st, "kept_your_text", int(kept));
        Ok(upd > 0)
    })?;
    stats.push(("examples".into(), strs(&examples)));
    Ok(stats)
}

fn pl_name(p: &rw::Playlist) -> Option<&str> {
    p.name.text()
}

/// rekordbox._root_folder's search: the folders of this name under the root.
fn root_folders(s: &Session, name: &str) -> Result<Vec<rw::Playlist>, Error> {
    Ok(s.playlists().map_err(werr)?.into_iter()
        .filter(|p| pl_name(p) == Some(name) && p.attribute == FOLDER && p.parent.as_deref() == Some("root")).collect())
}

/// Which of the folder's playlists that `write_playlists` isn't given go: none, every one (the copy's folder is the other
/// app's lists), or other tempo views' crates (a sync's: `view_crate`).
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Prune {
    #[default]
    None,
    All,
    ViewCrates,
}

/// rekordbox.write_playlists(lists, folder, db, dry_run, first, what): {name: [paths] or None to remove}. With
/// `prune`, playlists in the folder that `lists` doesn't name go too (the copy's: one gone from Traktor stayed for good).
/// A playlist that already holds these tracks in this order is left alone (every one was deleted and made again, so a
/// sync with nothing to write rewrote master.db and made a backup). One that changed keeps its place in the folder, a
/// new one goes after the one before it in `lists`; the copy's are all made again when Traktor has them in another order.
pub(super) fn write_playlists(lists: &[(String, Option<Vec<String>>)], folder: &str, db: Option<&str>, dry: bool, first: bool,
                   what: &str, prune: Prune) -> Result<Stats, Error> {
    let mut stats: Stats = vec![
        ("folder".into(), Json::Str(folder.into())), ("playlists".into(), Json::Object(vec![])),
        ("removed".into(), Json::List(vec![])), ("replaced".into(), Json::List(vec![])),
        ("not_in_rekordbox".into(), Json::Int(0)), ("missing".into(), Json::List(vec![])),
    ];
    write(db, dry, what, &mut stats, |s, st, _| {
        let rows: HashMap<String, String> = by_path(s)?.into_iter().map(|(p, c)| (p, c.id)).collect();
        let make = lists.iter().any(|(_, v)| v.is_some());
        let parent = match root_folders(s, folder)?.into_iter().next() {
            Some(p) => p.id,
            None if make => s.create_playlist(folder, None, None, FOLDER, None).map_err(werr)?,
            None => return Ok(false),
        };
        // a dict by name: a later child takes an earlier one's place
        let mut kids: Vec<(Option<String>, rw::Playlist)> = vec![];
        for p in s.playlists().map_err(werr)? {
            if p.parent.as_deref() != Some(parent.as_str()) {
                continue;
            }
            let n = pl_name(&p).map(str::to_string);
            match kids.iter_mut().find(|k| k.0 == n) {
                Some(k) => k.1 = p,
                None => kids.push((n, p)),
            }
        }
        // where a playlist is in the folder now (writing one moves those after it)
        let place = |s: &Session, id: &str| -> Result<Option<i64>, Error> {
            Ok(s.playlists().map_err(werr)?.into_iter().find(|p| p.id == id).and_then(|p| p.seq))
        };
        let in_order = prune != Prune::All || {
            let seqs: Vec<Option<i64>> = lists.iter().filter_map(|(n, _)| kids.iter().find(|k| k.0.as_deref() == Some(n.as_str()))).map(|k| k.1.seq).collect();
            seqs.is_sorted()
        };
        let (mut fresh, mut before): (HashSet<String>, Option<String>) = (HashSet::new(), None);
        let (mut written, mut removed, mut replaced, mut missing, mut n_missing): (Stats, Vec<String>, Vec<String>, Vec<String>, i64) =
            (vec![], vec![], vec![], vec![], 0);
        for (name, paths) in lists {
            let mut tracks: Vec<String> = vec![];
            for p in paths.iter().flatten() {
                match rows.get(&norm(p)) {
                    None => {
                        n_missing += 1;
                        missing.push(p.clone());
                    }
                    Some(c) => tracks.push(c.clone()),
                }
            }
            if paths.is_some() {
                tk::put(&mut written, name, int(tracks.len()));
            }
            let mut seq = None;
            if let Some(i) = kids.iter().position(|k| k.0.as_deref() == Some(name.as_str())) {
                let (_, old) = kids.remove(i);
                seq = place(s, &old.id)?;
                if paths.is_some() && in_order && old.attribute == PLAYLIST && (!first || seq == Some(1))
                    && s.playlist_tracks(&old.id).map_err(werr)? == tracks
                {
                    before = Some(old.id);
                    continue;
                }
                s.delete_playlist(&old.id).map_err(werr)?;
                if paths.is_none() { removed.push(name.clone()) } else { replaced.push(name.clone()) }
            } else if let Some(b) = &before {
                seq = place(s, b)?.map(|n| n + 1);
            } else if let Some(k) = lists.iter().find_map(|(n, _)| kids.iter().find(|k| k.0.as_deref() == Some(n.as_str()))) {
                seq = place(s, &k.1.id)?;
            }
            if paths.is_none() {
                continue;
            }
            let others = s.playlists().map_err(werr)?.iter().filter(|p| p.parent.as_deref() == Some(parent.as_str())).count() as i64;
            let seq = if first { Some(1) } else { seq.filter(|n| in_order && (1..=others + 1).contains(n)) };
            let pl = s.create_playlist(name, Some(&parent), seq, PLAYLIST, None).map_err(werr)?;
            for (n, c) in (1..).zip(&tracks) {
                s.add_to_playlist(&pl, c, Some(n)).map_err(werr)?;
            }
            fresh.insert(name.clone());
            before = Some(pl);
        }
        if prune != Prune::None {
            let (gone, stay) = std::mem::take(&mut kids).into_iter()
                .partition(|k: &(Option<String>, rw::Playlist)| prune == Prune::All || k.0.as_deref().is_some_and(super::view_crate));
            kids = stay;
            for (name, p) in gone {
                s.delete_playlist(&p.id).map_err(werr)?;
                removed.push(name.unwrap_or_default());
            }
        }
        if kids.is_empty() && written.is_empty() {
            s.delete_playlist(&parent).map_err(werr)?;
        }
        let changed = !fresh.is_empty() || !removed.is_empty();
        let n = |v: &Json| if let Json::Int(i) = v { usize::try_from(*i).ok() } else { None };
        let rows = written.iter().filter(|(name, _)| fresh.contains(name)).map(|(name, v)| (name, replaced.contains(name).then_some(0), n(v))).chain(removed.iter().map(|name| (name, Some(0), None)));
        tk::put_changes(st, vec![], rows.map(|(name, was, tracks)| {
            let mut j = library::changes::list(&format!("{folder} / {name}"), "playlist", was, tracks);
            if let Json::Object(o) = &mut j {
                o.retain(|(k, _)| k != "was"); // how many it had isn't read
            }
            j
        }).collect());
        tk::put(st, "playlists", Json::Object(written));
        tk::put(st, "removed", strs(&removed));
        tk::put(st, "replaced", strs(&replaced));
        tk::put(st, "not_in_rekordbox", Json::Int(n_missing));
        tk::put(st, "missing", strs(&missing));
        Ok(changed)
    })?;
    Ok(stats)
}

// ---- one track's fields: the tempo view and edit ----------------------------------------------------------------

/// The fields tempo_load, tempo_unload and set_track change, as rekordbox.py names them.
const FIELDS: [&str; 3] = ["Genre", "ColorID", "Commnt"];

/// {Genre: name or None, ColorID: str(c.ColorID or "0"), Commnt: c.Commnt or ""}, in FIELDS' order.
fn cur_fields(c: &rw::Content) -> Result<[Option<String>; 3], Error> {
    let color = match &c.color {
        Val::Null | Val::Int(0) => "0".to_string(),
        Val::Int(n) => n.to_string(),
        Val::Text(t) if t.is_empty() => "0".to_string(),
        Val::Text(t) => t.clone(),
        _ => return bad_value(),
    };
    let comment = match &c.comment {
        Val::Null => String::new(),
        Val::Text(t) => t.clone(),
        _ => return bad_value(),
    };
    Ok([c.genre.clone(), Some(color), Some(comment)])
}

fn field_at(f: &str) -> Result<usize, Error> {
    FIELDS.iter().position(|x| *x == f).or_bad()
}

/// rekordbox._set_fields: Genre through its row (None or "" clears it), the others as they are.
fn set_fields(s: &mut Session, id: &str, fields: &[(String, Option<String>)], made: &mut HashMap<String, String>) -> Result<(), Error> {
    for (f, w) in fields {
        if f == "Genre" {
            let g = match w.as_deref().filter(|w| !w.is_empty()) {
                Some(w) => Some(genre_row(s, w, made)?),
                None => None,
            };
            s.set_genre(id, g.as_deref()).map_err(werr)?;
        } else {
            field_at(f)?;
            s.set_content(id, f, &w.clone().map_or(Val::Null, Val::Text)).map_err(werr)?;
        }
    }
    Ok(())
}

/// One track's values in the view, as tempo.load_rekordbox builds them: the genre (None to keep), the colour's
/// positions (None when the colour is held: kept) and the hype.
pub(super) struct ViewRb {
    pub genre: Option<String>,
    pub colour: Option<(Option<f64>, Option<f64>)>,
    pub hype: Option<i64>,
}

/// rekordbox.tempo_load(view, None, dry_run): (stats, remembered {path: {field: [yours, view]}}).
pub(super) fn tempo_load(view: &HashMap<String, ViewRb>, dry: bool) -> Result<(Stats, Vec<(String, Json)>), Error> {
    let mut stats: Stats = LOAD_COUNTS.iter().map(|k| (k.to_string(), Json::Int(0))).collect();
    let (mut remembered, mut examples): (Vec<(String, Json)>, Vec<String>) = (vec![], vec![]);
    write(None, dry, VIEW_WRITES[0], &mut stats, |s, st, _| load_in(s, st, view, &mut remembered, &mut examples))?;
    stats.push(("examples".into(), strs(&examples)));
    Ok((stats, remembered))
}

const LOAD_COUNTS: [&str; 4] = ["tracks_in_view", "genres_set", "colours_moved", "hype_set"];

/// tempo_load's change in an open session: the view's values in, what they replaced remembered.
fn load_in(s: &mut Session, st: &mut Stats, view: &HashMap<String, ViewRb>, remembered: &mut Vec<(String, Json)>,
           examples: &mut Vec<String>) -> Result<bool, Error> {
    let show = |f: &str, x: &Option<String>| -> Result<String, Error> {
        if f == "ColorID" {
            let o = rb_to_our(rbl::color_id(&x.clone().map_or(Val::Null, Val::Text)).map_err(Error::Unsupported)?);
            return Ok(o.map_or("no colour".into(), |o| COLOR_NAMES[o as usize - 1].to_string()));
        }
        Ok(x.clone().filter(|x| !x.is_empty()).unwrap_or_else(|| "(empty)".into()))
    };
    {
        let mut made = HashMap::new();
        let mut n = [0i64; 4];
        for (p, c) in by_path(s)? {
            let Some(v) = view.get(&p) else { continue };
            n[0] += 1;
            let cur = cur_fields(&c)?;
            let mut want: Vec<(usize, Option<String>)> = vec![];
            if let Some(g) = v.genre.as_ref().filter(|g| !g.is_empty()) {
                want.push((0, Some(g.clone())));
            }
            if let Some((vp, np)) = v.colour {
                let yours = rb_to_our(color_of(&c.color)?);
                let col = library::tempo::shifted_colour(yours, vp, np).map_err(|e| Error::Py(format!("ValueError: {e}")))?;
                if let Some(col) = col.filter(|c| *c != 0) {
                    want.push((1, Some(OUR_TO_RB[col as usize - 1].to_string())));
                }
            }
            if let Some(h) = v.hype {
                want.push((2, Some(library::text::with_hype(cur[2].as_deref(), Some(h)))));
            }
            let changed: Vec<(usize, Option<String>, Option<String>)> = want.into_iter()
                .filter(|(f, w)| *w != cur[*f]).map(|(f, w)| (f, cur[f].clone(), w)).collect();
            if changed.is_empty() {
                continue;
            }
            let fields: Vec<(String, Option<String>)> = changed.iter().map(|(f, _, w)| (FIELDS[*f].to_string(), w.clone())).collect();
            set_fields(s, &c.id, &fields, &mut made)?;
            let ostr = |x: &Option<String>| x.clone().map_or(Json::Null, Json::Str);
            tk::put(remembered, &p, Json::Object(changed.iter()
                .map(|(f, a, b)| (FIELDS[*f].to_string(), Json::List(vec![ostr(a), ostr(b)]))).collect()));
            let has = |k: usize| changed.iter().any(|x| x.0 == k);
            n[1] += has(0) as i64;
            n[2] += has(1) as i64;
            n[3] += has(2) as i64;
            if examples.len() < 12 && (has(0) || has(1)) {
                let parts: Vec<String> = changed.iter().filter(|x| x.0 != 2)
                    .map(|(f, a, b)| Ok(format!("{} → {}", show(FIELDS[*f], a)?, show(FIELDS[*f], b)?))).collect::<Result<_, Error>>()?;
                examples.push(format!("{}: {}", name_of(&p), parts.join("; ")));
            }
        }
        for (k, v) in LOAD_COUNTS.iter().zip(n) {
            tk::put(st, k, Json::Int(v));
        }
        Ok(!remembered.is_empty())
    }
}

/// One track's remembered changes: (field, yours, the view's).
pub(super) type Remembered = Vec<(String, Option<String>, Option<String>)>;

/// rekordbox.tempo_unload(tracks, None, dry_run): what tempo_load remembered put back; a field changed in Rekordbox
/// while the view was loaded is kept.
pub(super) fn tempo_unload(tracks: &HashMap<String, Remembered>, dry: bool) -> Result<Stats, Error> {
    check_fields(tracks)?;
    let mut stats: Stats = vec![("restored".into(), Json::Int(0)), ("kept_your_changes".into(), Json::Int(0))];
    let mut kept: Vec<String> = vec![];
    write(None, dry, VIEW_WRITES[1], &mut stats, |s, st, _| unload_in(s, st, tracks, &mut kept))?;
    stats.push(("kept".into(), strs(&kept)));
    Ok(stats)
}

fn check_fields(tracks: &HashMap<String, Remembered>) -> Result<(), Error> {
    for t in tracks.values() {
        for (f, _, _) in t {
            field_at(f)?; // Python would setattr any other name
        }
    }
    Ok(())
}

/// `tempo load --switch` / `--previous` in Rekordbox: back to normal (`tracks`, what the loaded view remembered) and
/// `view` in, in one write as Traktor's switch: one backup, and the preview is the real change.
pub(super) fn tempo_switch(tracks: &HashMap<String, Remembered>, view: &HashMap<String, ViewRb>, dry: bool)
                           -> Result<(Stats, Vec<(String, Json)>), Error> {
    check_fields(tracks)?;
    let mut stats: Stats = LOAD_COUNTS.iter().chain(&["restored", "kept_your_changes"]).map(|k| (k.to_string(), Json::Int(0))).collect();
    let (mut remembered, mut examples, mut kept): (Vec<(String, Json)>, Vec<String>, Vec<String>) = (vec![], vec![], vec![]);
    write(None, dry, VIEW_WRITES[0], &mut stats, |s, st, _| {
        let back = unload_in(s, st, tracks, &mut kept)?;
        let put = load_in(s, st, view, &mut remembered, &mut examples)?;
        Ok(back || put)
    })?;
    stats.push(("examples".into(), strs(&examples)));
    stats.push(("kept".into(), strs(&kept)));
    Ok((stats, remembered))
}

/// tempo_unload's change in an open session: what the view remembered put back where it still holds the view's value.
fn unload_in(s: &mut Session, st: &mut Stats, tracks: &HashMap<String, Remembered>, kept: &mut Vec<String>) -> Result<bool, Error> {
    {
        let mut made = HashMap::new();
        let (mut restored, mut keep) = (0i64, 0i64);
        for (p, c) in by_path(s)? {
            let Some(t) = tracks.get(&p) else { continue };
            let cur = cur_fields(&c)?;
            let mut back: Vec<(String, Option<String>)> = vec![];
            for (f, yours, view) in t {
                let now = &cur[field_at(f)?];
                if now == view {
                    match back.iter_mut().find(|x| x.0 == *f) {
                        Some(x) => x.1 = yours.clone(),
                        None => back.push((f.clone(), yours.clone())),
                    }
                    restored += 1;
                } else if now != yours {
                    keep += 1;
                    if kept.len() < 30 {
                        let e = |x: &Option<String>| x.clone().filter(|x| !x.is_empty()).unwrap_or_else(|| "(empty)".into());
                        kept.push(format!("{}: {f} {} (view had {})", name_of(&p), e(now), e(view)));
                    }
                }
            }
            set_fields(s, &c.id, &back, &mut made)?;
        }
        tk::put(st, "restored", Json::Int(restored));
        tk::put(st, "kept_your_changes", Json::Int(keep));
        Ok(restored > 0)
    }
}

/// The sync step `keys` in Rekordbox, as library::write::set_keys in Traktor: each (path, the key it was chosen over, the
/// key chosen; Camelot) where the track still has the key it was chosen over, into KeyID under Rekordbox's own name
/// for it (rekordbox::classic_name; its djmdKey row, added when there's none). The pass: changed, already the chosen
/// key, another key (left alone, with the one it has).
pub(super) fn set_keys(changes: &[(String, String, String)], dry: bool) -> Result<(Stats, library::write::KeyPass), Error> {
    let mut stats: Stats = vec![("keys_changed".into(), Json::Int(0))];
    let mut pass = library::write::KeyPass::default();
    let by: HashMap<String, &(String, String, String)> = changes.iter().map(|c| (norm(&c.0), c)).collect();
    write(None, dry, "the keys", &mut stats, |s, st, _| {
        let mut made: HashMap<String, String> = HashMap::new();
        for (p, c) in by_path(s)? {
            let Some((path, from, to)) = by.get(&p).copied() else { continue };
            let now = s.key_of(&c.id).map_err(werr)?.and_then(|k| rbl::key_camelot(Some(&k)));
            if now.as_deref() == Some(to.as_str()) {
                pass.already.push(path.clone());
                continue;
            }
            if now.as_deref() != Some(from.as_str()) {
                pass.other.push((path.clone(), now));
                continue;
            }
            let name = rbl::classic_name(to).ok_or_else(|| Error::Py(format!("ValueError: {to} isn't a key")))?;
            let id = match made.get(&name) {
                Some(id) => id.clone(),
                None => {
                    let id = s.key_row(&name).map_err(werr)?;
                    made.insert(name, id.clone());
                    id
                }
            };
            s.set_content(&c.id, "KeyID", &Val::Text(id)).map_err(werr)?;
            pass.changed.push(path.clone());
        }
        tk::put(st, "keys_changed", Json::Int(pass.changed.len() as i64));
        Ok(!pass.changed.is_empty())
    })?;
    Ok((stats, pass))
}

/// `names` in Rekordbox, as names_stamp's renames in Traktor: each track's artist or title set to the file's corrected
/// name where Rekordbox still shows the one it had (`from`); one write, backup and undo as every write. The renames done.
pub(super) fn set_names(set: &[library::names::Rename], dry: bool, stats: &mut Stats) -> Result<usize, Error> {
    let by: HashMap<String, Vec<&library::names::Rename>> = set.iter().fold(HashMap::new(), |mut m, r| {
        m.entry(norm(&r.path)).or_insert_with(Vec::new).push(r);
        m
    });
    let mut done = 0;
    let mut st: Stats = vec![];
    write(None, dry, "the names", &mut st, |s, _, _| {
        for (p, c) in by_path(s)? {
            let Some(rs) = by.get(&p) else { continue };
            let (artist, title) = s.names_of(&c.id).map_err(werr)?;
            for r in rs {
                let now = if r.field == "artist" { &artist } else { &title };
                if library::text::nfc(now.as_deref().unwrap_or("").trim()) != library::text::nfc(r.from.trim()) {
                    continue; // changed in Rekordbox since: left alone
                }
                if r.field == "artist" {
                    let id = if r.to.is_empty() { Val::Null } else { Val::Text(s.artist_row(&r.to).map_err(werr)?) };
                    s.set_content(&c.id, "ArtistID", &id).map_err(werr)?;
                } else {
                    s.set_content(&c.id, "Title", &Val::Text(r.to.clone())).map_err(werr)?;
                }
                done += 1;
            }
        }
        Ok(done > 0)
    })?;
    for (k, v) in st.into_iter().filter(|(k, _)| k == "backup" || k == "untested") {
        tk::put(stats, &k, v);
    }
    tk::put(stats, "renamed_in_traktor", Json::Int(done as i64));
    Ok(done)
}

/// rekordbox.set_track(path, colour, genre, hype, None, dry_run): one track's colour (our 1-7), genre (Some("")
/// clears it), key (Camelot, into KeyID under Rekordbox's own name, as the hand edit does in Traktor) and the Hype in
/// Comment only where Comment already has one; None leaves a field as it is.
pub(super) fn set_track(path: &str, colour: Option<i64>, genre: Option<String>, key: Option<&str>, hype: Option<i64>, dry: bool)
                        -> Result<Stats, Error> {
    // a tempo view loaded: `write` refuses
    let mut stats: Stats = vec![("changed_fields".into(), Json::List(vec![]))];
    let at = norm(path);
    write(None, dry, "this edit", &mut stats, |s, st, _| {
        let Some((_, c)) = by_path(s)?.into_iter().find(|(p, _)| *p == at) else {
            // not an error: the edit still lands in the analyzer (and the backup is dropped)
            tk::put(st, "not_in_collection", Json::Bool(true));
            return Ok(false);
        };
        let cur = cur_fields(&c)?;
        let mut want: Vec<(usize, Option<String>)> = vec![];
        if let Some(k) = colour.filter(|k| *k != 0) {
            if !(1..=7).contains(&k) {
                return bad_value();
            }
            want.push((1, Some(OUR_TO_RB[k as usize - 1].to_string())));
        }
        if let Some(g) = &genre {
            want.push((0, Some(g.clone()).filter(|g| !g.is_empty())));
        }
        if let Some(h) = hype
            && library::text::hype_at(cur[2].as_deref().unwrap_or("")).is_some()
        {
            want.push((2, Some(library::text::with_hype(cur[2].as_deref(), Some(h)))));
        }
        let changed: Vec<(String, Option<String>)> = want.into_iter().filter(|(f, w)| *w != cur[*f])
            .map(|(f, w)| (FIELDS[f].to_string(), w)).collect();
        set_fields(s, &c.id, &changed, &mut HashMap::new())?;
        let mut names: Vec<String> = changed.iter().map(|x| x.0.clone()).collect();
        if let Some(k) = key {
            let name = rbl::classic_name(k).ok_or_else(|| Error::Py(format!("ValueError: {k} isn't a key")))?;
            // the same key in another notation ("4A", "9m" for Fm) is left as it is
            if rbl::key_camelot(s.key_of(&c.id).map_err(werr)?.as_deref()) != rbl::key_camelot(Some(&name)) {
                let id = s.key_row(&name).map_err(werr)?;
                s.set_content(&c.id, "KeyID", &Val::Text(id)).map_err(werr)?;
                names.push("Key".into());
            }
        }
        names.sort();
        tk::put(st, "changed_fields", strs(&names));
        Ok(!names.is_empty())
    })?;
    Ok(stats)
}

/// One of a track's cue rows as write_cues and shift_grids change them.
struct Q {
    id: String,
    kind: Option<i64>,
    in_ms: Option<i64>,
    out_ms: Option<i64>,
}

fn slot(q: &Q) -> i64 {
    q.kind.and_then(|k| rbl::HOT_CUE_KINDS.iter().position(|x| *x == k)).map_or(-1, |i| i as i64)
}

fn is_loop(q: &Q) -> bool {
    matches!((q.in_ms, q.out_ms), (Some(i), Some(o)) if o > i)
}

fn cue_rows(s: &Session, content: &str) -> Result<Vec<Q>, Error> {
    Ok(s.cues(content).map_err(werr)?.into_iter().map(|c| Q { id: c.id, kind: c.kind, in_ms: c.in_ms, out_ms: c.out_ms }).collect())
}

/// A grids() entry's all_cues as cues.resolve takes them.
fn all_cues(g: &rbl::Grid) -> Vec<library::cues::Cue> {
    g.cues.iter().map(|c| library::cues::Cue { ms: c.ms, kind: Some(if c.loop_ { "loop" } else { "cue" }.into()), hotcue: c.hotcue }).collect()
}

/// cues.same_grid(key, bpm, grid_ms): the approval's grid is this one.
fn same_grid(key: &str, bpm: f64, grid_ms: f64) -> bool {
    key.split_once('|').map_or(key, |(_, r)| r) == format!("{bpm:.4}|{grid_ms:.3}")
}

/// What cues.resolve gave for one track, as write_cues applies it.
struct CuePlan {
    moves: Vec<(i64, f64, f64)>,
    adds: Vec<(library::cues::Add, i64)>,
    renum: Vec<(i64, f64, i64)>,
    removes: Vec<(i64, f64, String)>,
}

/// rekordbox.write_cues(paths, plan_for, db, dry_run, stats).
fn write_cues(want: &HashSet<String>, db: Option<&str>, dry: bool, stats: &mut Stats,
              mut plan_for: impl FnMut(&str, &rbl::Grid) -> Result<Option<CuePlan>, Error>) -> Result<(), Error> {
    write(db, dry, "the cues", stats, |s, _, _| {
        let mut changed = false;
        for (p, d) in s.grids(true, norm).map_err(werr)? {
            if !want.contains(&p) {
                continue;
            }
            let Some(got) = plan_for(&p, &d)? else { continue };
            let sh = d.shift_ms;
            let mut rows = cue_rows(s, &d.content_id)?;
            let find = |rows: &[Q], sl: i64, ms: f64, kind: Option<&str>| -> Result<usize, Error> {
                rows.iter().position(|q| q.in_ms.is_some_and(|i| slot(q) == sl && (i as f64 + sh - ms).abs() < 1.0
                    && kind.is_none_or(|k| (if is_loop(q) { "loop" } else { "cue" }) == k))).or_bad()
            };
            for (h, ms, kind) in &got.removes {
                let i = find(&rows, *h, *ms, Some(kind))?;
                let q = rows.remove(i);
                s.delete_cue(&q.id).map_err(werr)?;
            }
            for (h, from, to) in &got.moves {
                let i = find(&rows, *h, *from, None)?;
                let length = if is_loop(&rows[i]) { Some(rows[i].out_ms.unwrap_or(0) - rows[i].in_ms.unwrap_or(0)) } else { None };
                let new_in = pround(to - sh)?;
                let q = &mut rows[i];
                s.set_cue(&q.id, "InMsec", &Val::Int(new_in)).map_err(werr)?;
                q.in_ms = Some(new_in);
                s.set_cue(&q.id, "CueMicrosec", &Val::Int(new_in * 1000)).map_err(werr)?;
                if let Some(l) = length {
                    s.set_cue(&q.id, "OutMsec", &Val::Int(new_in + l)).map_err(werr)?;
                    q.out_ms = Some(new_in + l);
                }
            }
            let mut hits = vec![];
            for (h, ms, to) in &got.renum {
                hits.push((find(&rows, *h, *ms, None)?, *to));
            }
            for (i, to) in hits {
                let k = if to >= 0 { rbl::HOT_CUE_KINDS[to as usize] } else { 0 };
                s.set_cue(&rows[i].id, "Kind", &Val::Int(k)).map_err(werr)?;
                rows[i].kind = Some(k);
            }
            for (a, sl) in &got.adds {
                let in_ms = pround(a.ms - sh)?;
                let lp = a.kind == "loop" && a.len_ms > 0.0;
                let id = s.unused_id_for("djmdCue").map_err(werr)?;
                let uuid = s.uuid4();
                let i = |v: i64| Val::Int(v);
                let cols: Vec<(String, Val)> = vec![
                    ("ID".into(), Val::Text(id)), ("ContentID".into(), Val::Text(d.content_id.clone())),
                    ("ContentUUID".into(), d.content_uuid.clone()), ("UUID".into(), Val::Text(uuid)),
                    ("InMsec".into(), i(in_ms)), ("OutMsec".into(), i(if lp { in_ms + pround(a.len_ms)? } else { -1 })),
                    ("Kind".into(), i(if *sl >= 0 { rbl::HOT_CUE_KINDS[*sl as usize] } else { 0 })),
                    ("Comment".into(), Val::Text(a.name.clone())), ("Color".into(), i(-1)),
                    ("ColorTableIndex".into(), i(if lp { CUE_COLOR_LOOP } else if *sl >= 0 { CUE_COLOR_POINT } else { 0 })),
                    ("ActiveLoop".into(), i(0)), ("BeatLoopSize".into(), i(-1)), ("CueMicrosec".into(), i(in_ms * 1000)),
                    ("InFrame".into(), i(0)), ("InMpegFrame".into(), i(0)), ("InMpegAbs".into(), i(0)),
                    ("OutFrame".into(), i(0)), ("OutMpegFrame".into(), i(0)), ("OutMpegAbs".into(), i(0)),
                ];
                s.add_cue(&cols).map_err(werr)?;
            }
            changed = changed || !(got.moves.is_empty() && got.adds.is_empty() && got.renum.is_empty() && got.removes.is_empty());
        }
        Ok(changed)
    })
}

/// rekordbox._anlz_grid: (.DAT path, its PQTZ beats) for an analysed track, else None.
fn anlz_grid(s: &Session, db_dir: &Path, content: &str) -> Result<(Option<(PathBuf, Beats)>, f64), Error> {
    let (a, len) = s.content_anlz(content).map_err(werr)?;
    let length = match len {
        Val::Null => 0.0,
        Val::Int(i) => i as f64,
        Val::Real(f) => f,
        _ => return bad_value(),
    };
    let a = match a {
        Val::Null => return Ok((None, length)),
        Val::Text(t) if t.is_empty() => return Ok((None, length)),
        Val::Text(t) => t,
        _ => return bad_value(),
    };
    let rel = a.trim_start_matches(['/', '\\']);
    let mut dat = db_dir.join("share").join(rel);
    if dat.file_name().is_none() {
        return bad_value();
    }
    dat.set_extension("DAT");
    let beats = if dat.is_file() { library::anlz::read_grid(&dat) } else { None };
    Ok((beats.map(|b| (dat, b)), length))
}

/// rekordbox._grid_entries: (beat, tempo, time) for one steady tempo, beat 1 at t0 seconds.
fn grid_entries(t0: f64, bpm: f64, length_s: f64) -> Result<Vec<(i64, i64, i64)>, Error> {
    let beat = 60.0 / bpm;
    let mut k = (-t0 / beat - 1e-9).ceil() as i64;
    let tempo = pround(bpm * 100.0)?;
    let mut out = vec![];
    loop {
        let t = t0 + k as f64 * beat;
        if t > length_s {
            break;
        }
        out.push((k.rem_euclid(4) + 1, tempo, pround(t * 1000.0)?));
        k += 1;
    }
    Ok(out)
}

/// rekordbox._set_grid: the .DAT with a steady grid and the .EXT without its PQT2, queued.
fn set_grid(dat: &Path, t0: f64, bpm: f64, length_s: f64, files: &mut Vec<(PathBuf, Vec<u8>)>) -> Result<Vec<(i64, i64, i64)>, Error> {
    let entries = grid_entries(t0, bpm, length_s)?;
    files.extend(library::anlz::set_grid(dat, &entries).map_err(Error::Unsupported)?);
    Ok(entries)
}

fn tempos(beats: &[(u16, u16, u32)]) -> usize {
    beats.iter().map(|b| b.1).collect::<HashSet<_>>().len()
}

/// rekordbox._save_anlz after a committed write.
fn save_anlz(stats: &Stats, files: &[(PathBuf, Vec<u8>)]) -> Result<(), Error> {
    if let Some((_, Json::Str(b))) = stats.iter().find(|(k, _)| k == "backup") {
        rw::save_anlz(Path::new(b), files).map_err(werr)?;
    }
    Ok(())
}

/// Traktor's beat grid for a track as cues.grids(nml) reads it (gridded tracks only): bpm, grid_ms and its own cue
/// points and loops (ms, loop, hotcue, name, bars), by time.
#[derive(Clone)]
pub(super) struct TkTrack {
    pub(super) bpm: f64,
    pub(super) grid_ms: f64,
    pub(super) cues: Vec<TkCue>,
    /// every non-grid cue's hot-cue slot (all_cues' hotcues: fade and load markers take slots too)
    pub(super) held: Vec<i64>,
    /// all_cues: every non-grid cue as (ms, type as CUE_TYPES names it, hotcue), in the entry's order
    pub(super) every: Vec<(f64, Option<String>, i64)>,
    /// marks: your fade-in, fade-out and load markers (ms, type, hotcue, name), by time
    pub(super) marks: Vec<(f64, String, i64, Option<String>)>,
}

/// cues.CUE_TYPES.get(t, t).
pub(super) fn cue_type(t: Option<&str>) -> Option<String> {
    Some(match t? {
        "0" => "cue",
        "1" => "fade-in",
        "2" => "fade-out",
        "3" => "load",
        "4" => "grid",
        "5" => "loop",
        x => x,
    }.to_string())
}

/// cues.grids(path) on Traktor's collection: {path: track} as a dict. A value Python's float()/int() raises on is a
/// hand-off. Kept while the file stays the same (`tk::memo`: the web page's Tracks list asks on every request); paths
/// that share an entry still share one track.
pub(super) fn tk_grids(path: &Path) -> Result<Vec<(String, Rc<TkTrack>)>, Error> {
    let (tracks, at) = tk::memo("tk_grids", path, || {
        let mut tracks: Vec<TkTrack> = vec![];
        let mut seen: HashMap<*const TkTrack, usize> = HashMap::new();
        let at: Vec<(String, usize)> = tk_grids_read(path)?.into_iter().map(|(p, d)| {
            let i = *seen.entry(Rc::as_ptr(&d)).or_insert_with(|| { tracks.push((*d).clone()); tracks.len() - 1 });
            (p, i)
        }).collect();
        Ok((tracks, at))
    })?;
    let tracks: Vec<Rc<TkTrack>> = tracks.into_iter().map(Rc::new).collect();
    Ok(at.into_iter().map(|(p, i)| (p, tracks[i].clone())).collect())
}

fn tk_grids_read(path: &Path) -> Result<Vec<(String, Rc<TkTrack>)>, Error> {
    let text = library::traktor::read_text(path)?;
    let (Some(c0), Some(c1)) = (text.find("<COLLECTION"), text.find("</COLLECTION>")) else { return bad_value() };
    let body = if c1 >= c0 { &text[c0..c1] } else { "" };
    let mut out: Vec<(String, Rc<TkTrack>)> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new(); // a path's place in `out` (a dict's key)
    let num = |v: Option<&str>| v.and_then(library::py::float).or_bad();
    for e in library::traktor::entries(body) {
        let tag = |n: &str| library::traktor::search_tag(e, n, 0).map(|(a, b)| library::traktor::attrs(&e[a..b]));
        let (Some(loc), Some(tm)) = (tag("LOCATION"), tag("TEMPO")) else { continue };
        let cues: Vec<library::traktor::Attrs> = library::traktor::findall_tags(e, "CUE_V2").into_iter().map(library::traktor::attrs).collect();
        let get = |a: &library::traktor::Attrs, k: &str| library::traktor::get(a, k).map(str::to_string);
        let b = get(&tm, "BPM").filter(|b| !b.is_empty()).unwrap_or("0".into());
        let Some(bpm) = library::py::float(&b) else { continue };
        let g = cues.iter().find(|c| library::traktor::get(c, "TYPE") == Some("4"));
        let Some(g) = g.filter(|_| bpm > 0.0) else { continue };
        let beat_ms = 60000.0 / bpm;
        let mut own = vec![];
        let mut held = vec![];
        let mut every = vec![];
        let mut marks = vec![];
        for c in &cues {
            let t = get(c, "TYPE");
            if t.as_deref() == Some("4") {
                continue;
            }
            let ms = num(library::traktor::get(c, "START"))?;
            let hot = match library::traktor::get(c, "HOTCUE") {
                None => -1,
                Some(h) => i64::try_from(library::py::int(h).or_bad()?).map_err(un)?,
            };
            held.push(hot);
            every.push((ms, cue_type(t.as_deref()), hot));
            if matches!(t.as_deref(), Some("1") | Some("2") | Some("3")) {
                marks.push((ms, cue_type(t.as_deref()).unwrap_or_default(), hot, get(c, "NAME")));
            }
            if matches!(t.as_deref(), Some("0") | Some("5")) {
                let lp = t.as_deref() == Some("5");
                let bars = if lp {
                    let l = num(Some(library::traktor::get(c, "LEN").filter(|l| !l.is_empty()).unwrap_or("0")))?;
                    Some(rbl::round2(l / beat_ms / 4.0))
                } else {
                    None
                };
                own.push((ms, lp, hot, get(c, "NAME"), bars));
            }
        }
        own.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        marks.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let d = Rc::new(TkTrack { bpm, grid_ms: num(library::traktor::get(g, "START"))?, cues: own, held, every, marks });
        for p in library::traktor::location_paths(&loc) {
            match at.get(&p) {
                Some(&i) => out[i].1 = d.clone(),
                None => {
                    at.insert(p.clone(), out.len());
                    out.push((p, d.clone()));
                }
            }
        }
    }
    Ok(out)
}

/// rekordbox.write_grids(tk, db, dry_run): Traktor's grids into the analysed tracks' ANLZ files.
fn write_grids(tk: &[(String, Rc<TkTrack>)], db: Option<&str>, dry: bool) -> Result<Stats, Error> {
    let mut stats: Stats = vec![("tracks".into(), Json::Int(0)), ("not_analysed".into(), Json::List(vec![])),
                                ("changes".into(), Json::List(vec![]))];
    let mut files: Vec<(PathBuf, Vec<u8>)> = vec![];
    let (mut not_analysed, mut changes, mut skipped, mut n) = (vec![], vec![], vec![], 0);
    let dir = find(db)?.parent().map(Path::to_path_buf).unwrap_or_default();
    write(db, dry, "the beat grids", &mut stats, |s, st, _| {
        let have: HashMap<String, rbl::Grid> = s.grids(true, norm).map_err(werr)?.into_iter().collect();
        for (p, t) in tk {
            let Some(d) = have.get(p) else { continue };
            let (got, length) = anlz_grid(s, &dir, &d.content_id)?;
            if let Some(gm) = d.grid_ms {
                let bar = 4.0 * 60000.0 / t.bpm;
                let dd = (gm - t.grid_ms).rem_euclid(bar);
                let same = (d.bpm - t.bpm).abs() <= 0.005 && dd.min(bar - dd) < 1.0;
                if same && got.as_ref().is_none_or(|g| tempos(&g.1) <= 1) {
                    continue;
                }
                if library::cues::one_frame_apart(p, gm, t.grid_ms, t.bpm) {
                    skipped.push(library::cues::one_frame_note(&name_of(p), "Traktor"));
                    continue;
                }
            }
            let Some((dat, _)) = got else {
                not_analysed.push(name_of(p));
                continue;
            };
            set_grid(&dat, (t.grid_ms - d.shift_ms) / 1000.0, t.bpm, length, &mut files)?;
            s.set_content(&d.content_id, "BPM", &Val::Int(pround(t.bpm * 100.0)?)).map_err(werr)?;
            n += 1;
            changes.push(if d.bpm != 0.0 && (d.bpm - t.bpm).abs() > 0.005 {
                format!("{}: {} → {} BPM", name_of(p), library::tempo::fmt_g(d.bpm), library::tempo::fmt_g(t.bpm))
            } else {
                format!("{}: beat 1 moved to Traktor's", name_of(p))
            });
        }
        tk::put(st, "tracks", int(n));
        tk::put(st, "not_analysed", strs(&not_analysed));
        tk::put(st, "skipped", strs(&skipped));
        Ok(!files.is_empty())
    })?;
    if !not_analysed.is_empty() {
        changes.push(format!("{} track(s) not analysed in Rekordbox yet (analyse them there, then sync again): {}",
                             not_analysed.len(), not_analysed[..not_analysed.len().min(5)].join(", ")));
    }
    tk::put(&mut stats, "changes", strs(&changes));
    if !dry {
        save_anlz(&stats, &files)?;
    }
    Ok(stats)
}

/// rekordbox.shift_grids(todo, gridfix.same, db, dry_run): the approved grid fixes. done: (path, shift, bpm, new grid).
fn shift_grids(todo: &[GridRow], db: Option<&str>, dry: bool) -> Result<(Stats, GridDone), Error> {
    let mut stats: Stats = ["tracks", "cues_moved"].iter().map(|k| (k.to_string(), Json::Int(0)))
        .chain(["skipped", "tempo_changes", "changes"].iter().map(|k| (k.to_string(), Json::List(vec![])))).collect();
    let mut files: Vec<(PathBuf, Vec<u8>)> = vec![];
    let mut done: GridDone = vec![];
    let (mut skipped, mut tch, mut changes, mut n, mut moved) = (vec![], vec![], vec![], 0, 0);
    let dir = find(db)?.parent().map(Path::to_path_buf).unwrap_or_default();
    write(db, dry, "the grid fixes", &mut stats, |s, st, _| {
        let have: HashMap<String, rbl::Grid> = s.grids(false, norm).map_err(werr)?.into_iter().collect();
        for (p, pbpm, pgrid, pshift, _) in todo {
            let name = name_of(p);
            let Some(d) = have.get(p) else {
                skipped.push(format!("{name}: not in Rekordbox's collection with a beat grid"));
                continue;
            };
            let Some(gm) = d.grid_ms else { return bad_value() };
            if !((pbpm - d.bpm).abs() < 1e-3 && (pgrid - gm).abs() < 1e-3) {
                skipped.push(format!("{name}: beat grid changed since you approved; approve again"));
                continue;
            }
            let (got, length) = anlz_grid(s, &dir, &d.content_id)?;
            let Some((dat, beats)) = got else {
                skipped.push(format!("{name}: no Rekordbox analysis file to write the grid into"));
                continue;
            };
            if tempos(&beats) > 1 {
                tch.push(name.clone());
                skipped.push(format!("{name}: its Rekordbox grid has tempo changes; fix it in Rekordbox"));
                continue;
            }
            let shift = pround(*pshift)?;
            let bar = 4.0 * 60000.0 / d.bpm;
            let mut rows = cue_rows(s, &d.content_id)?;
            if rows.iter().any(|q| q.in_ms.is_some_and(|i| i + shift < 0)) {
                skipped.push(format!("{name}: a cue would move before the start"));
                continue;
            }
            let mut t0 = (pround(gm - d.shift_ms)? + shift) as f64;
            while t0 < 0.0 {
                t0 += bar;
            }
            let t0 = pround(t0)?;
            let beats = set_grid(&dat, t0 as f64 / 1000.0, d.bpm, length, &mut files)?;
            let new_grid = beats.iter().find(|e| e.0 == 1).map_or(t0, |e| e.2) as f64 + d.shift_ms;
            for q in rows.iter_mut() {
                let Some(i) = q.in_ms else { continue };
                q.in_ms = Some(i + shift);
                s.set_cue(&q.id, "InMsec", &Val::Int(i + shift)).map_err(werr)?;
                s.set_cue(&q.id, "CueMicrosec", &Val::Int((i + shift) * 1000)).map_err(werr)?;
                if let Some(o) = q.out_ms.filter(|o| *o > 0) {
                    s.set_cue(&q.id, "OutMsec", &Val::Int(o + shift)).map_err(werr)?;
                }
            }
            n += 1;
            moved += rows.len();
            match done.iter_mut().find(|x| x.0 == *p) {
                Some(x) => *x = (p.clone(), shift, d.bpm, new_grid),
                None => done.push((p.clone(), shift, d.bpm, new_grid)),
            }
            changes.push(format!("{name}: grid {}{:.1} ms{}", if shift >= 0 { "+" } else { "" }, shift as f64,
                                 if rows.is_empty() { String::new() } else { format!(", with {} cues/loops", rows.len()) }));
        }
        tk::put(st, "tracks", int(n));
        tk::put(st, "cues_moved", int(moved));
        tk::put(st, "skipped", strs(&skipped));
        tk::put(st, "tempo_changes", strs(&tch));
        tk::put(st, "changes", strs(&changes));
        Ok(!files.is_empty())
    })?;
    if !dry {
        save_anlz(&stats, &files)?;
    }
    Ok((stats, done))
}

/// rekordbox._smart_folder's want: each genre's (operator, value) conditions (genre_conditions).
fn genre_conditions(genre: &str, universe: &[String]) -> Vec<(i64, String)> {
    let mut out = vec![(OP_CONTAINS, genre.to_string())];
    let mut others: Vec<&String> = universe.iter().collect();
    others.sort_by_cached_key(|o| py_lower(o));
    let gl = py_lower(genre);
    for o in others {
        let ol = py_lower(o);
        if ol != gl && ol.contains(&gl) {
            out.push((OP_NOT_CONTAINS, o.clone()));
        }
    }
    out
}

/// SmartList.parse's conditions as (operator, ValueLeft), None where pyrekordbox raises.
fn smart_conditions(v: &Val) -> Option<Vec<(i64, String)>> {
    let src = match v {
        Val::Null => "",
        Val::Text(t) => t.as_str(),
        _ => return None,
    };
    let root = rw::parse_xml(src.as_bytes()).ok()?;
    let pint = |s: Option<&str>| s.and_then(library::py::int);
    pint(root.attr("Id"))?;
    pint(root.attr("LogicalOperator"))?;
    pint(root.attr("AutomaticUpdate"))?;
    let mut out = vec![];
    for c in root.children.iter().filter(|c| c.tag == "CONDITION") {
        for k in ["PropertyName", "ValueUnit", "ValueRight"] {
            c.attr(k)?;
        }
        let op = i64::try_from(pint(c.attr("Operator"))?).ok()?;
        out.push((op, c.attr("ValueLeft")?.to_string()));
    }
    Some(out)
}

/// A list in the genres folder that a write changes: (name, kind, "new" / "changed" / "removed"), as in list_changes.
type ListChange = (String, &'static str, &'static str);

/// rekordbox._smart_folder(master, genres): None when the folder is already so, else "replaced" / "added". `lists`: what
/// differs in it, for the preview.
fn smart_folder(s: &mut Session, genres: &[String], rules: &[String], lists: &mut Vec<ListChange>) -> Result<Option<&'static str>, Error> {
    let mut universe: Vec<String> = genres.iter().chain(rules.iter()).cloned().collect::<HashSet<_>>().into_iter().collect();
    universe.sort();
    let want: Vec<(String, Vec<(i64, String)>)> = genres.iter().map(|g| (g.clone(), genre_conditions(g, &universe))).collect();
    let old = root_folders(s, GENRE_FOLDER)?;
    let mut have: Vec<(String, &'static str, Option<Conds>)> = vec![];
    for p in s.playlists().map_err(werr)? {
        if !old.iter().any(|f| p.parent.as_deref() == Some(f.id.as_str())) {
            continue;
        }
        let v = smart_conditions(&p.smart);
        let n = pl_name(&p).unwrap_or("").to_string();
        match have.iter_mut().find(|h| h.0 == n) {
            Some(h) => h.2 = v,
            None => have.push((n, if p.attribute == SMART { "smartlist" } else { "playlist" }, v)),
        }
    }
    for (g, c) in &want {
        match have.iter().find(|h| h.0 == *g) {
            None => lists.push((g.clone(), "smartlist", "new")),
            Some(h) if h.2.as_ref() != Some(c) => lists.push((g.clone(), "smartlist", "changed")),
            _ => {}
        }
    }
    lists.extend(have.into_iter().filter(|h| !want.iter().any(|w| w.0 == h.0)).map(|(n, kind, _)| (n, kind, "removed")));
    if old.len() == 1 && lists.is_empty() {
        return Ok(None);
    }
    for p in &old {
        s.delete_playlist(&p.id).map_err(werr)?;
    }
    let folder = s.create_playlist(GENRE_FOLDER, None, None, FOLDER, None).map_err(werr)?;
    let mut order: Vec<&(String, Vec<(i64, String)>)> = want.iter().collect();
    order.sort_by_cached_key(|(g, _)| py_lower(g));
    for (g, conds) in order {
        let sm = rw::Smart {
            logical: SMART_ALL.into(), auto: "0".into(),
            conds: conds.iter().map(|(op, v)| ["genre".to_string(), op.to_string(), String::new(), v.clone(), String::new()]).collect(),
        };
        s.create_playlist(g, Some(&folder), None, SMART, Some(&sm)).map_err(werr)?;
    }
    Ok(Some(if old.is_empty() { "added" } else { "replaced" }))
}

/// library.sync on Rekordbox (rekordbox.sync(None, dry_run, update_genres, make_smartlists, colors, overwrite=False)) as
/// sync's genres step calls it: genres from the files' tags, predicted colours for tracks without one, smart playlists.
/// rekordbox.sync's options: what the `traktor` command passes (the sync's genres step takes the defaults).
pub(super) struct SyncOpts {
    pub update_genres: bool,
    pub make_smartlists: bool,
    pub colors: bool,
    pub overwrite: bool,
    pub min_conf: f64,
    /// genres_from_analysis: {path: genre} (hand genre, my_genre, else multi_genre)
    pub analysed: Option<HashMap<String, String>>,
}

fn genres_step(dry: bool) -> Result<Stats, Error> {
    sync_lib(dry, &SyncOpts { update_genres: true, make_smartlists: true, colors: true, overwrite: false, min_conf: 0.0, analysed: None })
}

/// rekordbox.sync(None, dry_run, ...): genres (the files' tags or the analysis), predicted colours for tracks without
/// one (or every track with overwrite), and a smart playlist per genre.
pub(super) fn sync_lib(dry: bool, o: &SyncOpts) -> Result<Stats, Error> {
    let mut con = db()?;
    let mut scanned = HashSet::new();
    for r in con.query("SELECT path FROM tracks", &[]).map_err(sql)? {
        let Value::Text(s) = &r[0] else { return bad_value() };
        scanned.insert(s.clone());
    }
    if scanned.is_empty() {
        return tk::exit("Nothing scanned yet. Run `dj-track-analyzer scan <music folder>` and `tag` first.");
    }
    let from_analysis = o.analysed.is_some();
    let predicted: HashMap<String, i64> = if o.colors { predicted_colours(&mut con, o.min_conf)?.into_iter().collect() } else { HashMap::new() };
    let (genre_held, colour_held) = (held_paths("genre")?, held_paths("colour")?);
    let rules: Vec<String> = dj_rules()?.into_iter().map(|r| r.name).collect();
    let no_genre = if from_analysis { "no_genre_from_analysis" } else { "no_genre_tag_in_file" };
    let mut keys = vec!["rekordbox_tracks", "matched_scanned_tracks"];
    if o.update_genres {
        keys.extend(["genres_updated", "already_up_to_date", no_genre]);
    }
    let mut stats: Stats = keys.iter().map(|k| (k.to_string(), Json::Int(0))).collect();
    if o.update_genres && from_analysis {
        stats.push(("genres_from".into(), Json::Str("the analysis (files' tags left as they are)".into())));
    }
    if o.colors {
        for k in ["colours_set", "colours_kept", "no_colour_prediction"] {
            keys.push(k);
            stats.push((k.into(), Json::Int(0)));
        }
    }
    let genre_of = |p: &str| -> Option<String> {
        match &o.analysed {
            Some(a) => a.get(p).cloned(),
            None => library::write::file_genre(p),
        }.filter(|g| !g.is_empty())
    };
    let mut examples: Vec<String> = vec![];
    let mut app_colors: Vec<(String, i64)> = vec![];
    let mut guessed: Vec<(String, i64)> = vec![];
    let put_d = |v: &mut Vec<(String, i64)>, p: &str, c: i64| match v.iter_mut().find(|x| x.0 == p) {
        Some(x) => x.1 = c,
        None => v.push((p.to_string(), c)),
    };
    write(None, dry, "the genres and colours", &mut stats, |s, st, _| {
        let mut made = HashMap::new();
        let rows = by_path(s)?;
        // rekordbox_tracks, matched, genres_updated, already_up_to_date, no genre, colours_set, colours_kept, no prediction
        let mut c = [rows.len(), 0, 0, 0, 0, 0, 0, 0];
        let (mut gh, mut ch) = (0usize, 0usize);
        let mut held_order: Vec<&str> = vec![];
        let mut seen: Vec<String> = vec![];
        let see = |seen: &mut Vec<String>, g: &str| {
            for x in g.split(';') {
                let x = library::py::strip(x);
                if !x.is_empty() && !seen.iter().any(|y| y == x) {
                    seen.push(x.to_string());
                }
            }
        };
        for (p, row) in &rows {
            if !scanned.contains(p) {
                continue;
            }
            c[1] += 1;
            let cur_g = row.genre.clone();
            if o.update_genres && genre_held.contains(p) {
                gh += 1;
                if !held_order.contains(&"genre_held") {
                    held_order.push("genre_held");
                }
                if let Some(g) = cur_g.as_deref().filter(|g| !g.is_empty()) {
                    see(&mut seen, g);
                }
            } else if o.update_genres {
                match genre_of(p) {
                    None => {
                        c[4] += 1;
                        if library::write::keeps_genre(from_analysis, p) {
                            see(&mut seen, cur_g.as_deref().unwrap_or(""));
                        }
                    }
                    Some(g) => {
                        see(&mut seen, &g);
                        if cur_g.as_deref() == Some(g.as_str()) {
                            c[3] += 1;
                        } else {
                            let id = genre_row(s, &g, &mut made)?;
                            s.set_genre(&row.id, Some(&id)).map_err(werr)?;
                            c[2] += 1;
                            if examples.len() < 15 {
                                examples.push(format!("{}: {} → {g}", name_of(p), cur_g.as_deref().filter(|g| !g.is_empty()).unwrap_or("(empty)")));
                            }
                        }
                    }
                }
            } else if o.make_smartlists {
                let g = if from_analysis || Path::new(p).exists() { genre_of(p) } else { None };
                if let Some(g) = g.or_else(|| cur_g.filter(|_| library::write::keeps_genre(from_analysis, p))) {
                    see(&mut seen, &g);
                }
            }
            if !o.colors {
                continue;
            }
            let cur = rb_to_our(color_of(&row.color)?);
            if let Some(k) = cur {
                put_d(&mut app_colors, p, k);
            }
            let want = predicted.get(p).copied();
            if colour_held.contains(p) {
                ch += 1;
                if !held_order.contains(&"colour_held") {
                    held_order.push("colour_held");
                }
            } else if let Some(w) = want {
                if cur.is_some() && !o.overwrite {
                    c[6] += 1; // your own colour always wins
                } else if cur != Some(w) {
                    s.set_content(&row.id, "ColorID", &Val::Text(OUR_TO_RB[w as usize - 1].to_string())).map_err(werr)?;
                    c[5] += 1;
                    put_d(&mut app_colors, p, w);
                    put_d(&mut guessed, p, w);
                    if examples.len() < 30 {
                        let was = cur.map_or("no colour", |k| COLOR_NAMES[k as usize - 1]);
                        examples.push(format!("{}: {was} → {}", name_of(p), COLOR_NAMES[w as usize - 1]));
                    }
                }
            } else {
                c[7] += cur.is_none() as usize;
            }
        }
        for (k, n) in ["rekordbox_tracks", "matched_scanned_tracks", "genres_updated", "already_up_to_date", no_genre,
                       "colours_set", "colours_kept", "no_colour_prediction"].iter().zip(c) {
            if keys.contains(k) {
                tk::put(st, k, int(n));
            }
        }
        // held counts were added when first met (a dict's get-or-0 + 1), in that order
        for k in held_order {
            tk::put(st, k, int(if k == "genre_held" { gh } else { ch }));
        }
        let mut how = None;
        if o.make_smartlists {
            let mut known: HashMap<String, String> = HashMap::new();
            for r in super::known_genres()? {
                known.entry(py_lower(&r)).or_insert(r);
            }
            let other = seen.iter().filter(|g| !known.contains_key(&py_lower(g))).count();
            let mut found: Vec<String> = seen.iter().filter_map(|g| known.get(&py_lower(g)).cloned()).collect::<HashSet<_>>().into_iter().collect();
            found.sort_by_cached_key(|g| py_lower(g));
            if other > 0 {
                tk::put(st, "genre_tags_without_smartlist", int(other));
            }
            tk::put(st, "smartlists", strs(&found));
            if !found.is_empty() {
                let mut lists = vec![];
                how = smart_folder(s, &found, &rules, &mut lists)?;
                tk::put(st, "smartlist_folder", Json::Str(format!("{GENRE_FOLDER} ({})", how.unwrap_or("already up to date"))));
                let gone: Vec<String> = lists.iter().filter(|l| l.2 == "removed").map(|l| l.0.clone()).collect();
                if !gone.is_empty() {
                    tk::put(st, "smartlists_removed", strs(&gone));
                }
                tk::put_changes(st, vec![], lists.iter().map(|(name, kind, what)| {
                    library::changes::list_row(&format!("{GENRE_FOLDER} / {name}"), kind, what)
                }).collect());
            } else {
                tk::put(st, "note", Json::Str("No genre tags found in the scanned files yet. Run `dj-track-analyzer tag` first.".into()));
            }
        }
        Ok(c[2] > 0 || c[5] > 0 || how.is_some())
    })?;
    stats.push(("examples".into(), strs(&examples)));
    if o.colors && !dry {
        for (p, c) in &app_colors {
            con.execute("UPDATE tracks SET traktor_color=? WHERE path=?",
                        &[Value::Text(COLOR_NAMES[*c as usize - 1].into()), Value::Text(p.clone())]).map_err(sql)?;
        }
        con.commit().map_err(sql)?;
    }
    if stats.iter().any(|(k, v)| k == "changed" && v.truthy()) && !dry && !guessed.is_empty() {
        let rows: Vec<(Value, Value)> = guessed.iter().map(|(p, c)| (Value::Text(p.clone()), Value::Int(*c))).collect();
        colledit::add_guesses(&mut con, &rows)?;
        con.commit().map_err(sql)?;
    }
    Ok(stats)
}

/// Path(p).as_posix(): on Windows str(Path(p)) with "\\" written "/" (Rekordbox's spelling, "C:/…").
fn as_posix(p: &str) -> String {
    if WIN {
        return library::pathpy::path_str(p, true).unwrap_or_else(|_| p.to_owned()).replace('\\', "/");
    }
    let lead = if p.starts_with("//") && !p.starts_with("///") { "//" } else if p.starts_with('/') { "/" } else { "" };
    let parts: Vec<&str> = p.split('/').filter(|x| !x.is_empty() && *x != ".").collect();
    let out = format!("{lead}{}", parts.join("/"));
    if out.is_empty() { ".".into() } else { out }
}

/// What rekordbox.read and _live give sync_tracks: (id, path as stored, size) per track, and the live paths.
struct Read {
    tracks: Vec<(String, Val, Val)>,
    live: Vec<(String, String)>,
}

fn read_tracks(db: Option<&str>) -> Result<Read, Error> {
    let path = find(db)?;
    let rows = rbl::load(&path).map_err(|e| Error::Py(format!("ValueError: Couldn't read Rekordbox's database: {e}")))?;
    let mut tracks = vec![];
    let mut live: Vec<(String, String)> = vec![];
    for t in &rows.tracks {
        let id = rb_text(rb_val(t, "id"))?;
        let raw = rb_val(t, "path").clone();
        let p = match &raw {
            Val::Text(s) => norm(s),
            _ => return bad_value(),
        };
        let ext = library::py::splitext_ext(&p).to_lowercase();
        if !p.is_empty() && Path::new(&p).is_file() && AUDIO_EXTS.contains(&ext.as_str()) {
            match live.iter_mut().find(|x| x.0 == id) {
                Some(x) => x.1 = p,
                None => live.push((id.clone(), p)),
            }
        }
        tracks.push((id, raw, rb_val(t, "size").clone()));
    }
    Ok(Read { tracks, live })
}

/// rekordbox.sync_tracks(None, dry_run, tracks, relink): moved files relinked, the tracks Rekordbox lacks added.
fn sync_tracks(dry: bool, tracks: &[Known], relink: bool) -> Result<Stats, Error> {
    let rd = read_tracks(None)?;
    let present: HashSet<String> = rd.live.iter().map(|(_, p)| library::text::nfc(p)).collect();
    let mut missing: Vec<(String, String, Option<i64>)> = vec![];
    for (id, raw, size) in &rd.tracks {
        if rd.live.iter().any(|x| x.0 == *id) || !raw.truthy() {
            continue;
        }
        let Val::Text(r) = raw else { return bad_value() };
        let size = match size { Val::Int(i) => Some(*i), Val::Null => None, _ => return bad_value() };
        missing.push((id.clone(), library::pathpy::basename(&norm(r), WIN).to_string(), size));
    }
    let miss_in: Vec<(String, Option<i64>)> = if relink { missing.iter().map(|(_, n, z)| (n.clone(), *z)).collect() } else { vec![] };
    let tr: Vec<(String, Option<i64>)> = tracks.iter().map(|t| (t.path.clone(), t.size)).collect();
    let p = library::plans::plan(&present, &miss_in, &tr);
    let mut moves: Vec<(String, String)> = vec![];
    for &(m, t) in &p.moves {
        let (k, v) = (missing[m].0.clone(), tracks[t].path.clone());
        match moves.iter_mut().find(|e| e.0 == k) {
            Some(e) => e.1 = v,
            None => moves.push((k, v)),
        }
    }
    let adds: Vec<&Known> = p.adds.iter().map(|&i| &tracks[i]).collect();
    if moves.is_empty() && adds.is_empty() {
        return tk::exit("every analysed track is in Rekordbox and no moved files were found");
    }
    let old = |k: &str| -> String {
        match rd.tracks.iter().rev().find(|t| t.0 == k).map(|t| &t.1) {
            Some(Val::Text(s)) => s.clone(),
            _ => k.to_string(),
        }
    };
    let ex_moves: Vec<(String, String)> = moves.iter().take(10).map(|(k, v)| (old(k), v.clone())).collect();
    let add_paths: Vec<String> = adds.iter().map(|t| t.path.clone()).collect();
    let mut stats: Stats = vec![
        ("relinked".into(), int(moves.len())), ("added".into(), int(adds.len())),
        ("examples".into(), strs(&library::plans::examples(&ex_moves, &add_paths[..add_paths.len().min(10)]))),
        ("add_paths".into(), strs(&add_paths)),
    ];
    if !p.ambiguous.is_empty() {
        stats.push(("moved_but_ambiguous".into(), strs(&p.ambiguous[..p.ambiguous.len().min(20)])));
    }
    write(None, dry, "adding and relinking tracks", &mut stats, |s, st, date| {
        for (cid, new) in &moves {
            let (fp, ofp) = s.content_paths(cid).map_err(werr)?;
            let new = as_posix(new);
            if ofp.truthy() && ofp == fp {
                s.set_content(cid, "OrgFolderPath", &Val::Text(new.clone())).map_err(werr)?;
            }
            s.set_content(cid, "FolderPath", &Val::Text(new.clone())).map_err(werr)?;
            s.set_content(cid, "FileNameL", &Val::Text(new.rsplit('/').next().unwrap_or("").to_string())).map_err(werr)?;
        }
        let mut not_added: Vec<String> = vec![];
        let mut added: Vec<String> = vec![];
        for t in &adds {
            let title = t.title.clone().filter(|x| !x.is_empty()).unwrap_or_else(|| path_stem(&t.path));
            match s.add_content(&t.path, &title, date) {
                Ok(_) => added.push(t.path.clone()),
                Err(e) => match value_error(&e) {
                    Some(m) => {
                        not_added.push(format!("{}: {m}", t.path));
                        tk::put(st, "not_added", strs(&not_added));
                    }
                    None => return Err(werr(e)),
                },
            }
        }
        // only what went in: "added" counted the refused ones, and a write that added nothing changed nothing
        tk::put(st, "added", int(added.len()));
        tk::put(st, "examples", strs(&library::plans::examples(&ex_moves, &added[..added.len().min(10)])));
        tk::put(st, "add_paths", strs(&added));
        Ok(!moves.is_empty() || !added.is_empty())
    })?;
    Ok(stats)
}

// ---- the sync's steps on Rekordbox ----------------------------------------------------------------------------

/// Whether a tempo view lets `undo` put this backup back (`undo_allowed`).
pub(super) fn offers_undo(backup: &Path) -> Result<bool, Error> {
    match undo_allowed(&find(None)?, Some(backup)) {
        Ok(()) => Ok(true),
        Err(e) if system_exit(&e).is_some() => Ok(false),
        Err(e) => Err(e),
    }
}

/// Whether a tempo view's load or switch back came after the write that made `backup` and master.db isn't as that
/// write left it any more: what the page's undo of a sync goes by.
pub(super) fn view_came_after(backup: &Path) -> Result<bool, Error> {
    let path = find(None)?;
    Ok(rw::view_since(&path, &host::home().join(BACKUPS), backup).map_err(werr)? && !rw::unchanged_since(&path, backup).map_err(werr)?)
}

/// The backup `undo` would put back now (its path as a write's `backup` gives it), None when there's none.
pub(super) fn next_undo() -> Result<Option<String>, Error> {
    Ok(to_undo()?.pop())
}

/// master.db's backups not put back yet, oldest first, as `next_undo` names them.
pub(super) fn to_undo() -> Result<Vec<String>, Error> {
    let path = find(None)?;
    Ok(rw::backups(&path, &host::home().join(BACKUPS)).map_err(werr)?.iter().map(|b| b.display().to_string()).collect())
}

/// Rekordbox's own folders (library::find::rekordbox_own_dirs: its recordings, sampler and demo tracks, from its
/// settings file and the defaults), which every list of either app's tracks leaves out as it does Traktor's
/// recordings, loops and own content (2026-12-21).
pub(super) fn own() -> Result<library::find::RbOwnDirs, Error> {
    Ok(library::find::rekordbox_own_dirs()?)
}

/// Rekordbox's sampler folder, where the sync copies samples to (its settings' SamplerSaveDirectory is a folder inside
/// it, Sampler/Capture, on a real Rekordbox 7: `own` has both).
pub(super) fn sampler() -> Result<String, Error> {
    // Path.home() / "Music" / "rekordbox" / "Sampler"
    Ok(library::pathpy::path_join(&library::pathpy::path_home(WIN)?, "Music/rekordbox/Sampler", WIN)?)
}

/// rekordbox.in_sampler(p): whether `p` is in the folder `sampler` (any folder: the scan's sampler ones too).
pub(super) fn in_sampler(p: &str, sampler: &str) -> bool {
    library::pathpy::is_relative_to(p, sampler, WIN)
}

/// web.sample_root() with Rekordbox chosen.
pub(super) fn sample_root() -> Result<PathBuf, Error> {
    Ok(PathBuf::from(sampler()?))
}

/// Where each sample's copy goes (one already in one of the sampler's folders, `smp`, stays where it is): its file name in `dest`, or
/// "name (2).ext", "name (3).ext"… when another sample of this run took that name or a different file has it already
/// (a copy with the same bytes, from an earlier run, is used again). One name for two samples left the second out:
/// it found the first one's copy, already in Rekordbox.
fn sample_copies(files: &[String], smp: &[String], dest: &str) -> Result<Vec<(String, String)>, Error> {
    let same_bytes = |a: &str, b: &Path| -> Result<bool, Error> {
        let (ma, mb) = (std::fs::metadata(a)?, std::fs::metadata(b)?);
        Ok(ma.len() == mb.len() && std::fs::read(a)? == std::fs::read(b)?)
    };
    let mut taken: HashSet<String> = HashSet::new();
    let mut out = vec![];
    for f in files {
        if smp.iter().any(|d| in_sampler(f, d)) {
            out.push((f.clone(), f.clone()));
            continue;
        }
        let name = library::write::path_name(f);
        let ext = library::py::splitext_ext(name);
        let stem = &name[..name.len() - ext.len()];
        let mut n = 1;
        let to = loop {
            let cand = crate::sub_path(dest, &if n == 1 { name.to_string() } else { format!("{stem} ({n}){ext}") });
            let key = library::text::nfc(&cand).to_lowercase(); // macOS and Windows: one file whatever the case
            let p = Path::new(&cand);
            if !taken.contains(&key) && (!p.exists() || same_bytes(f, p)?) {
                taken.insert(key);
                break cand;
            }
            n += 1;
        };
        out.push((f.clone(), to));
    }
    Ok(out)
}

/// sync._add_samples(files, None, dry_run, sub) on Rekordbox: copies in its sampler folder first, then added.
fn add_samples(files: &[String], dry: bool, sub: &str) -> Result<Stats, Error> {
    let smp = sampler()?;
    let dest = crate::sub_path(&smp, sub);
    let pairs = sample_copies(files, &own()?.samples, &dest)?;
    if !dry {
        std::fs::create_dir_all(&dest)?;
        for (a, b) in &pairs {
            if !Path::new(b).exists() {
                library::write::copy2(Path::new(a), Path::new(b))?;
            }
        }
    }
    let files: Vec<String> = pairs.into_iter().map(|(a, b)| if Path::new(&b).exists() { b } else { a }).collect();
    let tracks = stem_known(&files)?;
    let mut out: Stats = vec![("copied_to".into(), Json::Str(dest))];
    out.extend(sync_tracks(dry, &tracks, false)?);
    Ok(out)
}

/// sync._samples on Rekordbox.
fn samples_step(dry: bool) -> Result<Stats, Error> {
    let mut con = super::webread::saved_db()?; // web._saved_db(): new samples read by their comment
    let mut rows = vec![];
    for r in con.query("SELECT file, src_name FROM saved_sample", &[]).map_err(sql)? {
        let Value::Text(f) = &r[0] else { return bad_value() };
        rows.push(f.clone());
    }
    let gone: Vec<&String> = rows.iter().filter(|f| !Path::new(f.as_str()).is_file()).collect();
    if !gone.is_empty() && !dry {
        for f in &gone {
            exec(&mut con, "DELETE FROM saved_sample WHERE file=?", &[Value::Text((*f).clone())])?;
        }
        con.commit().map_err(sql)?;
    }
    let mut files: Vec<String> = rows.iter().filter(|f| Path::new(f.as_str()).is_file()).cloned().collect();
    library::collection::sort_paths(&mut files, WIN)?;
    let mut out: Stats = vec![
        ("forgotten".into(), int(gone.len())),
        ("forgotten_examples".into(), Json::List(gone.iter().take(10).map(|f| Json::Str(name_of(f))).collect())),
    ];
    if files.is_empty() {
        let why = if gone.is_empty() { String::new() } else { format!(" ({} saved earlier no longer exist on disk, so they're forgotten)", gone.len()) };
        return tk::exit(format!("no loops saved on the page to add{why}. Samples already in the other DJ app aren't copied by this step"));
    }
    match add_samples(&files, dry, RB_SAMPLES) {
        Ok(r) => {
            out.extend(r);
            Ok(out)
        }
        Err(e) if nothing_to_sync(&e) => tk::exit(format!("every saved sample is already in Rekordbox{}",
            if gone.is_empty() { String::new() } else { format!("; {} gone, forgotten", gone.len()) })),
        Err(e) => Err(e),
    }
}

/// The sync's Stems step on Rekordbox (2.1 stems, Phase 4): the files the DJ-tools export wrote that Rekordbox hasn't
/// got, added with their track's BPM and key (Rekordbox's own, copied from the track's row) and put in the root
/// playlist "Track Analyzer stems". Rekordbox makes their beat grids when it analyses them.
fn stems_step(dry: bool) -> Result<Stats, Error> {
    let files = super::dj_tools();
    if files.is_empty() {
        return tk::exit(super::NO_STEMS);
    }
    let rd = read_tracks(None)?;
    let present: HashSet<String> = rd.live.iter().map(|(_, p)| library::text::nfc(p)).collect();
    let todo: Vec<&super::DjTool> = files.iter().filter(|f| !present.contains(&library::text::nfc(&f.path))).collect();
    // stems Rekordbox has analysed since they went in, whose grid isn't their track's (as Traktor's are, locked)
    let path = find(None)?;
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let have: HashMap<String, rbl::Grid> = rbl::grids(&path, false, norm)
        .map_err(|e| Error::Py(format!("ValueError: Couldn't read Rekordbox's grids: {e}")))?.into_iter().collect();
    let regrid: Vec<&super::DjTool> = files.iter()
        .filter(|f| present.contains(&library::text::nfc(&f.path)) && stem_grid(&have, f).is_some()).collect();
    if todo.is_empty() && regrid.is_empty() {
        return tk::exit(format!("every DJ-tools stem is in Rekordbox already ({}), with its track's beat grid where Rekordbox has \
            analysed it", files.len()));
    }
    let mut stats: Stats = vec![("added".into(), int(0)), ("gridded".into(), int(0))];
    let mut anlz: Vec<(PathBuf, Vec<u8>)> = vec![];
    write(None, dry, "adding stems", &mut stats, |s, st, date| {
        let gridded = stem_grids(s, &dir, &regrid, &mut anlz, st)?;
        if todo.is_empty() {
            return Ok(gridded > 0);
        }
        let rows: HashMap<String, String> = by_path(s)?.into_iter().map(|(p, c)| (p, c.id)).collect();
        let (mut added, mut not_added, mut bare): (Vec<String>, Vec<String>, Vec<String>) = (vec![], vec![], vec![]);
        let mut ids = vec![];
        for f in &todo {
            let tag = tags::TagFile::open(Path::new(&f.path), true).ok().flatten();
            let title = tag.as_ref().and_then(|t| t.get("title")).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
                .unwrap_or_else(|| path_stem(&f.path));
            let id = match s.add_content(&f.path, &title, date) {
                Ok(id) => id,
                Err(e) => match value_error(&e) {
                    Some(m) => {
                        not_added.push(format!("{}: {m}", f.path));
                        continue;
                    }
                    None => return Err(werr(e)),
                },
            };
            let (bpm, key) = match rows.get(&norm(&f.source)) {
                Some(src) => s.content_bpm_key(src).map_err(werr)?,
                None => (Val::Null, Val::Null),
            };
            if bpm.truthy() {
                s.set_content(&id, "BPM", &bpm).map_err(werr)?;
            }
            if key.truthy() {
                s.set_content(&id, "KeyID", &key).map_err(werr)?;
            }
            if !bpm.truthy() {
                bare.push(name_of(&f.path));
            }
            added.push(f.path.clone());
            ids.push(id);
        }
        if !not_added.is_empty() {
            tk::put(st, "not_added", strs(&not_added));
        }
        tk::put(st, "added", int(added.len()));
        if ids.is_empty() {
            return Ok(gridded > 0);
        }
        let (pl, made) = match s.playlists().map_err(werr)?.into_iter()
            .find(|p| pl_name(p) == Some(super::STEMS_LIST) && p.attribute == PLAYLIST && p.parent.as_deref() == Some("root")) {
            Some(p) => (p.id, false),
            None => (s.create_playlist(super::STEMS_LIST, None, None, PLAYLIST, None).map_err(werr)?, true),
        };
        let had = s.playlist_tracks(&pl).map_err(werr)?;
        let mut n = had.len() as i64;
        for id in &ids {
            n += 1;
            s.add_to_playlist(&pl, id, Some(n)).map_err(werr)?;
        }
        let was = (!made).then_some(had.len());
        tk::put_changes(st, vec![], vec![library::changes::list(super::STEMS_LIST, "playlist", was, Some(n as usize))]);
        let mut note = format!("Each stem gets its track's BPM and key from Rekordbox and goes in the playlist \"{}\". Rekordbox \
            makes no beat grid until it analyses them: once it has, the next sync gives each one its track's grid, as Traktor's \
            are locked to it.", super::STEMS_LIST);
        if !bare.is_empty() {
            note += &format!(" {} without a BPM to copy (the track isn't in Rekordbox, or not analysed there): {}.", bare.len(),
                             bare.iter().take(5).cloned().collect::<Vec<_>>().join(", "));
        }
        tk::put(st, "note", Json::Str(note));
        Ok(true)
    })?;
    if !dry {
        save_anlz(&stats, &anlz)?;
    }
    Ok(stats)
}

/// Where a DJ-tools stem's beat 1 goes (ms, our time) and its BPM: its track's Rekordbox grid moved by the stem's
/// `shift_ms` (`library::tracks::copied`, which gives Traktor's stems theirs), a whole bar on when that's before the
/// start. None: the stem or its track has no grid in Rekordbox yet, or the stem's is the track's already.
fn stem_grid(have: &HashMap<String, rbl::Grid>, f: &super::DjTool) -> Option<(f64, f64)> {
    let src = have.get(&norm(&f.source)).filter(|g| g.bpm > 0.0)?;
    let stem = have.get(&norm(&f.path))?;
    let (gm, at) = (src.grid_ms?, stem.grid_ms?);
    let bar = 4.0 * 60000.0 / src.bpm;
    let mut want = gm + f.shift_ms;
    if want < 0.0 {
        want += (-want / bar).ceil() * bar;
    }
    let dd = (at - want).rem_euclid(bar);
    ((stem.bpm - src.bpm).abs() > 0.005 || dd.min(bar - dd) >= 1.0).then_some((want, src.bpm))
}

/// The Stems step's grid pass in a write session: each stem in `regrid` gets its track's steady grid (its ANLZ files
/// queued in `files`) and BPM. A track whose Rekordbox grid has tempo changes is skipped, named in `stems_skipped`.
fn stem_grids(s: &mut Session, dir: &Path, regrid: &[&super::DjTool], files: &mut Vec<(PathBuf, Vec<u8>)>, st: &mut Stats) -> Result<usize, Error> {
    if regrid.is_empty() {
        return Ok(0);
    }
    let have: HashMap<String, rbl::Grid> = s.grids(false, norm).map_err(werr)?.into_iter().collect();
    let (mut changes, mut skipped) = (vec![], vec![]);
    for f in regrid {
        let Some((want, bpm)) = stem_grid(&have, f) else { continue };
        let (src, stem) = (&have[&norm(&f.source)], &have[&norm(&f.path)]);
        if anlz_grid(s, dir, &src.content_id)?.0.is_some_and(|g| tempos(&g.1) > 1) {
            skipped.push(format!("{}: its track's Rekordbox grid has tempo changes; set the stem's grid by hand", name_of(&f.path)));
            continue;
        }
        let (got, length) = anlz_grid(s, dir, &stem.content_id)?;
        let Some((dat, _)) = got else { continue };
        set_grid(&dat, (want - stem.shift_ms) / 1000.0, bpm, length, files)?;
        s.set_content(&stem.content_id, "BPM", &Val::Int(pround(bpm * 100.0)?)).map_err(werr)?;
        changes.push(format!("{}: its track's beat grid", name_of(&f.path)));
    }
    tk::put(st, "gridded", int(changes.len()));
    if !skipped.is_empty() {
        tk::put(st, "stems_skipped", strs(&skipped));
    }
    if !changes.is_empty() {
        tk::put(st, "changes", strs(&changes));
    }
    Ok(changes.len())
}

/// cues._apply_rekordbox(db, dry_run, restore, other) with its todo made (todo_plans): plan_for, the preview's
/// pending tracks, write_cues, the approvals marked written.
pub(super) fn cues_step(rdb: Option<&str>, dry: bool, todo: Vec<(String, library::cues::Todo)>, pending: &[String], restore: bool) -> Result<Stats, Error> {
    if restore {
        let mut con = db()?;
        cue_tables(&mut con)?;
        con.commit().map_err(sql)?;
    }
    if todo.is_empty() {
        return tk::exit("Nothing to write: every approved cue is in place.");
    }
    let gpath = find(rdb)?;
    let g = rbl::grids(&gpath, false, norm).map_err(|e| Error::Py(format!("ValueError: Couldn't read Rekordbox's grids: {e}")))?;
    let n_new = todo.iter().filter(|(_, t)| !t.restore).count() as i64;
    let unticked = if dry {
        vec![]
    } else {
        let keys: HashSet<&str> = g.iter().map(|(p, _)| p.as_str()).collect();
        let want: Vec<(String, String, Vec<f64>)> = todo.iter().filter(|(p, t)| keys.contains(p.as_str()) && !t.restore)
            .map(|(p, t)| (p.clone(), t.grid.clone(), t.plan.add.iter().map(|a| a.ms).collect())).collect();
        super::cues::unticked(&want, &super::cues::rb_tracks(rdb)?)?
    };
    let map: HashMap<String, library::cues::Todo> = todo.into_iter().collect();
    let mut stats: Stats = ["tracks", "cues_added", "cues_moved", "cues_renumbered", "cues_deleted"].iter()
        .map(|k| (k.to_string(), Json::Int(0))).collect();
    stats.push(("skipped".into(), Json::List(vec![])));
    let mut c = [0i64; 5];
    let mut examples: Vec<String> = vec![];
    let mut skipped: Vec<String> = vec![];
    let mut done: HashSet<String> = HashSet::new();
    let clock = |s: f64| library::cues::clock(s);
    let mut later = vec![];
    if dry {
        for p in pending {
            let Some(t) = map.get(p) else { continue };
            let r = library::cues::resolve(&[], &t.plan, t.bpm.unwrap_or(120.0))?;
            later.extend(super::cues_later(p, &t.plan, &r.adds));
            for &(i, sl) in &r.adds {
                let a = &t.plan.add[i];
                examples.push(format!("{}: + {} at {} in slot {}{} (track added by this sync)", name_of(p), a.name, clock(a.ms / 1000.0)?,
                                      sl + 1, a.source.as_ref().map(|s| format!(" (from {s})")).unwrap_or_default()));
            }
            c[1] += r.adds.len() as i64;
            c[0] += !r.adds.is_empty() as i64;
        }
    }
    let want: HashSet<String> = map.keys().cloned().collect();
    {
        let (c, examples, skipped, done) = (&mut c, &mut examples, &mut skipped, &mut done);
        let plan_for = |p: &str, d: &rbl::Grid| -> Result<Option<CuePlan>, Error> {
            let t = &map[p];
            let name = name_of(p);
            let quiet = t.restore;
            if t.grid != NOGRID && (d.grid_ms.is_none() || !same_grid(&t.grid, d.bpm, d.grid_ms.unwrap_or(0.0))) {
                if !quiet {
                    skipped.push(format!("{name}: beat grid changed since you approved; approve again"));
                }
                return Ok(None);
            }
            if !quiet {
                done.insert(p.to_string());
            }
            let bpm = if d.bpm != 0.0 { d.bpm } else { t.bpm.unwrap_or(120.0) };
            let r = library::cues::resolve(&all_cues(d), &t.plan, bpm)?;
            if !quiet {
                skipped.extend(r.skipped.iter().map(|w| format!("{name}: {w}")));
            }
            let mut out = CuePlan { moves: vec![], adds: vec![], renum: vec![], removes: vec![] };
            for &i in &r.removes {
                let rm = &t.plan.remove[i];
                let what = if rm.hotcue >= 0 { format!("cue {}", rm.hotcue + 1) } else { rm.kind.clone() };
                let nm = rm.name.as_deref().filter(|n| !n.is_empty()).map(|n| format!(" {n}")).unwrap_or_default();
                examples.push(format!("{name}: − {what}{nm} at {} deleted", clock(rm.ms / 1000.0)?));
                out.removes.push((rm.hotcue, rm.ms, rm.kind.clone()));
            }
            // Rekordbox's time for an MP3 starts one frame (about 26 ms) later than ours: a cue placed before that
            // would get a negative time there, so it's left out (as the grid fix leaves out a cue it would move there)
            let early = |ms: f64| -> Result<bool, Error> { Ok(pround(ms - d.shift_ms)? < 0) };
            for &i in &r.moves {
                let m = &t.plan.moves[i];
                if early(m.to_ms)? {
                    skipped.push(format!("{name}: cue {} would move before the start in Rekordbox ({}); not moved", m.hotcue + 1,
                                         clock(m.to_ms / 1000.0)?));
                    continue;
                }
                examples.push(format!("{name}: cue {} {} → {}", m.hotcue + 1, clock(m.from_ms / 1000.0)?, clock(m.to_ms / 1000.0)?));
                out.moves.push((m.hotcue, m.from_ms, m.to_ms));
            }
            for &(h, ms, to) in &r.renum {
                examples.push(format!("{name}: cue {} → slot {}", h + 1, to + 1));
                out.renum.push((h, ms, to));
            }
            for &(i, sl) in &r.adds {
                let a = &t.plan.add[i];
                if early(a.ms)? {
                    skipped.push(format!("{name}: {} at {} would be before the start in Rekordbox; not added", a.name,
                                         clock(a.ms / 1000.0)?));
                    continue;
                }
                let tail = match &a.source {
                    Some(s) => format!(" (from {s})"),
                    None if quiet => " (restored)".into(),
                    None => String::new(),
                };
                examples.push(format!("{name}: + {} at {} in slot {}{tail}", a.name, clock(a.ms / 1000.0)?, sl + 1));
                out.adds.push((a.clone(), sl));
            }
            c[4] += out.removes.len() as i64;
            c[2] += out.moves.len() as i64;
            c[3] += out.renum.len() as i64;
            c[1] += out.adds.len() as i64;
            c[0] += !(out.removes.is_empty() && out.moves.is_empty() && out.renum.is_empty() && out.adds.is_empty()) as i64;
            Ok(Some(out))
        };
        write_cues(&want, rdb, dry, &mut stats, plan_for)?;
        tk::put_changes(&mut stats, later, vec![]);
    }
    for (k, v) in ["tracks", "cues_added", "cues_moved", "cues_renumbered", "cues_deleted"].iter().zip(c) {
        tk::put(&mut stats, k, Json::Int(v));
    }
    tk::put(&mut stats, "skipped", strs(&skipped));
    let changed = stats.iter().any(|(k, v)| k == "changed" && v.truthy()) || c[1] > 0;
    tk::put(&mut stats, "changed", Json::Bool(changed));
    let regridded = skipped.iter().filter(|s| s.contains("beat grid changed")).count() as i64;
    stats.push(("not_in_collection".into(), Json::Int(n_new - done.len() as i64 - regridded)));
    stats.push(("changes".into(), strs(&examples)));
    if !dry && changed {
        let mut con = db()?;
        let mut done: Vec<String> = done.into_iter().collect();
        done.sort();
        super::cues_after_write(&mut con, &done, stats.iter().find(|(k, _)| k == "backup").map(|(_, v)| v))?;
        colledit::log_feedback(&mut con, "cue_unticked", &unticked)?;
        con.commit().map_err(sql)?;
        stats.push(("undo".into(), Json::Str("Undo on the Setup tab (restores master.db from its backup)".into())));
    }
    Ok(stats)
}

/// cues.other_app_plans(db) with Rekordbox chosen: Traktor's hot cues into the slots still free in Rekordbox.
fn other_plans(db: Option<&str>, src: &Result<Vec<(String, Rc<TkTrack>)>, String>, pending: &[String]) -> Result<Vec<(String, library::cues::Todo)>, Error> {
    use library::cues::{Add, Plan, Todo};
    let src = match src {
        Ok(s) => s,
        Err(m) => return tk::exit(format!("Couldn't read the other app's cues: {m}")),
    };
    let path = match find(db) {
        Ok(p) => p,
        Err(e) => return match system_exit(&e) { Some(m) => tk::exit(format!("Couldn't read the other app's cues: {m}")), None => Err(e) },
    };
    let mut dst: Vec<(String, Option<rbl::Grid>)> = rbl::grids(&path, true, norm)
        .map_err(|e| Error::Py(format!("ValueError: Couldn't read Rekordbox's grids: {e}")))?.into_iter().map(|(p, g)| (p, Some(g))).collect();
    for p in pending {
        if !dst.iter().any(|x| x.0 == *p) {
            dst.push((p.clone(), None));
        }
    }
    let by: HashMap<&str, &Rc<TkTrack>> = src.iter().map(|(p, t)| (p.as_str(), t)).collect();
    let mut out = vec![];
    for (p, d) in &dst {
        let Some(s) = by.get(p.as_str()) else { continue };
        let held: Vec<i64> = d.as_ref().map(|g| g.cues.iter().map(|c| c.hotcue).filter(|h| *h >= 0).collect()).unwrap_or_default();
        let mut add = vec![];
        for (ms, lp, hot, name, bars) in &s.cues {
            if !(0..=7).contains(hot) || held.contains(hot) {
                continue;
            }
            let name = match name.as_deref() {
                Some(n) if library::py::strip(n).to_lowercase() == "n.n." => String::new(),
                Some(n) => n.to_string(),
                None => String::new(),
            };
            add.push(Add { name, kind: if *lp { "loop" } else { "cue" }.into(), ms: *ms, len_ms: bars.unwrap_or(0.0) * 4.0 * 60000.0 / s.bpm,
                           slot: Some(*hot), hand: true, source: Some("Traktor".into()) });
        }
        if !add.is_empty() {
            let grid = match d.as_ref().and_then(|g| g.grid_ms.map(|gm| (g.bpm, gm))) {
                Some((b, gm)) => grid_key(b, gm),
                None => NOGRID.to_string(),
            };
            out.push((p.clone(), Todo { grid, plan: Plan { add, ..Plan::default() }, bpm: (s.bpm != 0.0).then_some(s.bpm), restore: true }));
        }
    }
    Ok(out)
}

/// gridfix._apply_rekordbox(dry_run, db): the approved grid fixes, then _after_write.
pub(super) fn grids_step(rdb: Option<&str>, dry: bool, todo: &[GridRow]) -> Result<Stats, Error> {
    let mut con = db()?;
    grid_tables(&mut con)?;
    con.commit().map_err(sql)?;
    if todo.is_empty() {
        return tk::exit("Nothing approved yet: approve grid fixes in the web page (dj-track-analyzer web).");
    }
    let (mut out, done) = shift_grids(todo, rdb, dry)?;
    if !dry && out.iter().any(|(k, v)| k == "changed" && v.truthy()) {
        let backup = out.iter().find(|(k, _)| k == "backup").map(|(_, v)| v.clone()).unwrap_or(Json::Null);
        let d: Vec<(String, Json, f64, f64)> = done.into_iter().map(|(p, s, b, g)| (p, Json::Int(s), b, g)).collect();
        grids_after_write(&mut con, todo, &d, backup)?;
        out.push(("undo".into(), Json::Str("dj-track-analyzer sync --undo".into())));
    }
    Ok(out)
}

/// setplan.crates_to_traktor on Rekordbox.
fn crates_step(cs: &[Crate], dry: bool) -> Result<Stats, Error> {
    let lists: Vec<(String, Option<Vec<String>>)> = cs.iter().map(|c| (c.name.clone(), Some(c.tracks.iter().map(|t| t.path.clone()).collect()))).collect();
    let mut out = write_playlists(&dedup(lists), CRATE_FOLDER, None, dry, false, "the crate playlists", Prune::ViewCrates)?;
    let n = out.iter().find(|(k, _)| k == "not_in_rekordbox").map(|(_, v)| v.clone()).unwrap_or(Json::Int(0));
    out.push(("not_in_traktor".into(), n));
    out.push(("undo".into(), Json::Str("dj-track-analyzer crates --remove".into())));
    Ok(out)
}

/// A dict made from (key, value) pairs: a later pair takes an earlier one's place.
pub(super) fn dedup<V>(v: Vec<(String, V)>) -> Vec<(String, V)> {
    let mut out: Vec<(String, V)> = vec![];
    for (k, x) in v {
        match out.iter_mut().find(|e| e.0 == k) {
            Some(e) => e.1 = x,
            None => out.push((k, x)),
        }
    }
    out
}

/// A copy, or a sync without the crates, refuses up front while a tempo view is loaded in the Setup tab's master.db (each write would
/// too, step by step; the colours read into the analyzer after a write would take the view's).
fn view_lock() -> Result<(), Error> {
    match find(None) {
        Ok(p) => refuse_if_tempo_view(&p),
        Err(_) => Ok(()), // each step says it isn't found
    }
}

/// sync.run's loop over the steps, shared by the sync and the copy: each step's report, what it wrote for the undo.
fn run_steps(steps: &[String], dry: bool, mut step: impl FnMut(&str, &[String]) -> Result<Stats, Error>)
             -> Ran {
    let mut out_steps: Stats = vec![];
    let mut changed = false;
    let mut written: Vec<(String, String)> = vec![];
    let mut pending: Vec<String> = vec![];
    let res = (|| -> Result<(), Error> {
        for s in steps {
            host::log(&format!("Sync: {s}{}", if dry { " (preview)" } else { "" }));
            let mut r = match step(s, &pending) {
                Ok(r) => r,
                Err(e) => match system_exit(&e) {
                    Some(m) => {
                        tk::put(&mut out_steps, s, Json::Object(vec![("skipped".into(), Json::Str(m))]));
                        continue;
                    }
                    None => return Err(e),
                },
            };
            r.retain(|(k, _)| k != "undo");
            if let Some((_, Json::List(a))) = r.iter().find(|(k, _)| k == "add_paths")
                && dry
                && !a.is_empty()
            {
                pending = a.iter().filter_map(|x| match x { Json::Str(s) => Some(s.clone()), _ => None }).collect();
            }
            r.retain(|(k, _)| k != "add_paths");
            changed |= r.iter().any(|(k, v)| k == "changed" && v.truthy());
            if let Some((_, b)) = r.iter().find(|(k, _)| k == "backup")
                && b.truthy()
            {
                let Json::Str(b) = b else { return bad_value() };
                written.push((s.clone(), b.clone()));
            }
            tk::put(&mut out_steps, s, Json::Object(r));
        }
        Ok(())
    })();
    (res, out_steps, changed, written)
}

/// sync.run(nml, dry_run, steps) with Rekordbox chosen.
/// `nml` is Traktor's collection (the colours step reads Traktor's marks there), never master.db: Rekordbox's is the
/// Setup tab's.
pub(super) fn sync(ns: &Namespace, nml: Option<&str>, dry: bool, steps: &[String]) -> R {
    // with a tempo view loaded only the crates go in, the view's own
    let view = match find(None) { Ok(p) => tempo_view_in(&p)?, Err(_) => None };
    if !steps.iter().any(|s| s == "crates") {
        view_lock()?;
    }
    check_closed(dry, "the sync")?;
    let has = |s: &str| (view.is_none() || s == "crates") && steps.iter().any(|x| x == s);
    let mut con = db()?;
    let known = if has("tracks") { known_tracks(&mut con)? } else { vec![] };
    let (mut cue_plans, pending_plans) = if has("cues") || has("grids") { cue_todo(&mut con)? } else { (vec![], false) };
    if has("cues") && !dry && pending_plans {
        super::cues::models_ready()?; // new approvals: _unticked asks the cue model what was left unticked
    }
    let grids = if has("grids") { grid_todo(&mut con)? } else { vec![] };
    drop(con);
    probe(None)?;
    let (res, out_steps, changed, written) = run_steps(steps, dry, |s, pending| match s {
        _ if !has(s) => view_lock().map(|_| vec![]),
        "tracks" => sync_tracks(dry, &known, true),
        "colours" => super::colors::sync_marked(nml, dry),
        "genres" => genres_step(dry),
        "genre_picks" => super::genre_picks_step(dry, |a| sync_lib(dry, &SyncOpts { update_genres: true, make_smartlists: true, colors: false,
                                                                               overwrite: false, min_conf: 0.0, analysed: Some(a) })),
        "keys" => super::keypicks::step(None, dry),
        "hype" => {
            let h: HashMap<String, i64> = db().and_then(|mut c| hype_compute(&mut c))?.into_iter().collect();
            write_hype(&h, dry, false, false)
        }
        "cues" => cues_step(None, dry, std::mem::take(&mut cue_plans), pending, true),
        "grids" => grids_step(None, dry, &grids),
        "crates" => {
            let ns2: Namespace = vec![("warmup_max_hype".into(), Json::Int(5)), ("peak_min_hype".into(), Json::Int(8)),
                                      ("closing_min_hype".into(), Json::Int(6))];
            let tempo = super::view_tempo(view.as_ref());
            crates_build(&ns2, tempo, nml).and_then(|(_, _, cs)| crates_step(&cs, dry))
        }
        "samples" => samples_step(dry),
        _ => stems_step(dry),
    });
    sync_finish(ns, dry, false, res, out_steps, changed, &written, "rekordbox")
}

// ---- the copy: Traktor's library into Rekordbox -----------------------------------------------------------------

/// sync._values("rekordbox", db): Rekordbox's values, its errors raised as they are.
fn rb_values_at(db: Option<&str>) -> Result<Values, Error> {
    match rb_source(db)? {
        Ok(src) => rb_values(&Ok(src)),
        Err(m) => tk::exit(m),
    }
}

/// sync._source with Rekordbox chosen: Traktor's own collection's values.
fn source(src: &Result<Values, String>) -> Result<&Values, Error> {
    match src {
        Ok(v) => Ok(v),
        Err(m) => tk::exit(format!("Couldn't read Traktor: {m}")),
    }
}

/// sync._diff(nml, field): {raw path: (Rekordbox's value, Traktor's)} where Traktor has another one.
fn diff(src: &Values, tgt: &Values, genres: bool) -> Diffs {
    let by: HashMap<&str, usize> = src.iter().enumerate().map(|(i, v)| (v.0.as_str(), i)).collect();
    let (mut g, mut c) = (vec![], vec![]);
    for (k, raw, cg, cc) in tgt {
        let Some(&i) = by.get(k.as_str()) else { continue };
        let s = &src[i];
        if genres {
            if let Some(sg) = s.2.as_ref().filter(|x| !x.is_empty())
                && Some(sg) != cg.as_ref()
            {
                g.push((raw.clone(), (cg.clone(), sg.clone())));
            }
        } else if let Some(sc) = s.3
            && Some(sc) != *cc
        {
            c.push((raw.clone(), (*cc, sc)));
        }
    }
    (dedup(g), dedup(c))
}

fn copy_field(dry: bool, src: &Result<Values, String>, genres: bool) -> Result<Stats, Error> {
    let s = source(src)?;
    let t = rb_values_at(None)?;
    let (g, c) = diff(s, &t, genres);
    if genres {
        if g.is_empty() {
            return tk::exit("every track has Traktor's genre already (or Traktor has none)");
        }
        set_genres(&g, dry)
    } else {
        if c.is_empty() {
            return tk::exit("every track has Traktor's colour already (or Traktor has none)");
        }
        set_colors(&c, dry)
    }
}

fn copy_tracks(nml: Option<&str>, dry: bool, src: &Result<Values, String>) -> Result<Stats, Error> {
    let (files, _, n_rec) = rb_sorted_out(source(src)?, nml)?;
    let tracks = stem_known(&files)?;
    match sync_tracks(dry, &tracks, false) {
        Ok(mut r) => {
            if n_rec > 0 {
                r.push(("recordings_left_out".into(), int(n_rec)));
            }
            Ok(r)
        }
        Err(e) if nothing_to_sync(&e) => tk::exit(format!("every track in Traktor is already in Rekordbox{}",
            if n_rec > 0 { format!(" ({n_rec} recordings left out)") } else { String::new() })),
        Err(e) => Err(e),
    }
}

fn copy_samples(nml: Option<&str>, dry: bool, src: &Result<Values, String>) -> Result<Stats, Error> {
    let (_, samples, _) = rb_sorted_out(source(src)?, nml)?;
    if samples.is_empty() {
        return tk::exit("Traktor has no samples in its collection");
    }
    match add_samples(&samples, dry, "From Traktor") {
        Err(e) if nothing_to_sync(&e) => tk::exit("every sample in Traktor is already in Rekordbox"),
        r => r,
    }
}

fn copy_grids(dry: bool, tkg: &Result<Vec<(String, Rc<TkTrack>)>, String>) -> Result<Stats, Error> {
    let tkg = match tkg {
        Ok(g) => g,
        Err(m) => return tk::exit(format!("Couldn't read Traktor's grids: {m}")),
    };
    let out = write_grids(tkg, None, dry)?;
    if !out.iter().any(|(k, v)| k == "changed" && v.truthy()) {
        let n = match out.iter().find(|(k, _)| k == "not_analysed") { Some((_, Json::List(l))) => l.len(), _ => 0 };
        let skipped: Vec<String> = match out.iter().find(|(k, _)| k == "skipped") {
            Some((_, Json::List(l))) => l.iter().filter_map(|x| if let Json::Str(s) = x { Some(s.clone()) } else { None }).collect(),
            _ => vec![],
        };
        return tk::exit(format!("every analysed track already has Traktor's grid{}{}",
                                if n > 0 { format!("; {n} not analysed in Rekordbox yet") } else { String::new() },
                                super::left_alone(&skipped)));
    }
    Ok(out)
}

fn copy_playlists(dry: bool, lists: &Result<Vec<library::traktor::Playlist>, String>, pending: &[String]) -> Result<Stats, Error> {
    let lists = match lists {
        Ok(l) => l,
        Err(m) => return tk::exit(format!("Couldn't read Traktor's playlists: {m}")),
    };
    let lists: Vec<&library::traktor::Playlist> = lists.iter().filter(|p| !super::copied_from_the_other(&p.path)).collect();
    if lists.is_empty() {
        return tk::exit("Traktor has no playlists with tracks on disk");
    }
    let folder = super::COPY_FOLDERS[0];
    let pend: HashSet<String> = pending.iter().map(|p| library::text::nfc(p)).collect();
    let mut out = write_playlists(&dedup(lists.iter().map(|p| (p.path.clone(), Some(p.files.clone()))).collect()), folder, None, dry,
                                  false, "the playlists", Prune::All)?;
    let missing = match out.iter().find(|(k, _)| k == "missing") { Some((_, Json::List(l))) => l.clone(), _ => vec![] };
    out.retain(|(k, _)| k != "missing");
    let gone: HashSet<String> = missing.iter().filter_map(|m| match m { Json::Str(s) => Some(library::text::nfc(s)), _ => None }).collect();
    let soon = |files: &[String]| files.iter().filter(|f| { let n = library::text::nfc(f); pend.contains(&n) && gone.contains(&n) }).count() as i64;
    let mut later_all = 0;
    if let Some((_, Json::Object(pl))) = out.iter_mut().find(|(k, _)| k == "playlists") {
        for p in &lists {
            let k = soon(&p.files);
            later_all += k;
            if let Some((_, Json::Int(n))) = pl.iter_mut().find(|(n, _)| *n == p.path) {
                *n += k;
            }
        }
    }
    let nir = match out.iter().find(|(k, _)| k == "not_in_rekordbox") { Some((_, Json::Int(n))) => *n, _ => 0 };
    out.retain(|(k, _)| k != "not_in_rekordbox");
    out.push(("not_in_this_app".into(), Json::Int(nir - later_all)));
    let items: Vec<(String, i64)> = match out.iter().find(|(k, _)| k == "playlists") {
        Some((_, Json::Object(pl))) => pl.iter().map(|(n, v)| (n.clone(), match v { Json::Int(i) => *i, _ => 0 })).collect(),
        _ => vec![],
    };
    out.push(("playlists_copied".into(), int(items.len())));
    out.push(("changes".into(), strs(&library::plans::listed(folder, &items))));
    Ok(out)
}

/// sync.run(nml, dry_run, steps, copy=True) with Rekordbox chosen: Traktor's library (its collection, `nml` or the
/// Setup tab's, read once: the copy doesn't change it) into Rekordbox (the Setup tab's master.db).
pub(super) fn copy(ns: &Namespace, nml: Option<&str>, dry: bool, steps: &[String]) -> R {
    view_lock()?;
    check_closed(dry, "the copy")?;
    let has = |s: &str| steps.iter().any(|x| x == s);
    let as_msg = |e: Error| -> Result<String, Error> { match system_exit(&e) { Some(m) => Ok(m), None => Err(e) } };
    let src: Result<Values, String> = if has("tracks") || has("genres") || has("colours") || has("samples") {
        match tk_values(nml) { Ok(v) => Ok(v), Err(e) => Err(as_msg(e)?) }
    } else {
        Err(String::new())
    };
    let tkg: Result<Vec<(String, Rc<TkTrack>)>, String> = if has("cues") || has("grids") {
        match tk::find_collection(nml).and_then(|p| tk_grids(&p)) { Ok(g) => Ok(g), Err(e) => Err(as_msg(e)?) }
    } else {
        Ok(vec![])
    };
    let lists: Result<Vec<library::traktor::Playlist>, String> = if has("playlists") {
        let exts: Vec<String> = AUDIO_EXTS.iter().map(|s| s.to_string()).collect();
        let mut exts = exts;
        exts.sort();
        match tk::find_collection(nml).and_then(|p| library::traktor::playlists(&p, &exts)) { Ok(l) => Ok(l), Err(e) => Err(as_msg(e)?) }
    } else {
        Ok(vec![])
    };
    probe(None)?;
    let (res, out_steps, changed, written) = run_steps(steps, dry, |s, pending| match s {
        "tracks" => copy_tracks(nml, dry, &src),
        "genres" => copy_field(dry, &src, true),
        "colours" => copy_field(dry, &src, false),
        "cues" => {
            let todo = other_plans(None, &tkg, pending)?;
            cues_step(None, dry, todo, pending, false)
        }
        "grids" => copy_grids(dry, &tkg),
        "playlists" => copy_playlists(dry, &lists, pending),
        _ => copy_samples(nml, dry, &src),
    });
    sync_finish(ns, dry, true, res, out_steps, changed, &written, "rekordbox")
}

/// hype._traktor_info with Rekordbox chosen: {path: stars, plays, colour} from master.db (none where it isn't found).
pub(super) fn info() -> Result<HashMap<String, TkInfo>, Error> {
    let mut out = HashMap::new();
    let path = match find(None) {
        Ok(p) => p,
        Err(e) if system_exit(&e).is_some() => return Ok(out),
        Err(Error::Io(_)) => return Ok(out),
        Err(e) => return Err(e),
    };
    let rows = rbl::load(&path).map_err(|e| Error::Py(format!("ValueError: Couldn't read Rekordbox's database: {e}")))?;
    let mut cols: HashMap<String, i64> = HashMap::new();
    for t in &rows.tracks {
        let Val::Int(c) = rb_val(t, "color") else { return bad_value() };
        let p = rb_val(t, "path");
        if let Some(c) = rb_to_our(*c)
            && p.truthy()
        {
            cols.insert(norm(&rb_text(p)?), c);
        }
    }
    for t in &rows.tracks {
        let p = rb_val(t, "path");
        if !p.truthy() {
            continue;
        }
        let p = norm(&rb_text(p)?);
        let stars = match rb_val(t, "rating") {
            Val::Null => None,
            Val::Int(r) => (1..=5).contains(r).then_some(*r),
            _ => return bad_value(),
        };
        let plays = match rb_val(t, "plays") { Val::Int(n) => *n, _ => return bad_value() };
        let colour = cols.get(&p).map(|c| COLOR_NAMES[*c as usize - 1].to_string());
        out.insert(p, TkInfo { stars, plays, colour });
    }
    Ok(out)
}

#[cfg(test)]
mod colour_tests {
    use super::*;

    #[test]
    fn colour_mapping() {
        // our 1-7 as Rekordbox's djmdColor IDs: Red, Orange, Yellow, Green, Blue, Purple, Pink (pyrekordbox's names)
        assert_eq!(OUR_TO_RB, [2, 3, 4, 5, 7, 8, 1]);
        assert_eq!(rb_to_our(6), Some(5)); // Aqua reads as Blue; never written
        assert!(!OUR_TO_RB.contains(&6));
        assert!((1..=7).all(|i| rb_to_our(OUR_TO_RB[i - 1]) == Some(i as i64)));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_drive_letter_before_a_non_ascii_character_doesnt_panic() {
        // "C:" and then a 2-byte character: byte 3 isn't a char boundary (sliced, it panicked on Windows)
        assert_eq!(super::norm("C:é/x"), "C:é/x");
        assert_eq!(super::norm("C:"), "C:");
        let want = if cfg!(windows) { "C:\\Music\\a.mp3" } else { "C:/Music/a.mp3" };
        assert_eq!(super::norm("C:/Music/a.mp3"), want);
    }
}
