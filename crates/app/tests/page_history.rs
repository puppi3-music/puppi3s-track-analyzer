//! Setup's Recent changes (/api/history, docs/UX.md B7) and a job's counter. The rows' own rules are unit tests in
//! src/webhistory.rs.

mod common;
use common::*;

fn scanned() -> Lib {
    let lib = library();
    lib.scan();
    lib.cli(&["tag", "--multi"]);
    let c = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap();
    c.execute("UPDATE tracks SET hype = 9", []).unwrap();
    lib
}

fn none() -> Json {
    Json::Object(vec![])
}

/// (label, undone, undo) of each row.
fn rows(web: &Web) -> Vec<(String, bool, Option<String>)> {
    list(at(&web.get("/api/history"), "changes")).iter()
        .map(|r| (str_of(at(r, "label")).to_string(), at(r, "undone").truthy(), get(r, "undo").map(|u| str_of(u).to_string()))).collect()
}

/// A sync with two writes is one row, its undo the sync's; undone, it says so and offers nothing.
#[test]
fn a_sync_is_one_change_until_its_undone() {
    let lib = scanned();
    let web = lib.web();
    assert_eq!(rows(&web), []);
    let j = job(&web, "sync", none(), true);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    assert_eq!(rows(&web), [], "a preview isn't a change");
    let j = job(&web, "sync", none(), false);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    let label = "Sync everything into Traktor".to_string();
    assert_eq!(rows(&web), [(label.clone(), false, Some("sync_undo".into()))]);
    assert!(!str_of(at(&list(at(&web.get("/api/history"), "changes"))[0], "size")).is_empty());
    let j = job(&web, "sync_undo", none(), false);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    assert_eq!(rows(&web), [(label, true, None)]);
}

/// A write from the terminal is known by its backup. Only the newest change has an undo.
#[test]
fn a_write_from_the_terminal_is_listed() {
    let lib = scanned();
    lib.cli(&["traktor"]);
    let web = lib.web();
    let terminal = "A change to Traktor".to_string();
    assert_eq!(rows(&web), [(terminal.clone(), false, Some("traktor_undo".into()))]);
    std::thread::sleep(std::time::Duration::from_millis(1100)); // the stamps are whole seconds
    let j = job(&web, "untag", none(), false);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    let r = rows(&web);
    assert_eq!(r[1], (terminal, false, None), "{r:?}");
    assert_eq!(r[0].2, None, "{r:?}"); // tags put back: nothing takes that back
}

/// The row's undo names its backup: after another write since the list was drawn (here the terminal's) it refuses, also
/// with --force, instead of putting that one back.
#[test]
fn an_undo_from_an_old_list_leaves_a_later_write_alone() {
    let lib = scanned();
    lib.cli(&["traktor"]);
    let web = lib.web();
    let newest = || list(at(&web.get("/api/history"), "changes"))[0].clone();
    let (old, nml) = (newest(), || std::fs::read(&lib.nml).unwrap());
    assert_eq!(str_of(at(&old, "undo")), "traktor_undo");
    let start = |row: &Json, force: bool| {
        let o = Json::Object(vec![("backup".into(), at(row, "backup").clone()), ("force".into(), Json::Bool(force))]);
        web.post("/api/jobs/start", &body(vec![("action", Json::Str("traktor_undo".into())), ("options", o)]))
    };
    std::thread::sleep(std::time::Duration::from_millis(1100)); // the stamps are whole seconds
    lib.cli(&["edit", &lib.files[0].display().to_string(), "--colour", "Violet"]);
    let after = nml();
    for force in [false, true] {
        let (st, r) = start(&old, force);
        assert!(st == 409 && store::pyjson::dumps(&r).contains("written again since"), "{st} {}", store::pyjson::dumps(&r));
    }
    for url in ["/api/cues/undo", "/api/grid/undo"] {
        let (st, r) = web.post(url, &body(vec![("backup", at(&old, "backup").clone())]));
        assert!(st != 200 && store::pyjson::dumps(&r).contains("written again since"), "{url} {st} {}", store::pyjson::dumps(&r));
    }
    assert!(nml() == after, "a refused undo changed the collection");
    let now = newest();
    assert_ne!(at(&now, "backup"), at(&old, "backup"));
    let j = job(&web, "traktor_undo", Json::Object(vec![("backup".into(), at(&now, "backup").clone())]), false);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    assert!(nml() != after);
    assert_eq!(at(&newest(), "undone"), &Json::Bool(true));
}

/// The Undo after a write, and Setup's "Undo the last change": the backup a write reports (a colour write's inside
/// `traktor`) is the path /api/setup's `undo_backup` gives, spelled as the undo's check has it, in both DJ apps. Each
/// write takes its own back, and refuses once there's a later one.
#[test]
fn a_write_and_setup_name_the_backup_the_undo_takes() {
    for rb in [false, true] {
        let lib = scanned(); // first: its lock keeps the tests' stand-in DJ apps away
        if if rb { rekordbox_running() } else { traktor_running() } {
            continue;
        }
        let file = if rb {
            let db = lib.master_db(&[], None, &[]);
            lib.choose_rekordbox(&db);
            db
        } else { lib.nml.clone() };
        let web = lib.web();
        let now = || std::fs::read(&file).unwrap();
        let setup = |k: &str| at(&web.get("/api/setup"), k).clone();
        assert_eq!((setup("undo_backup"), setup("traktor_backup")), (Json::Null, Json::Null));
        let write = |action: &str| {
            let j = job(&web, action, none(), false);
            assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
            assert_eq!(str_of(at(&j, "undo")), "traktor_undo");
            at(&j, "result").clone()
        };
        let undo = |b: &str| web.post("/api/jobs/start", &body(vec![("action", Json::Str("traktor_undo".into())),
            ("options", Json::Object(vec![("backup".into(), Json::Str(b.into()))]))]));
        let names_it = |b: &str| {
            assert_eq!(str_of(&setup("undo_backup")), b);
            assert_eq!(str_of(&setup("traktor_backup")), std::path::Path::new(b).file_name().unwrap().to_str().unwrap());
        };

        let start = now();
        let first = str_of(at(&write("traktor"), "backup")).to_string();
        names_it(&first);
        let between = now();
        let (st, r) = web.post("/api/colours/mark", &body(vec![("action", Json::Str("Red".into())),
            ("paths", Json::List(vec![Json::Str(lib.files[0].to_str().unwrap().into())]))]));
        assert_eq!(st, 200, "{}", store::pyjson::dumps(&r));
        let r = write("colors_write_marked");
        assert!(get(&r, "backup").is_none(), "{}", store::pyjson::dumps(&r));
        let second = str_of(at(at(&r, "traktor"), "backup")).to_string();
        names_it(&second);
        assert_ne!(first, second);

        let after = now();
        let (st, r) = undo(&first);
        assert!(st == 409 && store::pyjson::dumps(&r).contains("written again since"), "{st} {}", store::pyjson::dumps(&r));
        // a bare name is no path: what Setup shows isn't what it sends
        assert_eq!(undo(str_of(&setup("traktor_backup"))).0, 409);
        assert!(now() == after, "a refused undo changed the library");
        for (b, was) in [(&second, &between), (&first, &start)] {
            let j = job(&web, "traktor_undo", Json::Object(vec![("backup".into(), Json::Str(b.clone()))]), false);
            assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
            assert!(now() == *was, "{b} not put back (Rekordbox: {rb})");
        }
        assert_eq!(setup("undo_backup"), Json::Null);
        if !rb {
            // several in one second: the 10th is newer than the 2nd, for Setup as for the undo
            for n in ["-2", "-10"] {
                std::fs::write(format!("{first}{n}"), &start).unwrap();
            }
            names_it(&format!("{first}-10"));
        }
    }
}

/// A track edited by hand: one that reached Traktor is listed, with what to send to take it back.
#[test]
fn an_edit_by_hand_is_listed_and_taken_back() {
    let lib = scanned();
    let web = lib.web();
    let path = &lib.files[0];
    let edit = body(vec![("path", Json::Str(path.display().to_string())), ("changes", Json::Object(vec![("colour".into(), Json::Str("Violet".into()))]))]);
    let (st, r) = web.post("/api/track/edit", &edit);
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&r));
    let d = web.get("/api/history");
    let row = &list(at(&d, "changes"))[0];
    assert!(str_of(at(row, "label")).ends_with(", edited by hand"));
    assert_eq!(str_of(at(row, "undo")), "edit");
    let Json::Object(mut back) = at(row, "edit").clone() else { panic!() };
    back.push(("undo".into(), Json::Bool(true)));
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let (st, r) = web.post("/api/track/edit", &store::pyjson::dumps(&Json::Object(back)));
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&r));
    let r = rows(&web);
    assert_eq!((r.len(), r[0].1, r[0].2.clone()), (1, true, None), "{r:?}");
}

/// A hand-edited or broken history.json never breaks the list.
#[test]
fn a_broken_history_file_is_an_empty_one() {
    let lib = library();
    let web = lib.web();
    for t in ["{", "{}", "[1, {}, {\"at\": \"x\", \"label\": \"y\"}]"] {
        std::fs::write(lib.data.join("history.json"), t).unwrap();
        assert_eq!(rows(&web), [], "{t}");
    }
}

/// A job's counter as numbers: done and total stay, the time left goes when it ends.
#[test]
fn a_job_counts_in_numbers() {
    let lib = library();
    let web = lib.web();
    let music = Json::List(vec![Json::Str(lib.music.display().to_string())]);
    let j = job(&web, "scan", Json::Object(vec![("folders".into(), music)]), false);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    assert!(int(at(&j, "total")) > 0);
    assert_eq!(int(at(&j, "done")), int(at(&j, "total")));
    assert!(matches!(at(&j, "eta_s"), Json::Null));
    assert!(list(at(&j, "lines")).iter().all(|l| !str_of(l).contains("TRACK-ANALYZER")), "the marks stay out of the log");
}
