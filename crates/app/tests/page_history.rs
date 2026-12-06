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
