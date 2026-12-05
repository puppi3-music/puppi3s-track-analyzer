//! The Colours tab's keep-always list: Forget takes exactly one track off it (tests/test_colour_kept.py ported,
//! docs/RUST-tests.md), and names its tracks by title and artist (docs/UX.md L4).

mod common;
use common::*;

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
