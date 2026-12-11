//! The Tracks tab (/api/tracks) on a tempo view (tests/test_view_missing.py ported, docs/RUST-tests.md).

mod common;
use common::*;

/// The note on a tempo view that's behind: tracks of the normal scan the view has no row for yet, counting only
/// those a view scan would add (a tempo to stretch from, the file there).
#[test]
fn view_missing_counts_what_a_view_scan_would_add() {
    let lib = library();
    lib.scan();
    let (in_view, no_bpm, traktor_bpm_only) = (&lib.files[0], &lib.files[1], &lib.files[2]);
    let new = lib.music.join("new.flac");
    std::fs::copy(in_view, &new).unwrap();
    let gone = lib.music.join("gone.flac");
    let c = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap();
    for (p, bpm) in [(&new, 128.0), (&gone, 125.0)] {
        c.execute("INSERT INTO tracks (path, type, bpm) VALUES (?1, 'track', ?2)", rusqlite::params![p.to_str().unwrap(), bpm])
            .unwrap();
    }
    // the view's scan skips a track with no tempo to stretch from; Traktor's own BPM is one
    c.execute("UPDATE tracks SET bpm = NULL, traktor_bpm = NULL WHERE path = ?1", [no_bpm.to_str().unwrap()]).unwrap();
    c.execute("UPDATE tracks SET bpm = NULL, traktor_bpm = 140 WHERE path = ?1", [traktor_bpm_only.to_str().unwrap()]).unwrap();
    drop(c);
    let view_db = lib.data.join("at-145").join("collection.db"); // the view, with no track yet
    std::fs::create_dir(view_db.parent().unwrap()).unwrap();
    std::fs::copy(lib.data.join("collection.db"), &view_db).unwrap();
    rusqlite::Connection::open(&view_db).unwrap().execute("DELETE FROM tracks", []).unwrap();

    let web = lib.web();
    let missing = || get(&web.get("/api/tracks?lib=at-145"), "view_missing").map(int);
    assert_eq!(missing(), Some(3)); // the view is empty: all but no_bpm and gone
    let view = rusqlite::Connection::open(&view_db).unwrap();
    view.execute("INSERT INTO tracks (path, type, bpm) VALUES (?1, 'track', 145)", [in_view.to_str().unwrap()]).unwrap();
    assert_eq!(missing(), Some(2)); // new and traktor_bpm_only
    for p in [&new, traktor_bpm_only] {
        view.execute("INSERT INTO tracks (path, type, bpm) VALUES (?1, 'track', 145)", [p.to_str().unwrap()]).unwrap();
    }
    assert_eq!(missing(), None); // none: no note
}

/// The Tempo view tab (/api/tempo/report): a colour you hold stays yours there too, and it says how many tracks of the
/// normal library the view hasn't got. A second scan takes the rows whose analysis isn't in the view's cache again
/// (the stand-in analysis saves none).
#[test]
fn tempo_report_and_a_scan_of_rows_without_analysis() {
    let lib = library();
    lib.scan();
    lib.cli(&["edit", lib.files[0].to_str().unwrap(), "--colour", "Green", "--no-traktor"]); // by hand: held
    let first = lib.cli(&["tempo", "scan", "--bpm", "145", "--workers", "1"]).both();
    assert!(first.contains("0 already analysed, 3 to go\n"), "{first}");
    let again = lib.cli(&["tempo", "scan", "--bpm", "145", "--workers", "1"]).both();
    assert!(again.contains("0 already analysed, 3 to go (3 because their saved analysis is missing or from an older version)"), "{again}");
    {
        let c = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap();
        c.execute("UPDATE tracks SET traktor_color = 'Green'", []).unwrap();
        c.execute("DELETE FROM color_keep WHERE path != ?1", [lib.files[0].to_str().unwrap()]).unwrap();
        let v = rusqlite::Connection::open(lib.data.join("at-145").join("collection.db")).unwrap();
        v.execute("UPDATE tracks SET color_position = 2.0, native_color_position = 4.0", []).unwrap();
        v.execute("DELETE FROM tracks WHERE path = ?1", [lib.files[2].to_str().unwrap()]).unwrap();
    }
    let web = lib.web();
    let r = web.get("/api/tempo/report?bpm=145");
    let show = store::pyjson::dumps(&r);
    assert_eq!((int(at(&r, "tracks")), int(at(&r, "view_missing"))), (2, 1), "{show}");
    assert_eq!((int(at(&r, "colour_changed")), int(at(&r, "colours_coloured_tracks"))), (1, 2), "{show}");
}

/// `tempo scan --all` (the step after an update): every view there is, each at its own tempo; none yet, it says so.
#[test]
fn tempo_scan_all_takes_every_view() {
    let lib = library();
    lib.scan();
    let none = lib.run(&["tempo", "scan", "--all"]);
    assert_eq!(none.code, 1);
    assert!(none.both().contains("No tempo view scanned yet. Run: dj-track-analyzer tempo scan --bpm 145"), "{}", none.both());
    for b in ["145", "135"] {
        lib.cli(&["tempo", "scan", "--bpm", b, "--workers", "1"]);
    }
    let all = lib.cli(&["tempo", "scan", "--all", "--workers", "1"]);
    let Json::List(views) = at(&all.json(), "views").clone() else { panic!("{}", all.both()) };
    let bpms: Vec<&Json> = views.iter().map(|v| at(v, "bpm")).collect();
    assert!(matches!(bpms[..], [Json::Float(a), Json::Float(b)] if (*a, *b) == (135.0, 145.0)), "{}", all.both());
    assert!(all.both().contains("Tempo view 2 of 2, every track stretched to 145 BPM"), "{}", all.both());
}
