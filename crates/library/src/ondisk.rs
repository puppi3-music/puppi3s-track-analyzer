//! One look at many files, shared by everything one answer of the page asks about them.
//!
//! The Setup checks ask "is this track's file there, and how big and old is it" in several steps (the collection's
//! tracks, those changed since their scan, the cue count, the beat grids). On a local disk each question costs
//! microseconds. On a network share it costs a round trip: 13 ms each on a 7,179-track collection (a report,
//! 2026-12-23), so four questions per track, one after another, took six minutes when the share answered well and hours
//! when it didn't. `look` asks once per file, many at a time, and the steps read its answers.
//!
//! The answers belong to the thread and to the `Look` that made them: they go when it's dropped, so nothing is older
//! than the answer it's part of, and a write, a scan or a job never sees them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::Metadata;
use std::sync::atomic::{AtomicUsize, Ordering};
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
    let start = Instant::now();
    let next = AtomicUsize::new(0);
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
        }
        (got, slowest)
    };
    let threads = AT_ONCE.min(groups.len().div_ceil(8)).max(1);
    let parts: Vec<_> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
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
    let files = seen.len();
    SEEN.with(|s| *s.borrow_mut() = Some(seen));
    Look { files, took: start.elapsed(), slowest }
}

/// `std::fs::metadata(p).ok()`: this thread's look's answer, else the disk's.
pub fn metadata(p: &str) -> Option<Metadata> {
    let known = SEEN.with(|s| s.borrow().as_ref().and_then(|m| m.get(p).cloned()));
    known.unwrap_or_else(|| std::fs::metadata(p).ok())
}

/// `Path::new(p).exists()`.
pub fn exists(p: &str) -> bool {
    metadata(p).is_some()
}

/// `Path::new(p).is_file()`.
pub fn is_file(p: &str) -> bool {
    metadata(p).is_some_and(|m| m.is_file())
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
