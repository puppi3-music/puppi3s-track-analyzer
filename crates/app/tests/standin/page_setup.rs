//! The Setup tab: choosing where Traktor's collection is (pasted, picked or automatic; checked; only from this page)
//! and the page's install and undo-anyway buttons (tests/test_collection_choice.py and test_tools.py's page tests
//! ported, docs/RUST-tests.md).

use crate::common;
use common::*;

const NML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no" ?><NML VERSION="20"><COLLECTION ENTRIES="0"></COLLECTION></NML>"#;

fn traktor_folder(root: &std::path::Path, version: &str) -> std::path::PathBuf {
    let d = root.join("Native Instruments").join(format!("Traktor {version}"));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("collection.nml"), NML).unwrap();
    d
}

fn choose(web: &Web, b: Vec<(&str, Json)>) -> (u16, Json) {
    web.post("/api/traktor/collection", &body(b))
}

fn path_body(p: &str) -> Vec<(&'static str, Json)> {
    vec![("path", Json::Str(p.into()))]
}

/// The collection chosen in settings.json, if any.
fn chosen(lib: &Lib) -> Option<String> {
    let t = std::fs::read_to_string(lib.data.join("settings.json")).unwrap_or_else(|_| "{}".into());
    match get(&store::pyjson::loads(&t).unwrap(), "traktor_collection") {
        Some(Json::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

fn real(p: &std::path::Path) -> String {
    library::pathpy::canonical(p).unwrap().display().to_string()
}

#[test]
fn pasted_path_is_used_everywhere() {
    let lib = library();
    let web = lib.web();
    let d = traktor_folder(&lib.tmp.0.join("Elsewhere"), "4.5.0");
    let nml = d.join("collection.nml");
    let (st, r) = choose(&web, path_body(&format!("\"{}\"", nml.display()))); // Explorer's Copy as path adds the quotes
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&r));
    assert_eq!(chosen(&lib).as_deref(), Some(real(&nml).as_str()));
    // the page's checks and the CLI read it
    assert_eq!(str_of(at(at(&web.get("/api/setup"), "traktor"), "collection")), real(&nml));
    std::fs::remove_file(&nml).unwrap();
    let r = lib.run(&["traktor", "--dry-run"]);
    assert!(r.err.contains("isn't there any more"), "{}", r.both());
    std::fs::write(&nml, NML).unwrap();
    assert_eq!(choose(&web, path_body(&d.display().to_string())).0, 200); // the Traktor folder itself is fine too
    let (st, r) = choose(&web, vec![("auto", Json::Bool(true))]);
    assert_eq!(st, 200);
    assert_eq!(str_of(at(&r, "collection")), real(&lib.nml)); // the one found by itself
    assert_eq!(chosen(&lib), None);
}

/// A text setting in settings.json, if set.
fn setting(lib: &Lib, key: &str) -> Option<String> {
    let t = std::fs::read_to_string(lib.data.join("settings.json")).unwrap_or_else(|_| "{}".into());
    match get(&store::pyjson::loads(&t).unwrap(), key) {
        Some(Json::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

/// Traktor makes a new folder when it updates: the collection found automatically moves to it, and /api/setup says so
/// (the page's notice under the header) until its × is clicked. A choice made on the Setup tab counts as seen.
#[test]
fn a_new_traktor_folder_is_said_until_closed() {
    let lib = library();
    let web = lib.web();
    let tk = |k: &str| at(at(&web.get("/api/setup"), "traktor"), k).clone();
    let seen = || setting(&lib, "traktor_collection_seen");
    let folder = |version: &str| {
        let d = lib.nml.parent().unwrap().with_file_name(format!("Traktor {version}"));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::copy(&lib.nml, d.join("collection.nml")).unwrap();
    };
    assert_eq!((tk("folder_note"), tk("folders")), (Json::Null, Json::Int(1))); // the only folder: remembered, not said
    let old = str_of(&tk("collection")).to_string();
    assert_eq!(seen(), Some(old.clone()));

    folder("4.10.0"); // Traktor updated; the page's server is still running
    let (note, new) = (tk("folder_note"), str_of(&tk("collection")).to_string());
    assert!(new.contains("Traktor 4.10.0"), "{new}");
    assert_eq!((str_of(at(&note, "kind")), at(&note, "newer"), str_of(at(&note, "from")), str_of(at(&note, "to"))),
               ("moved", &Json::Bool(true), old.as_str(), new.as_str()), "{}", store::pyjson::dumps(&note));
    assert_eq!((str_of(at(&note, "from_folder")), str_of(at(&note, "to_folder")), tk("folders")), ("Traktor 4.4.2", "Traktor 4.10.0", Json::Int(2)));
    assert_eq!(seen(), Some(old.clone())); // reading it doesn't close it
    // whether the earlier changes' undo came along: no backups, one left in the old folder, then copied as Traktor does
    assert_eq!(at(&note, "undo"), &Json::Null);
    let backup = lib.nml.with_file_name("collection.nml.before-track-analyzer-20261201-120000");
    std::fs::copy(&lib.nml, &backup).unwrap();
    let note = tk("folder_note");
    assert_eq!((str_of(at(&note, "undo")), at(&note, "left")), ("left", &Json::Int(1)), "{}", store::pyjson::dumps(&note));
    std::fs::copy(&backup, std::path::Path::new(&new).with_file_name(backup.file_name().unwrap())).unwrap();
    let note = tk("folder_note");
    assert_eq!((str_of(at(&note, "undo")), at(&note, "left")), ("kept", &Json::Int(0)), "{}", store::pyjson::dumps(&note));

    let (st, r) = choose(&web, vec![("seen", Json::Bool(true))]); // its ×
    assert_eq!((st, at(&r, "seen")), (200, &Json::Bool(true)));
    assert_eq!(tk("folder_note"), Json::Null);
    assert_eq!((seen(), chosen(&lib)), (Some(new), None)); // seen, not chosen: Traktor's next folder is followed too

    // chosen here, the Setup step offers a newer one instead; back on automatic that's known, so nothing is said
    assert_eq!(choose(&web, path_body(&old)).0, 200);
    folder("4.11.0");
    assert_eq!(tk("folder_note"), Json::Null);
    assert!(str_of(&tk("newer")).contains("Traktor 4.11.0"));
    assert_eq!(choose(&web, vec![("auto", Json::Bool(true))]).0, 200);
    assert_eq!(tk("folder_note"), Json::Null);
    assert!(seen().is_some_and(|s| s.contains("Traktor 4.11.0")) && str_of(&tk("collection")).contains("Traktor 4.11.0"));
}

#[test]
fn wrong_files_are_refused() {
    let lib = library();
    let web = lib.web();
    let root = lib.tmp.0.join("w");
    let d = traktor_folder(&root, "4.5.0");
    std::fs::create_dir_all(d.join("History")).unwrap();
    let history = d.join("History").join("history_2026y11m02d_20h00m00s.nml");
    std::fs::write(&history, NML).unwrap();
    std::fs::write(root.join("collection.nml"), "not traktor").unwrap();
    for bad in [history, root.join("collection.nml"), root.join("nope.nml"), "".into()] {
        let (st, r) = choose(&web, path_body(&bad.display().to_string()));
        assert_eq!(st, 400, "{bad:?}: {}", store::pyjson::dumps(&r));
        assert!(at(&r, "error").truthy());
    }
    assert_eq!(chosen(&lib), None);
}

#[test]
fn only_this_page_may_choose() {
    let lib = library();
    let web = lib.web();
    let d = traktor_folder(&lib.tmp.0, "4.5.0");
    let b = body(path_body(&d.display().to_string()));
    let (st, _) = web.request_from("http://evil.example", "POST", "/api/traktor/collection", Some(&b));
    assert_eq!(st, 403);
    assert_eq!(chosen(&lib), None);
}

#[test]
fn chosen_collection_gone_says_so() {
    let lib = library();
    let web = lib.web();
    let d = traktor_folder(&lib.tmp.0, "4.5.0");
    assert_eq!(choose(&web, path_body(&d.display().to_string())).0, 200);
    std::fs::remove_file(d.join("collection.nml")).unwrap();
    let r = lib.run(&["traktor", "--dry-run"]);
    assert_ne!(r.code, 0);
    assert!(r.err.contains("isn't there any more"), "{}", r.both());
    lib.scan(); // --nml still wins
}

/// Browse…: the file dialog (osascript on a Mac, zenity on Linux) stood in for by a script on the page's PATH that
/// answers what `answer` holds, or is cancelled when there's no such file.
#[cfg(unix)]
#[test]
fn cancelled_dialog_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let lib = library();
    let bin = lib.tmp.0.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let answer = lib.tmp.0.join("answer");
    for name in ["osascript", "zenity"] {
        std::fs::write(bin.join(name), format!("#!/bin/sh\ncat '{}' 2>/dev/null || exit 1\n", answer.display())).unwrap();
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::ffi::OsString::from(format!("{}:/usr/bin:/bin", bin.display()));
    let web = lib.web_with(&[], &[("PATH", &path)]);
    let (st, r) = choose(&web, vec![("browse", Json::Bool(true))]);
    assert_eq!((st, store::pyjson::dumps(&r)), (200, r#"{"cancelled": true}"#.to_string()));
    assert_eq!(chosen(&lib), None);
    let d = traktor_folder(&lib.tmp.0, "4.5.0");
    std::fs::write(&answer, format!("{}\n", d.join("collection.nml").display())).unwrap();
    let (st, r) = choose(&web, vec![("browse", Json::Bool(true))]);
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&r));
    assert_eq!(str_of(at(&r, "collection")), real(&d.join("collection.nml")));
}

/// The Setup tab draws the install button from setup's `install`, not from whether Homebrew is there; Undo anyway
/// sends force: true (the job's command: page_sync.rs).
#[test]
fn page_buttons() {
    let lib = library();
    let web = lib.web();
    let (st, page) = web.request("GET", "/", None);
    assert_eq!(st, 200);
    assert!(page.contains("st.install[name] ? jb(`su-install-${name}`, st.install[name])"));
    assert!(page.contains(r#"go("install", { tool: "rubberband" })"#));
    assert!(page.contains("write(act, { ...opts, force: true })"));
    let setup = web.get("/api/setup");
    assert!(matches!(get(at(&setup, "install"), "rubberband"), Some(Json::Str(_) | Json::Null)));
}

/// The notice about new music: the tracks in Traktor's collection never scanned, named.
#[test]
fn tracks_not_scanned_are_named() {
    let lib = library();
    let web = lib.web();
    let left = |web: &Web| {
        let d = web.get("/api/setup");
        let sc = at(&d, "scan");
        let names = list(at(sc, "app_not_scanned_names")).iter().map(|n| str_of(n).to_string()).collect::<Vec<_>>();
        (int(at(sc, "app_not_scanned")), names)
    };
    let (n, names) = left(&web);
    assert!(n > 0 && names.len() == (n as usize).min(5), "{n} {names:?}");
    assert!(names.iter().all(|f| !f.contains(['/', '\\'])), "{names:?}");
    lib.scan();
    assert_eq!(left(&web), (0, vec![]));
}

/// The other way: files a folder's scan found that Traktor's collection doesn't have (writes leave them out), named.
#[test]
fn scanned_files_not_in_the_dj_app_are_named() {
    let lib = library();
    let web = lib.web();
    let extra = |web: &Web| {
        let d = web.get("/api/setup");
        let sc = at(&d, "scan");
        let names = list(at(sc, "scanned_not_in_app_names")).iter().map(|n| str_of(n).to_string()).collect::<Vec<_>>();
        (int(at(sc, "scanned_not_in_app")), names)
    };
    lib.scan();
    assert_eq!(extra(&web), (0, vec![]));
    write_flac(&lib.music.join("Only Here.flac"), 330.0, 3.0);
    lib.scan();
    assert_eq!(extra(&web), (1, vec!["Only Here.flac".to_string()]));
}

/// The notice about tracks without a colour: the ones in Traktor that have none there and one suggested here, until one
/// is picked or their colour is held.
#[test]
fn tracks_waiting_for_a_colour_are_counted() {
    let lib = library();
    lib.scan();
    let web = lib.web();
    let count = || int(at(at(&web.get("/api/setup"), "scan"), "uncoloured"));
    let bare: Vec<String> = {
        let d = web.get("/api/tracks");
        list(at(&d, "tracks")).iter().filter(|t| str_of(at(t, "type")) == "track" && !get(t, "traktor_color").is_some_and(Json::truthy)
            && get(t, "color").is_some_and(Json::truthy)).map(|t| str_of(at(t, "path")).to_string()).collect()
    };
    assert!(bare.len() >= 2, "{bare:?}");
    assert_eq!(count(), bare.len() as i64);
    let one = |p: &str| Json::List(vec![Json::Str(p.into())]);
    let mark = |a: Json| web.post("/api/colours/mark", &body(vec![("paths", one(&bare[0])), ("action", a)])).0;
    assert_eq!(mark(Json::Str("Red".into())), 200);
    assert_eq!(count(), bare.len() as i64 - 1);
    assert_eq!(mark(Json::Null), 200);
    assert_eq!(count(), bare.len() as i64);
}

/// The next-step strip (docs/UX.md B1): hidden for good by its ×, done after a sync.
#[test]
fn next_step() {
    let lib = library();
    let web = lib.web();
    let step = |web: &Web, k: &str| at(at(&web.get("/api/setup"), "next_step"), k).clone();
    assert_eq!((step(&web, "hidden"), step(&web, "synced"), step(&web, "pace")), (Json::Bool(false), Json::Bool(false), Json::Null));
    assert_eq!(step(&web, "linux"), Json::Bool(cfg!(target_os = "linux")));
    let hide = |web: &Web, v: Json| web.post("/api/next-step", &body(vec![("hidden", v)])).0;
    assert_eq!(hide(&web, Json::Str("yes".into())), 400);
    assert_eq!(hide(&web, Json::Bool(true)), 200);
    drop(web);
    let web = lib.web(); // kept in settings.json, beside the others
    assert_eq!(step(&web, "hidden"), Json::Bool(true));
    assert_eq!(hide(&web, Json::Bool(false)), 200);
    assert_eq!(step(&web, "hidden"), Json::Bool(false));
    let b = body(vec![("hidden", Json::Bool(true))]);
    assert_eq!(web.request_from("http://evil.example", "POST", "/api/next-step", Some(&b)).0, 403);
    // a write to the DJ app before this version: the sync's record
    std::fs::write(lib.data.join("sync-last.json"), r#"{"app": "traktor", "steps": []}"#).unwrap();
    assert_eq!(step(&web, "synced"), Json::Bool(true));
    std::fs::remove_file(lib.data.join("sync-last.json")).unwrap();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    // a preview isn't a sync; one that ended well is, also after its undo took the record away
    job(&web, "sync", Json::Object(vec![]), true);
    assert_eq!(step(&web, "synced"), Json::Bool(false));
    let j = job(&web, "sync", Json::Object(vec![]), false);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    job(&web, "sync_undo", Json::Object(vec![]), false);
    assert_eq!(step(&web, "synced"), Json::Bool(true));
}

/// The Setup checks look at each track's file once and share the answer (library::ondisk); it's the disk's at each
/// call: a file that goes, or changes, between two calls is counted by the second. The debug log says one look, and
/// the page's other requests don't wait for it. (A collection on a network share: each look a round trip, 2026-12-23.)
#[test]
fn the_setup_checks_see_a_file_that_goes_or_changes_between_two_calls() {
    let lib = library();
    lib.scan();
    let web = lib.web_with(&[], &[("TRACK_ANALYZER_DEBUG", "1".as_ref()), ("TRACK_ANALYZER_SLOW_MS", "0".as_ref())]);
    let scan = || {
        let st = web.get("/api/setup");
        let n = |k: &str| match at(at(&st, "scan"), k) { Json::Int(n) => *n, x => panic!("{k}: {x:?}") };
        (n("traktor_tracks"), n("changed_since_scan"))
    };
    let (tracks, changed) = scan();
    assert!(tracks >= 2, "{tracks}");
    let on: Vec<&std::path::PathBuf> = lib.files.iter()
        .filter(|f| std::fs::read_to_string(&lib.nml).unwrap().contains(f.file_name().unwrap().to_str().unwrap())).collect();
    let mut b = std::fs::read(on[0]).unwrap();
    b.extend([0; 7]);
    std::fs::write(on[0], b).unwrap();
    assert_eq!(scan(), (tracks, changed + 1));
    std::fs::remove_file(on[1]).unwrap();
    assert_eq!(scan(), (tracks - 1, changed + 1));
    let log = web.wrote();
    assert!(log.contains(" tracks' files (the slowest "), "{log}");
}
