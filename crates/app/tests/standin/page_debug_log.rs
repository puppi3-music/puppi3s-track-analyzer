//! The debug log (crates/app/src/debuglog.rs): off until the Setup tab's switch or `TRACK_ANALYZER_DEBUG` turns it
//! on, then every request, the start-up facts and the timed file checks have their lines in what the page writes
//! (the launcher's web.log). A report of Setup checks that sat for hours came with a one-line log (2026-12-23).

use crate::common;
use common::*;
use std::time::{Duration, Instant};

fn status(web: &Web) -> (bool, bool, Json) {
    let d = at(&web.get("/api/setup"), "debug_log").clone();
    (at(&d, "on") == &Json::Bool(true), at(&d, "env") == &Json::Bool(true), at(&d, "file").clone())
}

/// What the page wrote, once it has a line with `what` (the facts come from a thread of their own); 10 s at most.
fn wrote_with(web: &Web, what: &str) -> String {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let t = web.wrote();
        if t.contains(what) || Instant::now() > end {
            return t;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn setting(lib: &Lib) -> bool {
    std::fs::read_to_string(lib.data.join("settings.json")).unwrap_or_default().contains("\"debug_log\"")
}

#[test]
fn the_switch_turns_the_debug_log_on_and_off_without_a_restart() {
    let lib = library();
    let web = lib.web();
    assert_eq!(status(&web), (false, false, Json::Null));
    assert!(!web.wrote().contains("  debug: "), "{}", web.wrote());

    let (code, d) = web.post("/api/debug-log", "{\"on\": true}");
    assert_eq!((code, at(&d, "on")), (200, &Json::Bool(true)));
    assert!(setting(&lib));
    assert!(status(&web).0);
    // each request with its time and status, and the gridded tracks' file checks counted
    let t = wrote_with(&web, "  debug: GET /api/setup took ");
    let line = t.lines().find(|l| l.contains("  debug: GET /api/setup took ")).unwrap_or_else(|| panic!("{t}"));
    assert!(line.ends_with(" s (200)"), "{line}");
    assert!(line.as_bytes()[4] == b'-' && line.as_bytes()[13] == b':', "the line starts with its date and time: {line}");
    assert!(t.contains("  debug: POST /api/debug-log took "), "{t}");

    let (code, d) = web.post("/api/debug-log", "{\"on\": false}");
    assert_eq!((code, at(&d, "on")), (200, &Json::Bool(false)));
    assert!(!setting(&lib), "off leaves the key out");
    web.get("/api/stats");
    assert!(!web.wrote().contains("GET /api/stats"), "{}", web.wrote());

    // a run from a terminal has no file to show, and anything but true or false is refused
    let (code, e) = web.post("/api/debug-log", "{\"reveal\": true}");
    assert_eq!(code, 400);
    assert!(format!("{e:?}").contains("started in a terminal"), "{e:?}");
    assert_eq!(web.post("/api/debug-log", "{\"on\": \"yes\"}").0, 400);
}

#[test]
fn the_variable_keeps_it_on_and_the_launchers_run_names_its_file() {
    let lib = library();
    let web = lib.web_with(&[], &[("TRACK_ANALYZER_DEBUG", "1".as_ref()), ("TRACK_ANALYZER_LAUNCHER", "1".as_ref())]);
    let (on, env, file) = status(&web);
    assert!(on && env);
    assert_eq!(std::path::Path::new(str_of(&file)), lib.data.join("logs").join("web.log"));
    // the switch can't turn off what the variable turned on
    let (code, d) = web.post("/api/debug-log", "{\"on\": false}");
    assert_eq!((code, at(&d, "on"), at(&d, "env")), (200, &Json::Bool(true), &Json::Bool(true)));
    assert!(status(&web).0);
}

/// `web --debug`: on for this run only, nothing saved, and the switch can't turn it off.
#[test]
fn the_option_turns_it_on_for_one_run() {
    let lib = library();
    let web = lib.web_with(&["--debug"], &[]);
    let (on, kept, _) = status(&web);
    assert!(on && kept);
    let t = wrote_with(&web, "  debug: GET /api/setup took ");
    assert!(t.contains("  debug: GET /api/setup took "), "{t}");
    assert!(!setting(&lib));
}

/// The log without the debug log: what this run works with (the version, the system, the library and its tracks per
/// disk or share), each Setup step as it begins the first time, so a stuck one is the last line, and each job with how
/// long it took.
#[test]
fn the_log_says_what_it_works_with_and_what_it_does() {
    let lib = library();
    let web = lib.web();
    let t = wrote_with(&web, "'s library ");
    assert!(t.contains("  Version "), "{t}");
    let facts = t.lines().find(|l| l.contains("  Traktor's library ")).unwrap_or_else(|| panic!("{t}"));
    assert!(facts.contains(&lib.nml.display().to_string()) && facts.contains(" tracks ("), "{facts}");
    web.get("/api/setup");
    web.get("/api/setup");
    let t = wrote_with(&web, "  Setup checks: done in ");
    let at = |s: &str| t.find(s).unwrap_or_else(|| panic!("{s}: {t}"));
    assert!(at("  Setup checks: looking for your tracks' files") < at("  Setup checks: looked at "));
    assert!(at("  Setup checks: looked at ") < at("  Setup checks: reading Traktor's collection"));
    assert!(at("  Setup checks: reading Traktor's collection") < at("  Setup checks: checking the beat grids"));
    assert!(at("  Setup checks: checking the beat grids") < at("  Setup checks: done in "));
    assert_eq!(t.matches("  Setup checks: done in ").count(), 1, "the page asks again and again: said once\n{t}");
    assert!(!t.contains("reticulating"), "{t}");
    job(&web, "sync", Json::Object(vec![]), true);
    let t = wrote_with(&web, "  Job ended (ok) after ");
    assert!(t.contains("  Job started: ") && t.contains("  Job ended (ok) after "), "{t}");
}

/// With it off there's no line for a request, a step's time or a file check that isn't slow.
#[test]
fn nothing_is_written_for_a_fast_page_with_the_debug_log_off() {
    let lib = library();
    let web = lib.web();
    web.get("/api/setup");
    web.get("/api/stats");
    let t = web.wrote();
    assert!(!t.contains("  debug: ") && !t.contains("  slow: "), "{t}");
}

/// What is slow has its line with the debug log off: the request, each named step, and the file checks with how many
/// there were and the slowest one's disk or share, not its folders or name. (`TRACK_ANALYZER_SLOW_MS=0`: everything
/// counts as slow, as five seconds a step would on a disk that answers slowly.)
#[test]
fn what_is_slow_is_written_with_the_debug_log_off() {
    let lib = library();
    let web = lib.web_with(&[], &[("TRACK_ANALYZER_SLOW_MS", "0".as_ref())]);
    assert!(!status(&web).0);
    let t = wrote_with(&web, "  slow: GET /api/setup took ");
    assert!(t.contains("  slow: GET /api/setup took "), "{t}");
    assert!(t.contains("  slow: \"Setup checks: reading Traktor's collection\" took "), "{t}");
    assert!(!t.contains("  debug: "), "{t}");
    let music = lib.music.display().to_string();
    for l in t.lines().filter(|l| l.contains(" file checks took ")) {
        assert!(!l.contains(&music), "a track's folder in the line: {l}");
    }
}

/// A launcher with a window (the zip's): the page saves the window's lines itself, from its first one, keeps the run
/// before's, and the icon beside it is told where. A start that finds the port taken leaves the log alone.
#[test]
fn a_launchers_window_is_saved_too() {
    let lib = library();
    let logs = lib.data.join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("web.log"), "an older run\n").unwrap();
    let env: [(&str, &std::ffi::OsStr); 1] = [("TRACK_ANALYZER_LAUNCHER", "window".as_ref())];
    let web = lib.web_with(&[], &env);
    let log = || std::fs::read_to_string(logs.join("web.log")).unwrap();
    assert_eq!(std::path::Path::new(str_of(&status(&web).2)), logs.join("web.log"));
    assert_eq!(std::path::Path::new(str_of(at(&web.get("/api/tray-icon"), "log"))), logs.join("web.log"));
    assert_eq!(std::fs::read_to_string(logs.join("web-previous.log")).unwrap(), "an older run\n");
    wrote_with(&web, "'s library ");
    let end = Instant::now() + Duration::from_secs(10);
    while !log().contains("'s library ") && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    let t = log();
    assert!(t.starts_with("Puppi3's Track Analyzer web page on ") && t.contains("  Version ") && t.contains("'s library "), "{t}");
    assert!(str_of(at(&web.get("/api/log"), "text")).contains("  Version "));
    let port = web.port.to_string();
    let second = lib.command(&["web", "--no-open", "--port", &port]).envs(env).output().unwrap();
    assert!(!second.status.success());
    assert!(log().starts_with(&t), "{}", log());
    assert_eq!(web.post("/api/quit", "{}").0, 200);
    let end = Instant::now() + Duration::from_secs(10);
    while !log().ends_with("Stopped.\n") && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(log().ends_with("\nStopped.\n"), "{}", log());
    drop(web);
    // stopped for an update: the new version goes on in the same log
    std::fs::write(logs.join("web.log"), "before\nRestarting with the new version…\n").unwrap();
    let web = lib.web_with(&[], &env);
    assert!(log().starts_with("before\nRestarting with the new version…\nPuppi3's Track Analyzer web page on "), "{}", log());
    drop(web);
}
