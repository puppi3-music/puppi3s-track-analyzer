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
    // the facts: the version and system, where the lines go, and the library with its tracks per disk or share
    let t = wrote_with(&web, "'s library ");
    assert!(t.contains("  debug: version "), "{t}");
    assert!(t.contains("  debug: started in a terminal: these lines aren't saved to a file"), "{t}");
    let facts = t.lines().find(|l| l.contains("  debug: Traktor's library ")).unwrap_or_else(|| panic!("{t}"));
    assert!(facts.contains(&lib.nml.display().to_string()) && facts.contains(" tracks ("), "{facts}");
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
    let t = wrote_with(&web, "'s library ");
    assert!(t.contains("  debug: version ") && t.contains("  debug: this log: "), "{t}");
    let (on, env, file) = status(&web);
    assert!(on && env);
    assert_eq!(std::path::Path::new(str_of(&file)), lib.data.join("logs").join("web.log"));
    // the switch can't turn off what the variable turned on
    let (code, d) = web.post("/api/debug-log", "{\"on\": false}");
    assert_eq!((code, at(&d, "on"), at(&d, "env")), (200, &Json::Bool(true), &Json::Bool(true)));
    assert!(status(&web).0);
}

/// With it off the log stays as it was: no line for a request, a step or a file check that isn't slow.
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
