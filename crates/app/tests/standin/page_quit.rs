//! Quit in the middle of a write into the DJ app (web.rs `wind_down`): the write ends first, whole and with its row in
//! Recent changes. The write is made slower than the time Quit gives everything else (DJTA_SLOW_WRITE), so without the
//! wait the page would be gone before it wrote anything.

use crate::common;
use crate::sync::{cue_v2, skip_if_running, traktor_cues};
use common::*;
use std::io::Write;
use std::time::{Duration, Instant};

fn until(web: &Web, what: &str) {
    let end = Instant::now() + Duration::from_secs(30);
    while !web.wrote().contains(what) {
        assert!(Instant::now() < end, "never wrote {what:?}: {}", web.wrote());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// POST `url` on a page whose writes are slow, and Quit once it is writing: what the page had written when it stopped.
fn quit_during(lib: &Lib, url: &str, body: &str) -> String {
    let web = lib.web_with(&[], &[("DJTA_SLOW_WRITE", "5".as_ref())]);
    let mut s = std::net::TcpStream::connect(("127.0.0.1", web.port)).unwrap(); // its answer isn't waited for
    let here = format!("127.0.0.1:{}", web.port);
    s.write_all(format!("POST {url} HTTP/1.1\r\nHost: {here}\r\nOrigin: http://{here}\r\nContent-Type: application/json\r\n\
                         Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).unwrap();
    until(&web, "stand-in: a slow write");
    assert_eq!(web.post("/api/quit", "{}").0, 200);
    until(&web, "Stopped.");
    let log = web.wrote();
    assert!(log.contains("Finishing a write into your DJ app before stopping"), "{log}");
    log
}

fn scanned() -> Lib {
    let lib = library();
    lib.scan();
    lib.cli(&["tag", "--multi"]);
    traktor_cues(&lib, &(cue_v2("AutoGrid", 4, 500.0, -1) + &cue_v2("Drop", 0, 2500.0, 0)));
    lib
}

/// The track of the collection's first entry (the one `scanned` gave a grid).
fn track(lib: &Lib) -> String {
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    let first = &t[..t.find("</ENTRY>").unwrap()];
    lib.files.iter().find(|f| first.contains(&format!("FILE=\"{}\"", esc(f.file_name().unwrap().to_str().unwrap()))))
        .unwrap().display().to_string()
}

fn approve(web: &Web, track: &str, url: &str, k: &str, v: Json) {
    let (code, j) = web.post(url, &body(vec![("path", Json::Str(track.into())), (k, v)]));
    assert_eq!(code, 200, "{url}: {}", store::pyjson::dumps(&j));
}

fn approve_grid(web: &Web, track: &str) {
    approve(web, track, "/api/grid/approve", "shift_ms", Json::Float(20.0));
}

/// The collection was written whole (it parses, nothing half made beside it), and Recent changes starts with `label`.
fn written_whole(lib: &Lib, before: &[u8], label: &str) {
    let now = std::fs::read(&lib.nml).unwrap();
    assert!(now != before, "nothing was written");
    library::write::check_xml(std::str::from_utf8(&now).unwrap()).unwrap();
    assert!(!lib.nml.with_file_name("collection.nml.track-analyzer-tmp").exists());
    let d = lib.web().get("/api/history");
    let l = str_of(at(&list(at(&d, "changes"))[0], "label")).to_string();
    assert!(l.contains(label), "{l}");
}

#[test]
fn an_edit_ends_before_quit() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let before = std::fs::read(&lib.nml).unwrap();
    quit_during(&lib, "/api/track/edit", &body(vec![("path", Json::Str(track(&lib))),
        ("changes", Json::Object(vec![("colour".into(), Json::Str("Violet".into()))]))]));
    written_whole(&lib, &before, "edited by hand");
}

#[test]
fn a_cue_write_ends_before_quit() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    approve(&lib.web(), &track(&lib), "/api/cues/approve", "plan",
            store::pyjson::loads(r#"{"add": [{"ms": 8500, "name": "Break", "type": "cue"}]}"#).unwrap());
    let before = std::fs::read(&lib.nml).unwrap();
    quit_during(&lib, "/api/cues/write", r#"{"dry_run": false}"#);
    written_whole(&lib, &before, "Cues into");
}

#[test]
fn a_grid_write_ends_before_quit() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    approve_grid(&lib.web(), &track(&lib));
    let before = std::fs::read(&lib.nml).unwrap();
    quit_during(&lib, "/api/grid/write", r#"{"dry_run": false}"#);
    written_whole(&lib, &before, "Grid fixes into");
}

#[test]
fn an_undo_ends_before_quit() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let before = std::fs::read(&lib.nml).unwrap();
    let web = lib.web();
    approve_grid(&web, &track(&lib));
    let (code, j) = web.post("/api/grid/write", r#"{"dry_run": false}"#);
    assert_eq!(code, 200, "{}", store::pyjson::dumps(&j));
    drop(web);
    assert!(std::fs::read(&lib.nml).unwrap() != before);
    quit_during(&lib, "/api/grid/undo", "{}");
    assert!(std::fs::read(&lib.nml).unwrap() == before, "the undo was cut off");
}
