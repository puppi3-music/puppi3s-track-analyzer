//! How far a long loop is, and how long it still takes: "[1200/7179  ~2:10 left] looking for your tracks' files".
//!
//! Every loop over someone's tracks can be long: a file on a network share costs a round trip, so what takes a blink on
//! a local disk took ten silent minutes on a 7,179-track collection (a report, 2026-12-24). A `Counter` says nothing in
//! its first second, so short runs read as before; after it, a line every two. Who shows it is the app's (`install`):
//! its log, and the page's bar.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// done, total, the seconds left (None: not known yet), what.
pub type Show = fn(usize, usize, Option<f64>, &str);
static SHOW: OnceLock<Show> = OnceLock::new();

const FIRST: Duration = Duration::from_secs(1);
const EVERY: Duration = Duration::from_secs(2);

/// The app's way to show a counter; without one (tests, other binaries) nothing is said.
pub fn install(f: Show) {
    let _ = SHOW.set(f);
}

/// Say it now, whatever the time: the start of something long, or an item under way.
pub fn show(done: usize, total: usize, left: Option<f64>, what: &str) {
    if let Some(f) = SHOW.get() {
        f(done, total, left, what);
    }
}

/// The seconds left after `done` of `total` in `took`, at the pace so far; None before the first is done.
pub fn left(done: usize, total: usize, took: Duration) -> Option<f64> {
    (done > 0).then(|| took.as_secs_f64() / done as f64 * total.saturating_sub(done) as f64)
}

pub struct Counter {
    what: String,
    total: usize,
    start: Instant,
    said: Option<Instant>,
}

impl Counter {
    pub fn new(total: usize, what: &str) -> Counter {
        Counter { what: what.into(), total, start: Instant::now(), said: None }
    }

    /// `done` of them are done now. True when it's time to say so.
    fn due(&self, done: usize) -> bool {
        match self.said {
            None => done < self.total && self.start.elapsed() >= FIRST,
            Some(t) => done >= self.total || t.elapsed() >= EVERY,
        }
    }

    pub fn at(&mut self, done: usize) {
        if self.due(done) {
            self.said = Some(Instant::now());
            show(done, self.total, left(done, self.total, self.start.elapsed()), &self.what);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_left_is_at_the_pace_so_far() {
        assert_eq!(left(0, 10, Duration::from_secs(5)), None);
        assert_eq!(left(2, 10, Duration::from_secs(4)), Some(16.0));
        assert_eq!(left(10, 10, Duration::from_secs(4)), Some(0.0));
    }

    /// Nothing in the first second, then every two, and the end only when something was said before it.
    #[test]
    fn a_short_run_says_nothing() {
        let ago = |s: u64| Instant::now() - Duration::from_secs(s);
        let mut c = Counter::new(10, "x");
        assert!(!c.due(3) && !c.due(10));
        c.start = ago(2);
        assert!(c.due(3) && !c.due(10));
        c.said = Some(ago(1));
        assert!(!c.due(4) && c.due(10));
        c.said = Some(ago(3));
        assert!(c.due(4));
    }
}
