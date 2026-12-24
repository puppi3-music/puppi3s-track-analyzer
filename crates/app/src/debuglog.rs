//! The web page's log lines beyond errors: what was slow (always), and with the debug log on every request, named
//! step and run of file checks with its time. They go to stderr, saved as `<data folder>/logs/web.log`
//! (web-previous.log: the run before): by the installed app's starter, which has no window, or in a launcher's window by
//! this process itself (`keep`). A terminal run only shows them there.
//!
//! Why: a Windows report (2026-12-23) of the Setup checks sitting two hours on one step, with a 7,179-track
//! collection, came with a one-line log: nothing said which step it was, which files, or which request the rest of
//! the page was waiting for.
//!
//! On: `TRACK_ANALYZER_DEBUG=1`, or `"debug_log": true` in settings.json (the Setup tab's switch; by hand when the
//! page won't load), or `web --debug`. Only the `web` command's own process writes these lines: a job's or a worker's output is the
//! page's job panel, and a command in a terminal prints what it always printed.

use std::cell::RefCell;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// settings.json's key (a bool; left out when off).
pub const SETTING: &str = "debug_log";
pub const ENV: &str = "TRACK_ANALYZER_DEBUG";
/// What takes this long gets its line with the debug log off too (`slow_after`).
pub const SLOW: Duration = Duration::from_secs(5);
/// With the debug log on: the shortest step or wait worth a line (a poll's Setup checks are eight steps a second).
const WORTH: Duration = Duration::from_millis(100);

/// `SLOW`, or `TRACK_ANALYZER_SLOW_MS` milliseconds: the tests' way to a slow line without a slow disk (0: everything
/// is slow), and a lower bar for a report where nothing reaches five seconds.
fn slow_after() -> Duration {
    static AFTER: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *AFTER.get_or_init(|| std::env::var("TRACK_ANALYZER_SLOW_MS").ok().and_then(|v| v.trim().parse().ok()).map_or(SLOW, Duration::from_millis))
}

/// `web --debug` was given (`flag`).
static FLAG: AtomicBool = AtomicBool::new(false);
static SERVER: AtomicBool = AtomicBool::new(false);
/// 0: not read yet, 1: off, 2: on.
static STATE: AtomicU8 = AtomicU8::new(0);
/// The request that took the library lock last (`holds`).
static HOLDER: Mutex<String> = Mutex::new(String::new());

thread_local! {
    /// The request this thread is answering (`named`).
    static CURRENT: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The `web` command's start: from here on this process writes the lines.
pub fn start_server() {
    SERVER.store(true, Ordering::Relaxed);
}

/// This process is the web server (not one of its jobs, nor a command in a terminal).
pub fn serving() -> bool {
    server()
}

fn server() -> bool {
    SERVER.load(Ordering::Relaxed)
}

/// `web --debug`: on for this run, whatever settings.json says.
pub fn flag() {
    FLAG.store(true, Ordering::Relaxed);
}

/// Kept on by how this run was started: `--debug`, or `TRACK_ANALYZER_DEBUG` with anything but nothing, 0, false, no
/// or off.
pub fn env_on() -> bool {
    FLAG.load(Ordering::Relaxed) || env_says(std::env::var(ENV).ok().as_deref())
}

fn env_says(v: Option<&str>) -> bool {
    let v = v.unwrap_or("").trim().to_ascii_lowercase();
    !matches!(v.as_str(), "" | "0" | "false" | "no" | "off")
}

fn setting_on() -> bool {
    store::settings::get(&crate::host::home().join("settings.json"), SETTING).ok().flatten() == Some(store::pyjson::Json::Bool(true))
}

/// The debug log is on (read once; the page's switch tells `set`).
pub fn on() -> bool {
    if !server() {
        return false;
    }
    match STATE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let v = env_on() || setting_on();
            STATE.store(if v { 2 } else { 1 }, Ordering::Relaxed);
            v
        }
    }
}

/// The Setup tab's switch, just saved. The environment variable and `--debug` keep it on.
pub fn set(v: bool) {
    STATE.store(if v || env_on() { 2 } else { 1 }, Ordering::Relaxed);
}

/// Where this run's lines are saved: by the installed app's starter (the variable is 1), or by `keep`. None: they are
/// only in the terminal the page was started in.
pub fn file() -> Option<PathBuf> {
    match std::env::var("TRACK_ANALYZER_LAUNCHER").as_deref() {
        Ok("1") => Some(path()),
        _ => KEPT.get().map(|_| path()),
    }
}

fn path() -> PathBuf {
    crate::host::home().join("logs").join("web.log")
}

/// The log this process writes itself (`keep`), and the lines from before it was opened (None from then on).
static KEPT: OnceLock<Mutex<File>> = OnceLock::new();
static EARLY: Mutex<Option<Vec<String>>> = Mutex::new(Some(Vec::new()));
/// The log's last line when the page stops to be started again: the next run goes on in the same file.
const RESTARTS: &str = "Restarting with the new version…";
/// How a report tells a run that ended as it should (report.rs).
pub const STOPPED: &str = "Stopped.";

/// Started by a launcher in a window (`Start Puppi3's Track Analyzer.command`, `.bat`): the window shows the lines, and
/// this process saves them too.
fn in_window() -> bool {
    std::env::var("TRACK_ANALYZER_LAUNCHER").as_deref() == Ok("window")
}

/// A line of this process: on stderr, and in the log it keeps.
pub fn out(m: &str) {
    eprintln!("{m}");
    save(m);
}

fn save(m: &str) {
    if KEPT.get().is_none() && server() && in_window()
        && let Some(early) = EARLY.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
    {
        early.push(m.to_string());
        return;
    }
    if let Some(f) = KEPT.get() {
        // one write for the line, so nothing waits in a buffer when the window is closed
        let _ = f.lock().unwrap_or_else(|e| e.into_inner()).write_all(format!("{m}\n").as_bytes());
    }
}

/// From here on the lines are saved too, those since the server's start first. Called once the page has its port: a
/// second start that finds it taken leaves the running one's log alone.
pub fn keep() {
    if !in_window() {
        return;
    }
    let mut early = EARLY.lock().unwrap_or_else(|e| e.into_inner()); // a line meanwhile waits, and comes after these
    let before = early.take().unwrap_or_default();
    match open(&path()) {
        Ok(f) => {
            let _ = KEPT.set(Mutex::new(f));
            before.iter().for_each(|m| save(m));
        }
        Err(e) => eprintln!("The log isn't saved, it's only in this window: {}: {e}", path().display()),
    }
    drop(early);
    let shown = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        shown(p);
        save(&p.to_string());
    }));
}

/// The log, begun again with the last run's kept beside it; after a restart, the same one.
fn open(log: &Path) -> std::io::Result<File> {
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let goes_on = crate::native::report::end_of(log).is_ok_and(|(t, _)| t.trim_end().ends_with(RESTARTS));
    if log.exists() && !goes_on {
        std::fs::rename(log, log.with_file_name("web-previous.log"))?;
    }
    File::options().create(true).append(true).open(log)
}

/// The page stops to be started again (the launcher says so in its window).
pub fn restarts() {
    save(RESTARTS);
}

/// Closing its window is how a launcher's run is stopped, and the system ends the process at that: the log says so
/// first, or a report would call it a run that didn't stop normally. Only with a window to close: `nohup` has none,
/// and goes on.
pub async fn window_closed() {
    use std::io::IsTerminal;
    if KEPT.get().is_none() || !std::io::stderr().is_terminal() {
        return;
    }
    #[cfg(unix)]
    let closed = match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()) {
        Ok(mut s) => s.recv().await.is_some(),
        Err(_) => false,
    };
    #[cfg(windows)]
    let closed = match tokio::signal::windows::ctrl_close() {
        Ok(mut s) => s.recv().await.is_some(),
        Err(_) => false,
    };
    if closed {
        save(&format!("The window was closed. {STOPPED}"));
        std::process::exit(129); // as the hangup itself would end it
    }
}

fn stamp() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let [y, mo, d, h, mi, s] = library::localtime::local(t).as_ref().map_or([1900, 1, 0, 0, 0, 0], library::localtime::fields);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

fn line(kind: &str, m: &str) {
    out(&format!("{}  {kind}: {m}", stamp()));
}

/// A line with its date and time whatever the switch says: what this run works with, and what it's doing now.
pub fn say(m: &str) {
    if server() {
        out(&format!("{}  {m}", stamp()));
    }
}

/// A line whatever the switch says: something took `SLOW` or longer.
fn slow(m: &str) {
    if server() {
        line("slow", m);
    }
}

/// A line with the debug log on (`m` isn't built otherwise).
pub fn debug(m: impl FnOnce() -> String) {
    if on() {
        line("debug", &m());
    }
}

/// "0.42 s", "12.3 s", "6780.2 s (1 h 53 min)".
pub fn secs(d: Duration) -> String {
    let s = d.as_secs_f64();
    let base = if s < 10.0 { format!("{s:.2} s") } else { format!("{s:.1} s") };
    let min = (s / 60.0) as u64;
    match min {
        0 | 1 => base,
        2..=59 => format!("{base} ({min} min)"),
        _ => format!("{base} ({} h {} min)", min / 60, min % 60),
    }
}

/// 7179 → "7,179".
pub fn count(n: usize) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The disk or share a file is on, without its folders and name: `Z:`, `\\server\share`, `/Volumes/Name`, else `/`.
pub fn root_of(p: &str) -> String {
    let b = p.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return p[..2].to_string();
    }
    let sep = |c: char| c == '\\' || c == '/';
    if p.len() > 2 && p.starts_with(|c| sep(c)) && p[1..].starts_with(|c| sep(c)) {
        let mut parts = p[2..].split(sep).filter(|x| !x.is_empty());
        return match (parts.next(), parts.next()) {
            (Some(server), Some(share)) => format!("\\\\{server}\\{share}"),
            (Some(server), None) => format!("\\\\{server}"),
            _ => "\\\\".into(),
        };
    }
    if let Some(rest) = p.strip_prefix("/Volumes/")
        && let Some(name) = rest.split('/').next().filter(|n| !n.is_empty())
    {
        return format!("/Volumes/{name}");
    }
    "/".into()
}

/// One thing that ended: its line when it was slow, or with the debug log on when it was worth one.
pub fn timed(what: impl FnOnce() -> String, d: Duration) {
    if d >= slow_after() {
        slow(&format!("{} took {}", what(), secs(d)));
    } else if d >= WORTH {
        debug(|| format!("{} took {}", what(), secs(d)));
    }
}

/// A request's answer. With the debug log on every request has its line, but for the page's two once-a-second polls
/// when they answer at once.
pub fn request(what: &str, path: &str, status: u16, d: Duration) {
    if d >= slow_after() {
        slow(&format!("{what} took {} ({status})", secs(d)));
    } else if d >= WORTH || !matches!(path, "/api/doing" | "/api/jobs" | "/api/tray-icon") {
        debug(|| format!("{what} took {} ({status})", secs(d)));
    }
}

/// A named step of the page's "Loading…" line that ended (`web::Doing`).
pub fn step(text: &str, d: Duration) {
    timed(|| format!("\"{text}\""), d);
}

/// A step that hasn't ended: said after a minute, after ten, then every half hour (`n`: how often it was said).
pub fn still_after(n: u32) -> Duration {
    Duration::from_secs(match n {
        0 => 60,
        1 => 600,
        n => 600 + 1800 * (n as u64 - 1),
    })
}

pub fn still_running(text: &str, d: Duration) {
    slow(&format!("still running after {}: \"{text}\"", secs(d)));
}

/// `f` as the answer to the request `what` ("GET /api/setup"): the name the lock's lines say.
pub fn named<T>(what: &str, f: impl FnOnce() -> T) -> T {
    CURRENT.with(|c| *c.borrow_mut() = what.to_string());
    let v = f();
    CURRENT.with(|c| c.borrow_mut().clear());
    v
}

fn current() -> String {
    let c = CURRENT.with(|c| c.borrow().clone());
    if c.is_empty() { "a request".into() } else { c }
}

/// Who has the library lock now, asked by a request that finds it taken.
pub fn holder() -> String {
    let h = HOLDER.lock().map(|h| h.clone()).unwrap_or_default();
    if h.is_empty() { "another request".into() } else { h }
}

/// This request has the library lock now.
pub fn holds() {
    if server()
        && let Ok(mut h) = HOLDER.lock()
    {
        *h = current();
    }
}

/// This request waited `d` for the library lock, which `behind` had when it asked.
pub fn waited(d: Duration, behind: &str) {
    timed(|| format!("{} waited for {behind}; that wait", current()), d);
}

/// A run of file checks (is it there, its size and time), timed: how many, how long together, and the slowest one.
/// One line when it ends: always when the run took `SLOW` or longer, else with the debug log on. The slowest file is
/// named in full only with the debug log on; else by its disk or share (`root_of`).
pub struct Files {
    what: &'static str,
    n: usize,
    total: Duration,
    worst: Duration,
    at: String,
}

impl Files {
    pub fn new(what: &'static str) -> Files {
        Files { what, n: 0, total: Duration::ZERO, worst: Duration::ZERO, at: String::new() }
    }

    /// `f`, the check of the file `p`.
    pub fn check<T>(&mut self, p: &str, f: impl FnOnce() -> T) -> T {
        if !server() {
            return f();
        }
        let t = Instant::now();
        let v = f();
        let d = t.elapsed();
        self.n += 1;
        self.total += d;
        if d > self.worst || self.at.is_empty() {
            self.worst = d;
            self.at = p.to_string();
        }
        v
    }

    fn text(&self, full: bool) -> String {
        let at = if full { self.at.clone() } else { root_of(&self.at) };
        format!("{}: {} file checks took {}; the slowest {} ({at})", self.what, count(self.n), secs(self.total), secs(self.worst))
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        if self.n == 0 {
            return;
        }
        if self.total >= slow_after() {
            slow(&self.text(on()));
        } else {
            debug(|| self.text(true));
        }
    }
}

/// One look at many files, several at a time (`library::ondisk`): how many, how long, and the slowest one, named as
/// `Files` names it.
pub fn looked(n: usize, took: Duration, worst: Duration, at: &str) {
    timed(|| format!("Looking at {} tracks' files (the slowest {} on {})", count(n), secs(worst),
                     if on() { at.to_string() } else { root_of(at) }), took);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_seconds_with_the_minutes_beside_a_long_one() {
        assert_eq!(secs(Duration::from_millis(420)), "0.42 s");
        assert_eq!(secs(Duration::from_millis(12_340)), "12.3 s");
        assert_eq!(secs(Duration::from_secs(119)), "119.0 s");
        assert_eq!(secs(Duration::from_secs(600)), "600.0 s (10 min)");
        assert_eq!(secs(Duration::from_millis(6_780_200)), "6780.2 s (1 h 53 min)");
    }

    #[test]
    fn counts_have_their_commas() {
        assert_eq!([count(0), count(999), count(1000), count(7179), count(1_234_567)], ["0", "999", "1,000", "7,179", "1,234,567"]);
    }

    /// The always-on line names the slowest file's disk or share, never its folders or name.
    #[test]
    fn a_files_root_is_its_drive_share_or_volume() {
        assert_eq!(root_of(r"Z:\Sets\a.mp3"), "Z:");
        assert_eq!(root_of(r"\\nas\music\Sets\a.mp3"), r"\\nas\music");
        assert_eq!(root_of("//nas/music/Sets/a.mp3"), r"\\nas\music");
        assert_eq!(root_of(r"\\nas"), r"\\nas");
        assert_eq!(root_of("/Volumes/1TB/Sets/a.mp3"), "/Volumes/1TB");
        assert_eq!(root_of("/Users/someone/Music/a.mp3"), "/");
        assert_eq!(root_of(""), "/");
    }

    #[test]
    fn the_variable_is_on_unless_it_says_no() {
        for v in ["1", "true", "yes", " on ", "debug"] {
            assert!(env_says(Some(v)), "{v}");
        }
        for v in ["", " ", "0", "false", "No", "OFF"] {
            assert!(!env_says(Some(v)), "{v}");
        }
        assert!(!env_says(None));
    }

    /// A slow run's line always says how many checks, how long, and the slowest one's disk or share; the file's own
    /// path only with the debug log on.
    #[test]
    fn a_run_of_file_checks_names_its_slowest_file_only_with_the_debug_log_on() {
        let f = Files { what: "Which gridded tracks are on disk", n: 7179, total: Duration::from_millis(6_780_200),
                        worst: Duration::from_millis(2100), at: r"\\nas\music\Sets\a.mp3".into() };
        assert_eq!(f.text(false), r"Which gridded tracks are on disk: 7,179 file checks took 6780.2 s (1 h 53 min); the slowest 2.10 s (\\nas\music)");
        assert!(f.text(true).ends_with(r"the slowest 2.10 s (\\nas\music\Sets\a.mp3)"), "{}", f.text(true));
    }

    /// A step still running is said after a minute, after ten, then every half hour.
    #[test]
    fn a_long_step_is_said_less_and_less_often() {
        let at: Vec<u64> = (0..5).map(|n| still_after(n).as_secs()).collect();
        assert_eq!(at, [60, 600, 2400, 4200, 6000]);
    }

    /// Outside the `web` command nothing is timed or written: the check just runs.
    #[test]
    fn a_command_in_a_terminal_writes_nothing() {
        assert!(!on());
        let mut f = Files::new("test");
        assert_eq!(f.check("a", || 3), 3);
        assert_eq!(f.n, 0);
    }
}
