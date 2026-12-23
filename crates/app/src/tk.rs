//! traktor.py's and library.py's glue the native commands share (docs/RUST.md stage 14-2): the DJ app, finding the
//! collection, the Traktor-running check, the tempo-view refusal and `_save` with its log lines. Every case it doesn't
//! cover (an unclear running state with nobody's answer) hands off to Python,
//! which asks or checks; callers do these steps before writing anything.

use crate::host;
use library::traktor::{self as tr, Error};
use std::path::{Path, PathBuf};
use store::pyjson::Json;

pub type Result<T> = std::result::Result<T, Error>;

pub const BACKUP_PREFIX: &str = "collection.nml.before-track-analyzer-";
pub const TEMPO_STATE: &str = "tempo-loaded.json";
const CLOSED_ENV: &str = "TRACK_ANALYZER_TRAKTOR_CLOSED";

pub fn exit<T>(m: impl std::fmt::Display) -> Result<T> {
    Err(Error::Py(format!("SystemExit: {m}")))
}

/// A stored value of another type or shape: its ValueError, worded by `why`.
fn bad_value<T>(why: &str) -> Result<T> {
    Err(Error::Unsupported(why.into()))
}


pub fn settings() -> PathBuf {
    host::home().join("settings.json")
}

/// library.app().
pub fn app() -> Result<String> {
    library::find::app(&settings())
}


/// traktor.find_collection(nml).
pub fn find_collection(nml: Option<&str>) -> Result<PathBuf> {
    library::find::find_collection(&settings(), nml).map(PathBuf::from)
}

/// The files Traktor lists as its own mix and loop recordings (`_RECORDINGS`, `_LOOPS`), wherever they were saved: the
/// scan and the counts leave them out with the Recordings and samples folders. None when there's no Traktor
/// collection or it can't be read (the scan says so itself when it reads the collection).
pub fn recording_files(nml: Option<&str>) -> Vec<String> {
    own_files(nml, &tr::TRAKTOR_LISTS)
}

/// `recording_files` of these lists only (the copy between the apps: `_RECORDINGS` left out, `_LOOPS` samples).
pub fn own_files(nml: Option<&str>, lists: &[&str]) -> Vec<String> {
    let exts: Vec<String> = crate::media::AUDIO_EXTS.iter().map(|s| s.to_string()).collect();
    let Ok(c) = find_collection(nml) else { return vec![] };
    tr::own_list_files_of(&c, &exts, lists).unwrap_or_default().iter()
        .filter_map(|f| library::pathpy::path_str(f, library::pathpy::WIN).ok()).collect()
}

/// Both apps' own files and folders, for a list of either app's tracks: Traktor's Recordings and Loops folders and the
/// files in its `_RECORDINGS`/`_LOOPS` lists, Rekordbox's recordings, sampler and demo tracks folders
/// (library::find::rekordbox_own_dirs). Each one a folder or a file, for `collection::under`.
pub fn left_out(nml: Option<&str>) -> Result<Vec<String>> {
    let mut skip = library::find::recording_dirs(&settings(), nml, &["Browser.Dir.Recordings".into(), "Browser.Dir.Loops".into()])?;
    skip.extend(recording_files(nml));
    skip.extend(library::find::rekordbox_own_dirs()?.all());
    Ok(skip)
}

/// traktor.running_state(): Some(true/false), or None where this process can't tell.
pub fn running_state() -> Option<bool> {
    if std::env::var("TRACK_ANALYZER_CONTAINER").as_deref() == Ok("1") {
        return None;
    }
    if cfg!(windows) {
        let (code, text) = library::write::tasklist()?;
        return library::write::running_from(true, code, &text);
    }
    let out = std::process::Command::new("pgrep").args(["-i", "-x", "traktor.*"]).output().ok()?;
    library::write::running_from(false, out.status.code().unwrap_or(-1) as i64, &String::from_utf8_lossy(&out.stdout))
}

/// traktor.check_closed(dry_run, what). Where the state is unclear and nobody said Traktor is closed: asks in a
/// terminal, else ConfirmClosed.
pub fn check_closed(dry_run: bool, what: &str) -> Result<()> {
    check_closed_with(dry_run, what, running_state)
}

/// check_closed with the running check given (`running_state` in the binary).
pub fn check_closed_with(dry_run: bool, what: &str, state: impl FnOnce() -> Option<bool>) -> Result<()> {
    if dry_run {
        return Ok(());
    }
    match state() {
        Some(true) => exit(format!("Traktor is running. Quit Traktor first: it rewrites collection.nml when it closes \
            and would undo {what}.")),
        Some(false) => Ok(()),
        None if closed_confirmed() => Ok(()),
        None => confirm_closed("Traktor", true),
    }
}

thread_local! {
    /// traktor._page_closed: the web page's answer to "Is Traktor closed?" while this thread handles its request.
    static PAGE_CLOSED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// traktor.page_answer(closed): f with the page's answer set for this thread.
pub fn page_answer<T>(closed: bool, f: impl FnOnce() -> T) -> T {
    let was = PAGE_CLOSED.with(|c| c.replace(Some(closed)));
    let out = f();
    PAGE_CLOSED.with(|c| c.set(was));
    out
}

/// check_closed's `os.environ[CLOSED_ENV] = "1"` after a yes in the terminal (once per run). A flag rather than the
/// environment: set_var isn't safe while other threads may read it, and no child of the binary asks again.
static ANSWERED_CLOSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// traktor.closed_confirmed()
pub fn closed_confirmed() -> bool {
    std::env::var(CLOSED_ENV).as_deref() == Ok("1") || ANSWERED_CLOSED.load(std::sync::atomic::Ordering::Relaxed)
        || PAGE_CLOSED.with(|c| c.get()) == Some(true)
}

/// The prefix web.rs's failed() reads ConfirmClosed by: "ConfirmClosed: {why}\u{1}{message}".
pub const CONFIRM: &str = "ConfirmClosed: ";

/// Where nobody said `app` is closed and it can't be seen: traktor.ConfirmClosed (the page asks and sends the
/// request again; the CLI prints its message and exits 1). `ask` (Traktor's check_closed): first, outside a page
/// request with a terminal on stdin, ask there; a yes holds for the rest of the run.
pub fn confirm_closed(app: &str, ask: bool) -> Result<()> {
    use std::io::{BufRead, IsTerminal, Write};
    let container = std::env::var("TRACK_ANALYZER_CONTAINER").as_deref() == Ok("1");
    let why = if container {
        format!("This runs in a container, which can't see whether {app} is open.")
    } else {
        format!("Couldn't check whether {app} is open ({} failed).", if cfg!(windows) { "tasklist" } else { "pgrep" })
    };
    if ask && PAGE_CLOSED.with(|c| c.get()).is_none() && std::io::stdin().is_terminal() {
        let mut err = std::io::stderr();
        let _ = write!(err, "{why} Is {app} closed? [y/N] ");
        let _ = err.flush();
        let mut line = vec![];
        let _ = std::io::stdin().lock().read_until(b'\n', &mut line);
        if said_yes(&line) {
            ANSWERED_CLOSED.store(true, std::sync::atomic::Ordering::Relaxed);
            return Ok(());
        }
    }
    let where_ = if container { "a terminal (docker compose run)" } else { "a terminal" };
    Err(Error::Py(format!("{CONFIRM}{why}\u{1}{why} Quit {app}, then answer y when asked in {where_}, or set {CLOSED_ENV}=1.")))
}

/// check_closed's `sys.stdin.readline().strip().lower() in ("y", "yes")`; end of input is "". An answer that isn't
/// UTF-8 is a no (Python raised UnicodeDecodeError: docs/notes/bugs.md).
fn said_yes(line: &[u8]) -> bool {
    std::str::from_utf8(line).is_ok_and(|l| matches!(library::py::lower(library::py::strip(l)).as_str(), "y" | "yes"))
}

/// `f"{x:g}"` for the numbers a tempo state holds (whole, or with few digits).
pub fn g(v: &Json) -> Result<String> {
    match v {
        Json::Int(i) => Ok(i.to_string()),
        Json::Float(f) if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 => Ok(format!("{}", *f as i64)),
        Json::Float(f) if f.is_finite() && f.abs() >= 1e-4 && f.abs() < 1e6 => {
            // %g: 6 significant digits, trailing zeros dropped
            let digits = 6 - 1 - f.abs().log10().floor() as i32;
            let s = format!("{:.*}", digits.max(0) as usize, f);
            Ok(if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s })
        }
        _ => bad_value("a tempo state's bpm that isn't a plain number"),
    }
}

fn field<'a>(v: &'a Json, k: &str) -> Option<&'a Json> {
    match v {
        Json::Object(o) => o.iter().find(|(n, _)| n == k).map(|(_, v)| v),
        _ => None,
    }
}

/// The tempo state file, None when there is none.
pub fn tempo_state() -> Result<Option<Json>> {
    let p = host::home().join(TEMPO_STATE);
    if !p.exists() {
        return Ok(None);
    }
    let t = std::fs::read_to_string(&p)?;
    crate::fail::loads(&t).map(Some)
}

/// tempo.folder_name(bpm), from the state's bpm.
pub fn view_folder(st: &Json) -> Result<String> {
    Ok(format!("Genres @{} (Track Analyzer)", g(field(st, "bpm").unwrap_or(&Json::Null))?))
}

/// traktor.tempo_view_in(path): the loaded view's record if the view is in this collection: the one it was loaded
/// into, or, when that file is gone (the collection was moved or copied elsewhere), a collection holding the view's
/// folder.
pub fn tempo_view_in(path: &Path) -> Result<Option<Json>> {
    let Some(st) = tempo_state()? else { return Ok(None) };
    if !matches!(st, Json::Object(_)) {
        return bad_value("a tempo state that isn't an object");
    }
    match field(&st, "app") {
        None => {}
        Some(Json::Str(a)) if a == "traktor" => {}
        Some(_) => return Ok(None), // st.get("app", "traktor") != "traktor", whatever it holds
    }
    let coll = match field(&st, "collection") {
        Some(Json::Str(c)) if !c.is_empty() => c.clone(),
        Some(v) if !v.truthy() => return Ok(None),
        None => return Ok(None),
        Some(_) => return bad_value("a tempo state's collection that isn't text"),
    };
    if path.to_str() == Some(coll.as_str()) {
        return Ok(Some(st));
    }
    // The same file by another spelling (a relative path, "..", a symlink)
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(path), std::fs::canonicalize(&coll))
        && a == b
    {
        return Ok(Some(st));
    }
    if library::pathpy::exists(&coll)? {
        return Ok(None);
    }
    // moved: is the view's folder in this one? (read_text(errors="replace"); an OSError is "no")
    let needle = format!("NAME=\"{}\"", tr::esc(&view_folder(&st)?));
    Ok(match std::fs::read(path) {
        Ok(b) if String::from_utf8_lossy(&b).contains(&needle) => Some(st),
        _ => None,
    })
}

/// traktor.refuse_if_tempo_view(path).
pub fn refuse_if_tempo_view(path: &Path) -> Result<()> {
    let Some(st) = tempo_view_in(path)? else { return Ok(()) };
    let bpm = g(field(&st, "bpm").unwrap_or(&Json::Null))?;
    exit(format!("The {bpm} BPM view is loaded in this Traktor collection. Switch back first (Switch Traktor back to \
        normal on the page, or: dj-track-analyzer tempo native)"))
}

/// A backup that a record names, as it is next to the collection in use. Traktor makes a new folder when it updates
/// and copies the old one's files into it, the analyzer's backups and their `.written-sha1` marks too, so a record
/// written before the update names the old folder's copy while an undo works with the new folder's
/// (docs/notes/bugs.md). The one of that name beside `collection`, still there or put back (".restored"), is the
/// record's backup here; anything else stays as recorded.
pub(crate) fn backup_here(recorded: &str, collection: &Path) -> String {
    let r = Path::new(recorded);
    let (Some(dir), Some(name), Some(coll)) = (collection.parent(), r.file_name(), collection.file_name()) else { return recorded.into() };
    let its_backup = name.to_string_lossy().strip_prefix(&*coll.to_string_lossy()).is_some_and(|rest| rest.starts_with('.'));
    if !its_backup || r.parent() == Some(dir) {
        return recorded.into();
    }
    let here = dir.join(name);
    let mut put_back = here.clone().into_os_string();
    put_back.push(".restored");
    if here.exists() || Path::new(&put_back).exists() { here.display().to_string() } else { recorded.into() }
}

/// Whether a record's backup is this one: the same path, or the file of that name in another folder ([`backup_here`]:
/// Traktor's folder, copied by an update). A backup's name has its second and count in it, so two writes don't share one.
pub(crate) fn same_backup(recorded: &str, backup: &str) -> bool {
    recorded == backup || Path::new(recorded).file_name().is_some_and(|n| Some(n) == Path::new(backup).file_name())
}

/// traktor.untested_note(path).
pub fn untested_note(path: &Path) -> Option<String> {
    let v = tr::collection_version(path);
    match v.untested {
        Some("format") => {
            // Older or newer by the number (Traktor 3 wrote 19); a version that isn't a number, or none found, said so
            let what = match v.format.as_deref() {
                None => "this collection's file format (its NML version) couldn't be read, so it may not be one the \
                         analyzer has been tested with (20)".to_string(),
                Some(f) => {
                    let side = match f.trim().parse::<i64>() {
                        Ok(n) if n < 20 => "older than the one",
                        Ok(_) => "newer than the one",
                        Err(_) => "not the one",
                    };
                    format!("this collection's file format (NML version {f}) is {side} the analyzer has been tested with (20)")
                }
            };
            Some(format!("Note: {what}. Check the changes in Traktor; the backup and undo work as always."))
        }
        Some("newer") => Some(format!("Note: Traktor {} isn't verified with the analyzer yet (tested up to {}). Its \
            collection format is the same, so it should work; if anything looks wrong, undo and report it.",
            v.traktor.as_deref().unwrap_or("None"), tr::TESTED_TRAKTOR.map(|x| x.to_string()).join("."))),
        _ => None,
    }
}

/// `d[k] = v` on a JSON object kept in insertion order.
pub fn put(o: &mut Vec<(String, Json)>, k: &str, v: Json) {
    match o.iter_mut().find(|(n, _)| n == k) {
        Some(e) => e.1 = v,
        None => o.push((k.into(), v)),
    }
}

/// What a write changes, for the page's preview (library::changes), after what's there already.
pub fn put_changes(stats: &mut Vec<(String, Json)>, tracks: Vec<Json>, lists: Vec<Json>) {
    for (k, new) in [("track_changes", tracks), ("list_changes", lists)] {
        if new.is_empty() {
            continue;
        }
        match stats.iter_mut().find(|(x, _)| x == k) {
            Some((_, Json::List(l))) => l.extend(new),
            _ => put(stats, k, Json::List(new)),
        }
    }
}

/// traktor._save: note, XML check, backup and write (or only the report, for a dry run).
pub fn save(path: &Path, text: &str, new_text: &str, stats: &mut Vec<(String, Json)>, dry_run: bool, prefix: &str) -> Result<()> {
    put(stats, "dry_run", Json::Bool(dry_run));
    if let Some(n) = untested_note(path) {
        put(stats, "untested", Json::Str(n.clone()));
        host::log(&n);
    }
    if new_text == text {
        put(stats, "changed", Json::Bool(false));
        return Ok(());
    }
    match library::write::check_xml(new_text) {
        Ok(()) => {}
        Err(Error::Xml(m)) => return exit(format!("Aborted, the edited collection would not be valid XML ({m}). Nothing was changed.")),
        Err(e) => return Err(e),
    }
    put(stats, "changed", Json::Bool(true));
    let (tracks, lists) = library::changes::collection(text, new_text);
    put_changes(stats, tracks, lists);
    if dry_run {
        return Ok(());
    }
    let backup = library::write::save(path, new_text, prefix)?;
    put(stats, "backup", Json::Str(backup.display().to_string()));
    host::log(&format!("Updated {}\nBackup: {}", path.display(), backup.display()));
    crate::native::tidy::after_write(path);
    Ok(())
}

/// What tells a file's versions apart: its size and modified time, and on Unix its inode and change time too, so a
/// rewrite in place and a new file renamed over it (`library::write::save`) both count as a change.
type Stamp = (u64, Option<std::time::SystemTime>, u64, i64, i64);

fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    #[cfg(unix)]
    let (ino, ct, ctn) = {
        use std::os::unix::fs::MetadataExt;
        (m.ino(), m.ctime(), m.ctime_nsec())
    };
    #[cfg(not(unix))]
    let (ino, ct, ctn) = (0, 0, 0);
    Some((m.len(), m.modified().ok(), ino, ct, ctn))
}

/// One answer per reader (`what`): the file it read, that file's stamp before the read, and the answer.
type Memo = Vec<(&'static str, PathBuf, Stamp, Box<dyn std::any::Any + Send>)>;
static MEMO: std::sync::Mutex<Memo> = std::sync::Mutex::new(Vec::new());

/// `read()`'s answer for the file at `path`, kept in memory while the file stays the same (its stamp). The web page's
/// Tracks list reads the DJ app's collection for names, beat grids and colours on every request, and parsing a
/// 5,000-track collection.nml costs about 40 ms each time (docs/UX.md, 17-3). The stamp is taken before the read, so
/// a file changed during it is read again next time; errors aren't kept; each reader keeps one file's answer.
pub fn memo<T: Clone + Send + 'static>(what: &'static str, path: &Path, read: impl FnOnce() -> Result<T>) -> Result<T> {
    let Some(st) = stamp(path) else { return read() };
    if let Ok(m) = MEMO.lock() {
        if let Some(v) = m.iter().find(|x| x.0 == what && x.1 == path && x.2 == st).and_then(|x| x.3.downcast_ref::<T>()) {
            return Ok(v.clone());
        }
    }
    let v = read()?;
    if let Ok(mut m) = MEMO.lock() {
        m.retain(|x| x.0 != what);
        m.push((what, path.to_path_buf(), st, Box::new(v.clone())));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    /// memo() keeps an answer while the file is the same, and reads again after a rewrite in place (same size), a
    /// new file renamed over it, or for another file; an error isn't kept.
    #[test]
    fn memo_reads_again_when_the_file_changes() {
        use std::cell::Cell;
        let d = std::env::temp_dir().join(format!("memo-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.nml"), d.join("b.nml"));
        std::fs::write(&a, "one").unwrap();
        std::fs::write(&b, "two").unwrap();
        let reads = Cell::new(0);
        // the file system's clock ticks every 16 ms on Windows: two writes in one tick get the same modified time
        let tick = || std::thread::sleep(std::time::Duration::from_millis(50));
        let get = |p: &std::path::Path| super::memo("test", p, || { reads.set(reads.get() + 1); Ok(std::fs::read_to_string(p).unwrap()) }).unwrap();
        assert_eq!((get(&a), get(&a), reads.get()), ("one".into(), "one".into(), 1));
        tick();
        std::fs::write(&a, "ONE").unwrap(); // same size, rewritten in place
        assert_eq!((get(&a), reads.get()), ("ONE".into(), 2));
        tick();
        std::fs::write(d.join("new"), "uno").unwrap();
        std::fs::rename(d.join("new"), &a).unwrap(); // renamed over it, as library::write::save does
        assert_eq!((get(&a), reads.get()), ("uno".into(), 3));
        assert_eq!((get(&b), get(&a), reads.get()), ("two".into(), "uno".into(), 5)); // one file kept per reader
        assert_eq!((get(&a), reads.get()), ("uno".into(), 5)); // unchanged: kept
        std::fs::write(&a, "eins").unwrap();
        let failed: super::Result<String> = super::memo("test", &a, || super::exit("no"));
        assert!(failed.is_err());
        assert_eq!((get(&a), reads.get()), ("eins".into(), 6));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// check_closed's answer as Python reads it (str.strip / str.lower: Unicode spaces, "YES"), and an answer that
    /// isn't UTF-8 a no where Python raised UnicodeDecodeError (docs/notes/bugs.md)
    #[test]
    fn closed_answer_like_python() {
        for (a, yes) in [(&b"y\n"[..], true), (b"  YES \r\n", true), ("\u{3000}Yes\u{85}".as_bytes(), true), (b"", false),
                         (b"n\n", false), (b"ye\n", false), (b"y es\n", false), (b"yes\xff\n", false), (b"\xffy\n", false)] {
            assert_eq!(super::said_yes(a), yes, "{a:?}");
        }
    }

    use store::pyjson::Json;

    #[test]
    fn g_formats_as_python() {
        for (v, s) in [(Json::Int(145), "145"), (Json::Float(145.0), "145"), (Json::Float(126.5), "126.5"),
                       (Json::Float(126.71), "126.71"), (Json::Float(0.125), "0.125")] {
            assert_eq!(super::g(&v).unwrap(), s);
        }
    }

    /// A record's backup is the one of its name next to the collection in use, once Traktor copied its folder; other
    /// files, another collection's backups and ones that didn't come along stay as recorded.
    #[test]
    fn a_recorded_backup_follows_traktors_new_folder() {
        let root = std::env::temp_dir().join(format!("backup-here-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (old, new) = (root.join("Traktor 4.5.0"), root.join("Traktor 4.6.0"));
        for d in [&old, &new] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("collection.nml"), "x").unwrap();
        }
        let (coll, text) = (new.join("collection.nml"), |p: std::path::PathBuf| p.display().to_string());
        let rec = |name: &str| text(old.join(name));
        let here = |name: &str| super::backup_here(&rec(name), &coll);
        let name = format!("{}20261220-231440", super::BACKUP_PREFIX);
        assert_eq!(here(&name), rec(&name)); // not copied: as recorded
        std::fs::write(new.join(&name), "x").unwrap();
        assert_eq!(here(&name), text(new.join(&name))); // copied by the update
        assert_eq!(super::backup_here(&text(new.join(&name)), &coll), text(new.join(&name))); // already this folder's
        std::fs::rename(new.join(&name), new.join(format!("{name}.restored"))).unwrap();
        assert_eq!(here(&name), text(new.join(&name))); // put back here: still this folder's
        std::fs::write(new.join("other.nml.before-x"), "x").unwrap();
        assert_eq!(here("other.nml.before-x"), rec("other.nml.before-x")); // not this collection's backup
        assert_eq!(super::backup_here(&text(root.join("rekordbox-backups").join("20261220-231440")), &coll),
                   text(root.join("rekordbox-backups").join("20261220-231440")));
        assert!(super::same_backup(&rec(&name), &text(new.join(&name))) && super::same_backup(&rec(&name), &rec(&name)));
        assert!(!super::same_backup(&rec(&name), &text(new.join(format!("{name}-2"))))); // the same second's next write
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// test_collection_choice.py's untested_traktor_versions_are_flagged: a newer Traktor folder is "newer" (should
    /// work), a newer NML format is "format", and a write's preview says so too.
    #[test]
    fn untested_traktor_versions_are_flagged() {
        let root = std::env::temp_dir().join(format!("untested-{}", std::process::id()));
        let nml = r#"<?xml version="1.0" encoding="UTF-8" standalone="no" ?><NML VERSION="20"><COLLECTION ENTRIES="0"></COLLECTION></NML>"#;
        let at = |sub: &str, version: &str, text: &str| {
            let d = root.join(sub).join("Native Instruments").join(format!("Traktor {version}"));
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("collection.nml"), text).unwrap();
            d.join("collection.nml")
        };
        let tested = library::traktor::TESTED_TRAKTOR.map(|x| x.to_string()).join(".");
        assert_eq!(library::traktor::collection_version(&at("a", &tested, nml)).untested, None);
        assert_eq!(library::traktor::collection_version(&at("b", "4.4.2", nml)).untested, None);
        let newer = at("c", "9.0.0", nml);
        assert_eq!(library::traktor::collection_version(&newer).untested, Some("newer"));
        assert!(super::untested_note(&newer).unwrap().contains("should work"));
        let fmt = at("d", &tested, &nml.replace("VERSION=\"20\"", "VERSION=\"99\""));
        assert_eq!(library::traktor::collection_version(&fmt).untested, Some("format"));
        let mut stats = vec![];
        super::save(&fmt, nml, &format!("{nml}\n"), &mut stats, true, "collection_").unwrap();
        let Some((_, Json::Str(note))) = stats.iter().find(|x| x.0 == "untested") else { panic!("{stats:?}") };
        assert!(note.contains("NML version 99"), "{note}");
        std::fs::remove_dir_all(&root).unwrap();
    }

}

#[cfg(test)]
mod tests_closed {
    //! tests/test_paths.py's cant_tell_means_ask_not_write and running_refuses_even_when_told_closed
    //! (docs/RUST-tests.md, 15-7e2): the running check given, as Python's monkeypatched running_state.
    use super::*;

    fn said(r: Result<()>) -> String {
        match r {
            Err(Error::Py(m)) => m,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn cant_tell_means_ask_not_write() {
        use std::io::IsTerminal;
        if std::env::var(CLOSED_ENV).is_err() && !std::io::stdin().is_terminal() {
            assert!(said(check_closed_with(false, "x", || None)).starts_with(CONFIRM));
        }
        page_answer(true, || check_closed_with(false, "x", || None)).unwrap(); // the page's "yes, it's closed"
        check_closed_with(true, "x", || None).unwrap();
    }

    #[test]
    fn running_refuses_even_when_told_closed() {
        let m = said(page_answer(true, || check_closed_with(false, "x", || Some(true))));
        assert!(m.starts_with("SystemExit: Traktor is running"), "{m}");
    }
}
