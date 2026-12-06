//! The Colours tab's keep-always list: Forget takes exactly one track off it (tests/test_colour_kept.py ported,
//! docs/RUST-tests.md), and names its tracks by title and artist (docs/UX.md L4). The Tracks tab's Set colour (A5).

mod common;
use common::*;

/// Marks `paths` on the page: a colour's name picks it, null takes a mark back.
fn mark(web: &Web, paths: &[&std::path::Path], action: Json) -> (u16, Json) {
    let paths = Json::List(paths.iter().map(|p| Json::Str(p.to_str().unwrap().into())).collect());
    web.post("/api/colours/mark", &body(vec![("paths", paths), ("action", action)]))
}

/// The colour picked for a track and not written yet, as the Tracks tab's list has it.
fn picked(web: &Web, path: &std::path::Path) -> Option<String> {
    list(at(&web.get("/api/tracks?lib=native"), "tracks")).iter().find(|t| str_of(at(t, "path")) == path.to_str().unwrap())
        .and_then(|t| get(t, "colour_set")).map(|c| str_of(c).to_string())
}

/// Set colour on the Tracks tab, with no colour model: marked, previewed, written with the marks, undone.
#[test]
fn colours_picked_on_the_tracks_tab() {
    if traktor_running() {
        return;
    }
    let lib = library();
    lib.scan();
    let web = lib.web();
    let (a, b) = (&lib.files[0], &lib.files[1]);
    let colour = |f: &std::path::Path| attr(info_of(&entries(&lib.nml), f), "COLOR").map(str::to_string).filter(|c| c != "0");
    let red = || Json::Str("Red".into());
    let (st, r) = mark(&web, &[a, b], red());
    assert_eq!((st, int(at(&r, "set")), int(at(&r, "already"))), (200, 2, 0));
    assert_eq!((picked(&web, a).as_deref(), picked(&web, b).as_deref()), (Some("Red"), Some("Red")));
    assert_eq!(mark(&web, &[b], Json::Null).0, 200);
    assert_eq!(picked(&web, b), None);
    assert_eq!(colour(a), None); // nothing written yet

    let j = job(&web, "colors_write_marked", Json::Object(vec![]), true);
    assert!(at(at(at(&j, "result"), "traktor"), "changes") == &Json::List(vec![Json::Str(format!("{}: (none) → Red", a.file_name().unwrap().to_str().unwrap()))]),
            "{}", store::pyjson::dumps(&j));
    assert_eq!((colour(a), picked(&web, a).as_deref()), (None, Some("Red"))); // a preview keeps the mark
    let j = job(&web, "colors_write_marked", Json::Object(vec![]), false);
    assert!(at(at(&j, "result"), "changed").truthy(), "{}", store::pyjson::dumps(&j));
    assert_eq!((colour(a).as_deref(), colour(b), picked(&web, a)), (Some("1"), None, None));

    // it has that colour now: nothing to write; another one goes from Red
    let (_, r) = mark(&web, &[a], red());
    assert_eq!((int(at(&r, "set")), int(at(&r, "already")), picked(&web, a)), (0, 1, None));
    mark(&web, &[a], Json::Str("Blue".into()));
    assert_eq!(picked(&web, a).as_deref(), Some("Blue"));
    // the last write undone: the colour isn't the one it was picked over, so the pick is gone
    job(&web, "traktor_undo", Json::Object(vec![]), false);
    assert_eq!((colour(a), picked(&web, a)), (None, None));
    let j = job(&web, "colors_write_marked", Json::Object(vec![]), false);
    assert_eq!((colour(a), at(at(&j, "result"), "changed").truthy()), (None, false), "{}", store::pyjson::dumps(&j));

    let (st, r) = mark(&web, &[std::path::Path::new("/nowhere.flac")], red());
    assert!(st >= 400, "{}", store::pyjson::dumps(&r));
    assert!(mark(&web, &[a], Json::Str("Pink".into())).0 >= 400);
}

/// The same into Rekordbox, over no colour and over one.
#[test]
fn colours_picked_go_to_rekordbox() {
    if rekordbox_running() {
        return;
    }
    let lib = library();
    let db = lib.master_db(&[(1, 2)], None, &[]);
    lib.choose_rekordbox(&db);
    lib.scan();
    let web = lib.web();
    let colours = || rb_query(&db, "SELECT ColorID FROM djmdContent ORDER BY CAST(ID AS INTEGER) LIMIT 3").into_iter().map(|mut r| r.remove(0)).collect::<Vec<_>>();
    let was = colours();
    assert_eq!(mark(&web, &[&lib.files[0], &lib.files[1]], Json::Str("Blue".into())).0, 200);
    let j = job(&web, "colors_write_marked", Json::Object(vec![]), false);
    let now = colours();
    assert!(now[0] == now[1] && now[0] != was[0] && now[1] != was[1] && now[2] == was[2], "{was:?} {now:?} {}", store::pyjson::dumps(&j));
    assert_eq!(picked(&web, &lib.files[0]), None);
}

#[test]
fn forget_takes_only_that_track_off() {
    let lib = library();
    for name in ["Song.flac", "Song.flac remix.flac"] { // the second's path contains the first's
        write_flac(&lib.music.join("Kept").join(name), 330.0, 3.0);
    }
    lib.scan();
    let mut kept: Vec<String> = lib.db().prepare("SELECT path FROM tracks WHERE path LIKE '%Kept%' ORDER BY path").unwrap()
        .query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(kept.len(), 2);
    let (a, b) = (kept.remove(0), kept.remove(0));
    assert!(b.contains(&a));
    rusqlite::Connection::open(lib.data.join("collection.db")).unwrap().execute("UPDATE tracks SET artist = 'Kalo Vane', title = 'Night Drive' WHERE path = ?1", [&b]).unwrap();
    let web = lib.web();
    let paths = |v: &[&str]| Json::List(v.iter().map(|p| Json::Str(p.to_string())).collect());
    let (st, r) = web.post("/api/hold", &body(vec![("paths", paths(&[&a, &b])), ("kind", Json::Str("colour".into())),
                                                   ("on", Json::Bool(true))]));
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&r));
    let (st, out) = web.post("/api/colours/forget", &body(vec![("paths", paths(&[&a]))]));
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&out));
    let names = |j: &Json, k: &str, f: &dyn Fn(&Json) -> String| list(at(j, k)).iter().map(f).collect::<Vec<_>>();
    assert_eq!(names(&out, "forgotten", &|x| str_of(x).to_string()), ["Song.flac"]);
    assert_eq!(names(&out, "always_kept", &|x| str_of(at(x, "path")).to_string()), [b.clone()]);
    let now = web.get("/api/colours/kept");
    assert_eq!(names(&now, "always_kept", &|x| str_of(at(x, "path")).to_string()), [b.clone()]);
    for j in [&out, &now] { // the page shows the name, the file on hover
        let row = &list(at(j, "always_kept"))[0];
        assert_eq!((str_of(at(row, "title")), str_of(at(row, "artist")), str_of(at(row, "file"))), ("Night Drive", "Kalo Vane", "Song.flac remix.flac"));
    }
}
