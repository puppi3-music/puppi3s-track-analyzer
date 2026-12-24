//! One look at many files, shared by everything one answer of the page asks about them.
//!
//! The Setup checks ask "is this track's file there, and how big and old is it" in several steps (the collection's
//! tracks, those changed since their scan, the cue count, the beat grids). On a local disk each question costs
//! microseconds. On a network share it costs a round trip: 13 ms each on a 7,179-track collection (a report,
//! 2026-12-23), so four questions per track, one after another, took six minutes when the share answered well and hours
//! when it didn't. `look` asks once per file, many at a time, and the steps read its answers.
//!
//! The answers belong to the thread and to the `Look` that made them: they go when it's dropped, and a write, a scan or
//! a job never sees them. The web server keeps a slow disk's answers between looks (`keep_slow`): each tab asks about
//! every track, so on a share each switch of tabs waited for thousands of round trips again.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs::Metadata;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Most of a share's time per question is waiting, so far more questions than cores are out at once.
const AT_ONCE: usize = 32;

thread_local! {
    static SEEN: RefCell<Option<HashMap<String, Option<Metadata>>>> = const { RefCell::new(None) };
}

/// What `look` found, for this thread, until it's dropped.
pub struct Look {
    /// How many files were asked about, how long the whole look took, and the slowest single file.
    pub files: usize,
    pub took: Duration,
    pub slowest: (Duration, String),
}

impl Drop for Look {
    fn drop(&mut self) {
        SEEN.with(|s| *s.borrow_mut() = None);
    }
}

/// Looks at these files. Each group is one track's possible paths, asked in order until one is a file, as the steps
/// do; the rest of the group stays unasked (`metadata` asks then, if a step wants it).
pub fn look(groups: &[Vec<String>]) -> Look {
    look_telling(groups, &mut |_| {})
}

/// `look`, a job's: counted (`counter`), as every one of its long loops.
pub fn look_counted(groups: &[Vec<String>], what: &str) -> Look {
    let mut c = crate::counter::Counter::new(groups.len(), what);
    look_telling(groups, &mut |n| c.at(n))
}

/// `look`, telling every little while how many groups are done.
pub fn look_telling(groups: &[Vec<String>], tell: &mut dyn FnMut(usize)) -> Look {
    store::known_files(known); // a cache key's size and date come from the look too
    let start = Instant::now();
    let (seen, files, slowest) = if KEEP.load(Ordering::Relaxed) {
        look_keeping(groups, tell)
    } else {
        let (seen, slowest) = ask(groups, tell);
        let n = seen.len();
        (seen, n, slowest)
    };
    SEEN.with(|s| *s.borrow_mut() = Some(seen));
    Look { files, took: start.elapsed(), slowest }
}

type Answers = HashMap<String, Option<Metadata>>;

/// What this thread's look says of a file: None = it wasn't asked about.
fn known(p: &str) -> Option<Option<Metadata>> {
    SEEN.with(|s| s.borrow().as_ref().and_then(|m| m.get(p).cloned()))
}

/// A slow disk's answers, kept by the web server from one look to the next.
struct Kept {
    files: HashMap<String, (Option<Metadata>, Instant)>,
    /// When all of them were last asked for.
    at: Instant,
    /// Goes up when what's kept is dropped, or turned out to have changed.
    version: u64,
    refreshing: bool,
}

static KEEP: AtomicBool = AtomicBool::new(false);
static KEPT: LazyLock<Mutex<Kept>> =
    LazyLock::new(|| Mutex::new(Kept { files: HashMap::new(), at: Instant::now(), version: 0, refreshing: false }));
/// One look at a time: the tabs a page opens together ask for the same files, and the second finds the first's answers.
static ONE: Mutex<()> = Mutex::new(());
/// Kept answers older than this are still given, and asked for again behind the answer.
const REFRESH: Duration = Duration::from_secs(120);
/// "Not there" is taken for this long only: a drive plugged in or a share back shows at once.
const MISSING: Duration = Duration::from_secs(60);

fn kept() -> std::sync::MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// For the web server: a look that took long (a network share) leaves its answers for the next ones. A disk that
/// answers at once is asked every time.
pub fn keep_slow() {
    KEEP.store(true, Ordering::Relaxed);
}

/// The files may have changed (a job wrote): the next look asks the disk about all of them.
pub fn forget() {
    let mut k = kept();
    k.files.clear();
    k.version += 1;
}

/// Changes whenever a kept answer does; None when nothing is kept (a fast disk), so nothing can be concluded from it.
pub fn kept_version() -> Option<u64> {
    let k = kept();
    (!k.files.is_empty()).then_some(k.version)
}

/// `look_telling` from the kept answers, asking the disk only about the rest: the answers, how many were asked for, and
/// the slowest of those.
fn look_keeping(groups: &[Vec<String>], tell: &mut dyn FnMut(usize)) -> (Answers, usize, (Duration, String)) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut seen, mut rest) = (HashMap::new(), vec![]);
    let version = {
        let k = kept();
        for g in groups {
            let mut open = !g.is_empty();
            for p in g {
                match k.files.get(p) {
                    Some((Some(m), _)) => {
                        seen.insert(p.clone(), Some(m.clone()));
                        open &= !m.is_file();
                    }
                    Some((None, at)) if at.elapsed() < MISSING => {
                        seen.insert(p.clone(), None);
                    }
                    _ => break,
                }
                if !open {
                    break;
                }
            }
            if open && g.iter().any(|p| !seen.contains_key(p)) {
                rest.push(g.clone());
            }
        }
        k.version
    };
    let had = groups.len() - rest.len();
    let start = Instant::now();
    let (got, slowest) = ask(&rest, &mut |n| tell(had + n));
    let n = got.len();
    let mut k = kept();
    if k.version == version && (start.elapsed() >= SLOW || !k.files.is_empty()) {
        if k.files.is_empty() {
            k.at = Instant::now();
        }
        k.files.extend(got.iter().map(|(p, m)| (p.clone(), (m.clone(), Instant::now()))));
    }
    if !k.files.is_empty() && k.at.elapsed() >= REFRESH && !k.refreshing {
        k.refreshing = true;
        std::thread::spawn(refresh);
    }
    drop(k);
    seen.extend(got);
    (seen, n, slowest)
}

/// Asks for every kept file again.
fn refresh() {
    let (paths, version) = {
        let k = kept();
        (k.files.keys().map(|p| vec![p.clone()]).collect::<Vec<_>>(), k.version)
    };
    let got = ask(&paths, &mut |_| {}).0;
    let mut k = kept();
    k.refreshing = false;
    if k.version != version {
        return; // dropped meanwhile
    }
    let is = |m: &Option<Metadata>| m.as_ref().map(|m| (m.len(), m.modified().ok()));
    if got.iter().any(|(p, m)| k.files.get(p).is_none_or(|(old, _)| is(old) != is(m))) {
        k.version += 1;
    }
    k.at = Instant::now();
    k.files.extend(got.into_iter().map(|(p, m)| (p, (m, Instant::now()))));
}

fn ask(groups: &[Vec<String>], tell: &mut dyn FnMut(usize)) -> (Answers, (Duration, String)) {
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let work = || {
        let mut got: Vec<(String, Option<Metadata>)> = vec![];
        let mut slowest = (Duration::ZERO, String::new());
        while let Some(group) = groups.get(next.fetch_add(1, Ordering::Relaxed)) {
            for p in group {
                let t = Instant::now();
                let m = std::fs::metadata(p).ok();
                let d = t.elapsed();
                if d > slowest.0 {
                    slowest = (d, p.clone());
                }
                let found = m.as_ref().is_some_and(Metadata::is_file);
                got.push((p.clone(), m));
                if found {
                    break;
                }
            }
            done.fetch_add(1, Ordering::Relaxed);
        }
        (got, slowest)
    };
    let threads = AT_ONCE.min(groups.len().div_ceil(8)).max(1);
    let parts: Vec<_> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        let mut wait = Duration::from_micros(200); // a local disk's look is over in milliseconds
        while !hs.iter().all(|h| h.is_finished()) {
            std::thread::sleep(wait);
            wait = (wait * 2).min(Duration::from_millis(100));
            tell(done.load(Ordering::Relaxed));
        }
        hs.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    let mut seen = HashMap::new();
    let mut slowest = (Duration::ZERO, String::new());
    for (got, s) in parts {
        seen.extend(got);
        if s.0 > slowest.0 {
            slowest = s;
        }
    }
    (seen, slowest)
}

/// `std::fs::metadata(p).ok()`: this thread's look's answer, else the disk's.
pub fn metadata(p: &str) -> Option<Metadata> {
    known(p).unwrap_or_else(|| std::fs::metadata(p).ok())
}

/// `Path::new(p).exists()`.
pub fn exists(p: &str) -> bool {
    there(p, |m| m.is_some())
}

/// `Path::new(p).is_file()`.
pub fn is_file(p: &str) -> bool {
    there(p, |m| m.is_some_and(|m| m.is_file()))
}

/// A thread's look is on: what it found is what it's asked for.
pub fn looking() -> bool {
    SEEN.with(|s| s.borrow().is_some())
}

/// The files of a job (a command, not the web server) found to be there, when asking for them one by one is slow.
struct Present {
    /// Every track's possible paths.
    tracks: fn() -> Vec<Vec<String>>,
    /// The time this job has spent asking.
    asked: Duration,
    found: Option<(Instant, HashSet<String>)>,
}

static PRESENT: Mutex<Option<Present>> = Mutex::new(None);
/// Asking has taken this long: time for one look at every track's file.
const SLOW: Duration = Duration::from_millis(700);
/// A file found is taken as there for this long.
const FOUND_FOR: Duration = Duration::from_secs(600);

/// For a job: `exists` and `is_file`, asked about one track after another all over it, make one counted look at every
/// track's file once they've proved slow (a network share), and answer from it for the files that were there. Only that
/// a file is there is kept, never its size or date, which the job may change itself; a file not found is asked for
/// again. On a disk that answers at once nothing changes.
pub fn present_when_slow(tracks: fn() -> Vec<Vec<String>>) {
    *PRESENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Present { tracks, asked: Duration::ZERO, found: None });
}

fn there(p: &str, says: impl Fn(Option<&Metadata>) -> bool) -> bool {
    if let Some(known) = SEEN.with(|s| s.borrow().as_ref().and_then(|m| m.get(p).map(|m| says(m.as_ref())))) {
        return known;
    }
    let lock = || PRESENT.lock().unwrap_or_else(|e| e.into_inner());
    let tracks = match lock().as_mut() {
        None => None,
        Some(j) => {
            if j.found.as_ref().is_some_and(|(at, _)| at.elapsed() >= FOUND_FOR) {
                (j.found, j.asked) = (None, Duration::ZERO);
            }
            match &j.found {
                Some((_, f)) if f.contains(p) => return true,
                Some(_) => None,
                None if j.asked >= SLOW => {
                    j.found = Some((Instant::now(), HashSet::new())); // once, whoever asks meanwhile
                    Some(j.tracks)
                }
                None => None,
            }
        }
    };
    if let Some(tracks) = tracks {
        let mut had = HashSet::new();
        let groups: Vec<_> = tracks().into_iter().filter(|g| g.first().is_some_and(|p| had.insert(p.clone()))).collect();
        let mut c = crate::counter::Counter::new(groups.len(), "looking for your tracks' files");
        let files: HashSet<String> = ask(&groups, &mut |n| c.at(n)).0.into_iter()
            .filter(|(_, m)| m.as_ref().is_some_and(Metadata::is_file)).map(|(p, _)| p).collect();
        let found = files.contains(p);
        if let Some(j) = lock().as_mut() {
            j.found = Some((Instant::now(), files));
        }
        if found {
            return true;
        }
    }
    let t = Instant::now();
    let v = says(std::fs::metadata(p).ok().as_ref());
    if let Some(j) = lock().as_mut() {
        j.asked += t.elapsed();
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answers are the disk's at the look, for this thread only, and gone with it.
    #[test]
    fn a_look_answers_until_it_is_dropped() {
        let d = std::env::temp_dir().join(format!("ondisk-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let at = |n: &str| d.join(n).display().to_string();
        let (a, b, folder) = (at("a.mp3"), at("b.mp3"), d.display().to_string());
        std::fs::write(&a, "one").unwrap();
        let l = look(&[vec![a.clone()], vec![b.clone()], vec![folder.clone()]]);
        assert_eq!(l.files, 3);
        assert!(is_file(&a) && !exists(&b) && exists(&folder) && !is_file(&folder));
        // changed after the look: its answers stay, another thread's are the disk's
        std::fs::remove_file(&a).unwrap();
        std::fs::write(&b, "two").unwrap();
        assert!(is_file(&a) && !is_file(&b));
        assert_eq!(metadata(&a).unwrap().len(), 3);
        let (a2, b2) = (a.clone(), b.clone());
        assert_eq!(std::thread::spawn(move || (is_file(&a2), is_file(&b2))).join().unwrap(), (false, true));
        drop(l);
        assert!(!exists(&a) && is_file(&b));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A job whose files answer slowly looks once for all of them; what it found stays found, what it didn't is asked for.
    #[test]
    fn a_slow_job_looks_once() {
        let d = std::env::temp_dir().join(format!("ondisk-job-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        fn at(n: &str) -> String {
            std::env::temp_dir().join(format!("ondisk-job-{}", std::process::id())).join(n).display().to_string()
        }
        std::fs::write(at("a"), "").unwrap();
        present_when_slow(|| vec![vec![at("a")], vec![at("b")], vec![]]);
        let found = || PRESENT.lock().unwrap().as_ref().unwrap().found.as_ref().map(|f| f.1.len());
        assert!(is_file(&at("a")) && !exists(&at("b")));
        assert_eq!(found(), None, "a fast disk: no look");
        PRESENT.lock().unwrap().as_mut().unwrap().asked = SLOW;
        assert!(!exists(&at("b")));
        assert_eq!(found(), Some(1));
        std::fs::remove_file(at("a")).unwrap();
        std::fs::write(at("b"), "").unwrap();
        assert!(is_file(&at("a")) && is_file(&at("b")));
        *PRESENT.lock().unwrap() = None;
        assert!(!exists(&at("a")));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// What the web server keeps of a slow disk: found files stay found until `forget`, a refresh sees what changed.
    #[test]
    fn a_slow_disks_answers_are_kept() {
        let d = std::env::temp_dir().join(format!("ondisk-kept-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let at = |n: &str| d.join(n).display().to_string();
        let (a, b, c) = (at("a"), at("b"), at("c"));
        std::fs::write(&a, "one").unwrap();
        std::fs::write(&c, "c").unwrap();
        let groups = [vec![a.clone(), c.clone()], vec![b.clone()]];
        let look = |g: &[Vec<String>]| {
            let (seen, asked, _) = look_keeping(g, &mut |_| {});
            (seen.get(&a).cloned().flatten().map(|m| m.len()), seen.get(&b).map(Option::is_some), asked)
        };
        // a fast disk: asked each time, nothing kept
        assert_eq!((look(&groups), look(&groups)), ((Some(3), Some(false), 2), (Some(3), Some(false), 2)));
        assert_eq!(kept_version(), None);
        // kept: the same answers without asking, also what isn't there
        let keep = |p: &str| { kept().files.insert(p.into(), (std::fs::metadata(p).ok(), Instant::now())); };
        keep(&a);
        assert_eq!(look(&groups), (Some(3), Some(false), 1));
        std::fs::write(&a, "longer").unwrap();
        std::fs::write(&b, "").unwrap();
        assert_eq!(look(&groups), (Some(3), Some(false), 0));
        // a file that wasn't there is asked for again after a minute, a refresh sees the changed one
        kept().files.get_mut(&b).unwrap().1 = Instant::now().checked_sub(MISSING).unwrap();
        assert_eq!(look(&groups), (Some(3), Some(true), 1));
        let v = kept_version().unwrap();
        refresh();
        assert_eq!((look(&groups), kept_version()), ((Some(6), Some(true), 0), Some(v + 1)));
        refresh();
        assert_eq!(kept_version(), Some(v + 1), "nothing changed");
        std::fs::remove_file(&a).unwrap();
        forget();
        assert_eq!((look(&groups), kept_version()), ((None, Some(true), 3), None));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A track's second path isn't asked about when the first is there; asked for anyway, the disk answers.
    #[test]
    fn the_first_path_that_is_a_file_ends_its_group() {
        let d = std::env::temp_dir().join(format!("ondisk-group-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a").display().to_string(), d.join("b").display().to_string());
        std::fs::write(&a, "").unwrap();
        std::fs::write(&b, "").unwrap();
        let l = look(&[vec![a.clone(), b.clone()]]);
        assert_eq!(l.files, 1);
        assert!(is_file(&b));
        drop(l);
        assert_eq!(look(&[]).files, 0);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
