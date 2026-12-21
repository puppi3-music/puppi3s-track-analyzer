//! Rekordbox stage 4: set and crate playlists, History for tracklists and the learned arc, the tempo view's swap
//! (tests/test_rekordbox_sets.py ported, docs/RUST-tests.md; key_camelot_folded_minor is a unit test in
//! library/rekordbox.rs).

use crate::common;
use common::*;
use rusqlite::types::Value;
use std::path::{Path, PathBuf};

const SETS: &str = "Sets (Track Analyzer)";
const CRATES: &str = "Crates (Track Analyzer)";

/// A scanned, tagged library and a master.db of `files` (the first coloured 2, Rekordbox's Orange), chosen. With
/// `by_hand`, colours Green, Blue, Violet and hype 3, 5, 7 edited in (scoring hype needs 20 tracks; a colour set by
/// hand is held, so the tempo view leaves it).
fn rb(lib: &Lib, files: &[PathBuf], by_hand: bool) -> PathBuf {
    lib.scan();
    lib.cli(&["tag", "--multi"]);
    for (f, (c, h)) in lib.files.iter().zip([("Green", "3"), ("Blue", "5"), ("Violet", "7")]).filter(|_| by_hand) {
        lib.cli(&["edit", f.to_str().unwrap(), "--colour", c, "--hype", h, "--no-traktor"]);
    }
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), files, &[(0, 2)], None, &[]);
    lib.choose_rekordbox(&db);
    db
}

/// {playlist name: (its folder's name, its tracks' paths in order)}.
fn playlists(db: &Path) -> Vec<(String, (Option<String>, Vec<String>))> {
    let lists = rb_query(db, "SELECT p.ID, p.Name, f.Name FROM djmdPlaylist p LEFT JOIN djmdPlaylist f ON f.ID = p.ParentID \
                              ORDER BY p.Seq");
    lists.into_iter().map(|r| {
        let songs = rb_query(db, &format!("SELECT c.FolderPath FROM djmdSongPlaylist s JOIN djmdContent c ON c.ID = s.ContentID \
                                           WHERE s.PlaylistID = '{}' ORDER BY s.TrackNo", r[0]));
        (r[1].clone(), ((!r[2].is_empty()).then(|| r[2].clone()), songs.into_iter().map(|s| from_rb(&s[0])).collect()))
    }).collect()
}

fn playlist(db: &Path, name: &str) -> Option<(Option<String>, Vec<String>)> {
    playlists(db).into_iter().find(|p| p.0 == name).map(|p| p.1)
}

fn paths(j: &Json) -> Vec<String> {
    list(j).iter().map(|t| str_of(at(t, "path")).to_string()).collect()
}

#[test]
fn set_playlist_write_replace_remove() {
    let lib = library();
    let db = rb(&lib, &lib.files[..2], true); // the third track isn't in Rekordbox
    let set = |more: &[&str]| {
        let mut a = vec!["set", "--tracks", "3", "--traktor", "--name", "Friday", "--json"];
        a.extend(more);
        lib.cli(&a).json()
    };
    let dry = set(&["--dry-run"]);
    let planned = paths(at(&dry, "tracks"));
    assert_eq!(planned.len(), 3, "{}", store::pyjson::dumps(&dry));
    let in_rb: Vec<String> = planned.iter().filter(|p| **p != lib.files[2].to_str().unwrap()).cloned().collect();
    let t = at(&dry, "traktor");
    assert_eq!(int(at(at(t, "playlists"), "Friday")), 2, "{}", store::pyjson::dumps(t));
    assert!(playlist(&db, "Friday").is_none());

    let out = set(&[]);
    let t = at(&out, "traktor");
    let show = store::pyjson::dumps(t);
    assert!(at(t, "backup").truthy(), "{show}");
    // the summary line's keys (as Traktor's result has them), and the undo mark is master.db as it is now on disk
    assert_eq!((str_of(at(t, "playlist")), int(at(t, "tracks"))), (format!("{SETS} / Friday").as_str(), 2), "{show}");
    let missing: Vec<&str> = list(at(t, "not_in_traktor")).iter().map(str_of).collect();
    assert_eq!(missing, ["Plain Track.flac"], "{show}"); // no title tag: the file's name
    let mark = std::fs::read_to_string(Path::new(str_of(at(t, "backup"))).join("written-sha1")).unwrap();
    assert_eq!(mark, library::write::sha1_file(&db).unwrap());
    assert_eq!(playlist(&db, "Friday"), Some((Some(SETS.to_string()), in_rb)));

    let one = lib.cli(&["set", "--tracks", "1", "--traktor", "--name", "Friday", "--json"]).json();
    let t = at(&one, "traktor");
    assert!(at(t, "replaced").truthy(), "{}", store::pyjson::dumps(t));
    let want: Vec<String> = paths(at(&one, "tracks")).into_iter().filter(|p| p != lib.files[2].to_str().unwrap()).collect();
    assert_eq!(playlist(&db, "Friday").unwrap().1, want);

    lib.cli(&["set", "--remove", "Friday"]);
    assert!(playlist(&db, "Friday").is_none() && playlist(&db, SETS).is_none()); // the empty folder goes too
    let r = lib.run(&["set", "--remove", "Friday"]);
    assert!(r.code != 0 && r.both().contains("No playlist"), "{}", r.both());
}

#[test]
fn crates() {
    let lib = library();
    let db = rb(&lib, &lib.files, true);
    let out = lib.cli(&["crates", "--traktor", "--warmup-max-hype", "10", "--json"]).json();
    let mut n = 0;
    for c in list(at(&out, "crates")) {
        let tracks = paths(at(c, "tracks"));
        if tracks.is_empty() {
            continue;
        }
        n += 1;
        assert_eq!(playlist(&db, str_of(at(c, "crate"))), Some((Some(CRATES.to_string()), tracks)));
    }
    assert!(n > 0, "no crate with tracks: {}", store::pyjson::dumps(&out));
}

/// A playlist "Warmers" in Rekordbox (in a folder of the user's own) with these tracks (djmdContent IDs).
fn add_playlist(db: &Path, ids: &[&str]) {
    let c = rb_open(db);
    rb_insert(&c, "djmdPlaylist", &[("ID", text("500")), ("Seq", Value::Integer(1)), ("Name", text("My lists")),
                                    ("Attribute", Value::Integer(1)), ("ParentID", text("root"))]);
    rb_insert(&c, "djmdPlaylist", &[("ID", text("501")), ("Seq", Value::Integer(1)), ("Name", text("Warmers")),
                                    ("Attribute", Value::Integer(0)), ("ParentID", text("500"))]);
    for (n, id) in ids.iter().enumerate() {
        rb_insert(&c, "djmdSongPlaylist", &[("ID", text(&format!("sp{n}"))), ("PlaylistID", text("501")),
                                            ("ContentID", text(id)), ("TrackNo", Value::Integer(n as i64 + 1))]);
    }
}

#[test]
fn playlist_filter_reads_rekordbox() {
    // set/crates --playlist with Rekordbox chosen read Rekordbox's playlists (they read Traktor's collection)
    let lib = library();
    let db = rb(&lib, &lib.files, true);
    add_playlist(&db, &["3", "1"]);
    std::fs::rename(&lib.nml, lib.nml.with_extension("away")).unwrap(); // reading Traktor's collection would fail
    let out = lib.cli(&["set", "--playlist", "warmers", "--tracks", "2", "--json"]).json();
    let mut got = paths(at(&out, "tracks"));
    got.sort();
    let mut want = vec![lib.files[0].to_str().unwrap().to_string(), lib.files[2].to_str().unwrap().to_string()];
    want.sort();
    assert_eq!(got, want);
    let r = lib.run(&["set", "--playlist", "nope"]);
    assert!(r.code != 0 && r.both().contains("No Rekordbox playlist called 'nope'"), "{}", r.both());
}

/// A History playlist "2026-11-01" with these plays: (djmdContent ID, created_at or None).
fn add_history(db: &Path, plays: &[(&str, Option<&str>)]) {
    let c = rb_open(db);
    rb_insert(&c, "djmdHistory", &[("ID", text("h1")), ("Name", text("2026-11-01")), ("Attribute", Value::Integer(0)),
                                   ("ParentID", text("root")), ("DateCreated", text("2026-11-01"))]);
    for (n, (id, at)) in plays.iter().enumerate() {
        rb_insert(&c, "djmdSongHistory", &[("ID", text(&format!("s{n}"))), ("HistoryID", text("h1")), ("ContentID", text(id)),
                                           ("TrackNo", Value::Integer(n as i64 + 1)),
                                           ("created_at", at.map_or(Value::Null, text))]);
    }
}

fn histories(db: &Path) -> Vec<(String, Vec<library::mixes::HPlay>)> {
    library::mixes::rb_histories(&library::rekordbox::history_rows(db).unwrap(), cfg!(windows)).unwrap()
}

const DAY_US: i64 = 86_400_000_000;

#[test]
fn history_plays() {
    let lib = library();
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &lib.files, &[], None, &[]);
    add_history(&db, &[("2", Some("2026-11-01 22:00:00.000")), ("1", Some("2026-11-01 22:05:00.000"))]);
    let h = histories(&db);
    assert_eq!(h.len(), 1);
    let [a, b] = &h[0].1[..] else { panic!("{} plays", h[0].1.len()) };
    assert_eq!((a.path.as_deref(), b.path.as_deref()), (lib.files[1].to_str(), lib.files[0].to_str()));
    assert_eq!(a.start.rem_euclid(DAY_US), 22 * 3600 * 1_000_000); // started 22:00, local time as stored
    assert!(a.seconds == 300.0 && b.seconds > 0.0);
}

/// The Tracks tab's Last played for Rekordbox: the newest History row of each track (it keeps no date on the track).
#[test]
fn last_played_from_history() {
    let lib = library();
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &lib.files, &[], None, &[]);
    add_history(&db, &[("1", Some("2026-11-01 22:00:00.000")), ("1", Some("2026-11-03 23:10:00.000")), ("2", None)]);
    let rows = library::rekordbox::meta_rows(&db).unwrap();
    let played = |f: &PathBuf| rows.iter().find(|r| r[0].1 == library::rekordbox::Val::Text(f.to_str().unwrap().into()))
        .and_then(|r| r.iter().find(|x| x.0 == "last_played")).map(|x| x.1.clone());
    assert_eq!(played(&lib.files[0]), Some(library::rekordbox::Val::Text("2026-11-03 23:10:00.000".into())));
    assert_eq!(played(&lib.files[1]), Some(library::rekordbox::Val::Null));
}

#[test]
fn history_play_before_a_row_without_a_time() {
    // a row without created_at gave the play before it 0 s, so it was never placed (docs/notes/bugs.md)
    let lib = library();
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &lib.files, &[], None, &[]);
    {
        let c = rb_open(&db);
        rb_insert(&c, "djmdKey", &[("ID", text("1")), ("ScaleName", text("8A")), ("Seq", Value::Integer(1))]);
        rb_insert(&c, "djmdKey", &[("ID", text("2")), ("ScaleName", text("Am")), ("Seq", Value::Integer(2))]);
        c.execute_batch("UPDATE djmdContent SET BPM = 12600, KeyID = ID WHERE ID IN ('1', '2')").unwrap();
    }
    add_history(&db, &[("1", Some("2026-11-01 22:00:00.000")), ("2", None), ("3", Some("2026-11-01 22:06:00.000"))]);
    let h = histories(&db);
    let [a, c] = &h[0].1[..] else { panic!("{} plays", h[0].1.len()) };
    assert_eq!((a.path.as_deref(), c.path.as_deref()), (lib.files[0].to_str(), lib.files[2].to_str()));
    assert!(a.seconds == 360.0 && c.seconds == 420.0, "{} {}", a.seconds, c.seconds);
    assert_eq!((a.key, a.bpm), (Some(("A", "minor")), Some(126.0)));
}

/// (Genre, ColorID, Commnt) of the first track in master.db.
fn first(db: &Path) -> Vec<String> {
    rb_query(db, "SELECT g.Name, c.ColorID, c.Commnt FROM djmdContent c LEFT JOIN djmdGenre g ON g.ID = c.GenreID \
                  WHERE c.ID = '1'").remove(0)
}

/// The 145 BPM view as test_rekordbox_sets gave it: the first track Techno, one colour warmer, hype 7; the others nothing
/// to change.
fn view_145(lib: &Lib) {
    lib.cli(&["tempo", "scan", "--bpm", "145", "--workers", "1"]);
    let c = open_db(lib.data.join("at-145").join("collection.db"));
    c.execute("UPDATE tracks SET genre = NULL, hype = NULL, color_position = 2.0, native_color_position = 2.0", []).unwrap();
    let n = c.execute("UPDATE tracks SET genre = 'Techno', genre_2 = NULL, genre_3 = NULL, hype = 7, color_position = 3.0 \
                       WHERE path = ?1", [lib.files[0].to_str().unwrap()]).unwrap();
    assert_eq!(n, 1);
}

/// The plain undo and tempo views: while one is loaded only a set or crates written over it can be undone; the view's own
/// load and switch back never are (undo put the view's values in again after `tempo native`, with no record of it), nor is
/// a set written over a view that's gone. Setup and Recent changes offer what the undo takes.
#[test]
fn undo_keeps_out_of_tempo_views() {
    let lib = library();
    let db = rb(&lib, &lib.files, false);
    view_145(&lib);
    let now = || std::fs::read(&db).unwrap();
    let load = || { lib.cli(&["tempo", "load", "--bpm", "145"]); };
    let native = || { lib.cli(&["tempo", "native"]); };
    let set = || { lib.cli(&["set", "--tempo", "145", "--tracks", "1", "--traktor", "--name", "At 145"]); };
    // [Setup's undo, Setup's undo of the sync, whether Recent changes has an undo of the newest backup]
    let offers = || {
        let web = lib.web();
        let (st, h) = (web.get("/api/setup"), web.get("/api/history"));
        [at(&st, "undo_backup").truthy(), at(&st, "sync_undo").truthy(), list(at(&h, "changes")).iter().any(|c| get(c, "undo").is_some())]
    };
    let refused = |args: &[&str], why: &str| {
        let was = now();
        for force in [&[][..], &["--force"]] {
            let r = lib.run(&[args, force].concat());
            assert!(r.code != 0 && r.both().contains(why), "{args:?} {force:?}: {}", r.both());
        }
        assert!(now() == was, "a refused undo changed master.db");
    };
    // the backups' stamps are whole seconds, and Recent changes makes one row of two in one
    let tick = || std::thread::sleep(std::time::Duration::from_millis(1100));

    let before = now();
    lib.cli(&["sync", "--only", "genres"]);
    assert_eq!(offers(), [true, true, true]);
    tick();
    load();
    let in_view = first(&db);
    assert_eq!(in_view[0], "Techno");
    assert_eq!(offers(), [false, false, false]);
    for a in [["traktor", "--undo"], ["sync", "--undo"]] {
        refused(&a, "145 BPM view is loaded in Rekordbox");
    }
    // a set over the view: taken out again, the view stays
    let loaded = now();
    tick();
    set();
    assert_eq!(offers(), [true, false, true]);
    lib.cli(&["traktor", "--undo"]);
    assert!(now() == loaded, "the view isn't as it was");
    assert_eq!(offers(), [false, false, false]);

    tick();
    native();
    let own = first(&db);
    assert_ne!(own, in_view);
    assert_eq!(offers()[1..], [false, false], "the last change is the switch back");
    // the backup undo finds now is the sync's, not the switch back's: master.db changed since
    for a in [["traktor", "--undo"], ["sync", "--undo"]] {
        let r = lib.run(&a);
        assert!(r.code != 0 && r.both().contains("changed since"), "{}", r.both());
    }
    assert_eq!(first(&db), own);
    lib.cli(&["traktor", "--undo", "--force"]);
    assert!(now() == before);

    // a set written over the view, which is switched back: its backup holds the view
    load();
    set();
    native();
    let own = first(&db);
    refused(&["traktor", "--undo"], "switched back since");
    assert_eq!(first(&db), own);
    assert!(!offers()[0]);
}

#[test]
fn tempo_view_swap_and_back() {
    let lib = library();
    let db = rb(&lib, &lib.files, false);
    view_145(&lib);
    let before = first(&db);
    assert_eq!(before[1..], ["2", "my note"]);
    let out = lib.cli(&["tempo", "load", "--bpm", "145"]).json();
    let show = store::pyjson::dumps(&out);
    assert_eq!((int(at(&out, "genres_set")), int(at(&out, "colours_moved")), int(at(&out, "hype_set"))), (1, 1, 1), "{show}");
    let now = first(&db);
    assert_eq!(now[0], "Techno");
    assert_ne!(now[1], "2");
    assert!(now[2].contains("Hype 07"), "{now:?}");
    // while the view is in master.db nothing else writes into it: only the page's one-track edit refused before (a
    // sync wrote over it and read the view's colours back as yours)
    let (loaded, backups) = (std::fs::read(&db).unwrap(), lib.rb_backups());
    let f0 = lib.files[0].to_str().unwrap();
    for a in [&["sync", "--only", "genres"][..], &["sync", "--copy", "--only", "genres"], &["edit", f0, "--genre", "House"]] {
        let r = lib.run(a);
        assert!(r.code != 0 && r.both().contains("145 BPM view is loaded in Rekordbox"), "{a:?}: {}", r.both());
    }
    assert!(std::fs::read(&db).unwrap() == loaded && lib.rb_backups() == backups, "{:?}", lib.rb_backups());
    // but for playlists: a set, and the sync's crates, which are the view's own; the other steps wait
    lib.cli(&["set", "--tempo", "145", "--tracks", "1", "--traktor", "--name", "At 145"]);
    assert_eq!(playlist(&db, "At 145"), Some((Some(SETS.to_string()), vec![f0.to_string()])));
    let out = lib.cli(&["sync", "--json"]).json();
    let steps = at(&out, "steps");
    assert!(str_of(at(at(steps, "genres"), "skipped")).contains("145 BPM view is loaded in Rekordbox"), "{}", store::pyjson::dumps(&out));
    assert!(at(at(steps, "crates"), "changed").truthy() && playlist(&db, "Warm-up @145").is_some() && playlist(&db, "Warm-up").is_none());
    assert_eq!(first(&db), now, "the view's values are as they were");
    lib.cli(&["sync", "--undo"]); // the crates'; the view stays
    assert!(playlist(&db, "Warm-up @145").is_none() && playlist(&db, "At 145").is_some() && first(&db) == now);
    lib.cli(&["crates", "--tempo", "145", "--traktor"]);
    lib.cli(&["crates", "--tempo", "145", "--remove"]);
    assert!(playlist(&db, "Warm-up @145").is_none());
    // the crates go with the view: a sync takes out another view's, and once switched back this one's; the normal ones
    // stay next to them as they are
    let c = open_db(lib.data.join("collection.db"));
    c.execute("UPDATE tracks SET hype = 9", []).unwrap();
    drop(c);
    lib.cli(&["crates", "--traktor"]);
    let normal = playlist(&db, "Peak").unwrap();
    lib.cli(&["sync"]);
    let id = rb_query(&db, "SELECT ID FROM djmdPlaylist WHERE Name = 'Peak @145'")[0][0].clone();
    rb_open(&db).execute("UPDATE djmdPlaylist SET Name = 'Peak @165' WHERE ID = ?1", [&id]).unwrap();
    lib.cli(&["sync"]);
    assert!(playlist(&db, "Peak @145").is_some() && playlist(&db, "Peak @165").is_none());
    assert_eq!(playlist(&db, "Peak").as_ref(), Some(&normal));
    let back = lib.cli(&["tempo", "native"]).json();
    assert_eq!((int(at(&back, "restored")), int(at(&back, "kept_your_changes"))), (3, 0), "{}", store::pyjson::dumps(&back));
    assert_eq!(first(&db), before);
    assert!(playlist(&db, "At 145").is_some() && playlist(&db, "Peak @145").is_some(), "switching leaves the crates to the next sync");
    lib.cli(&["sync"]);
    let names: Vec<String> = playlists(&db).into_iter().filter(|p| p.1.0.as_deref() == Some(CRATES)).map(|p| p.0).collect();
    assert_eq!(names, ["Warm-up", "Peak", "Closing"]);
    assert!(playlist(&db, "At 145").is_some(), "a set is yours to take out");
}

/// Straight from one tempo view to another in Rekordbox, as in Traktor: one write (one backup) whose preview is the real
/// change; `--previous` goes back; back to normal from there puts your own values back.
#[test]
fn tempo_view_switch() {
    let lib = library();
    let db = rb(&lib, &lib.files, false);
    let before = first(&db);
    view_145(&lib);
    lib.cli(&["tempo", "scan", "--bpm", "165", "--workers", "1"]);
    let c = open_db(lib.data.join("at-165").join("collection.db"));
    c.execute("UPDATE tracks SET genre = NULL, hype = NULL, color_position = 2.0, native_color_position = 2.0", []).unwrap();
    c.execute("UPDATE tracks SET genre = 'Hard Techno', genre_2 = NULL, genre_3 = NULL, hype = 9 WHERE path = ?1",
              [lib.files[0].to_str().unwrap()]).unwrap();
    drop(c);
    lib.cli(&["tempo", "load", "--bpm", "145"]);
    assert_eq!(first(&db)[0], "Techno");
    let (at145, n) = (std::fs::read(&db).unwrap(), lib.rb_backups().len());
    let prev = lib.cli(&["tempo", "load", "--bpm", "165", "--switch", "--dry-run"]).json();
    assert!(std::fs::read(&db).unwrap() == at145 && lib.rb_backups().len() == n, "a preview writes nothing");
    // the terminal's JSON leaves the preview's rows out (a job prints them); the counts and examples say it
    let shown = store::pyjson::dumps(&prev);
    assert!(at(&prev, "changed").truthy() && int(at(&prev, "restored")) == 3 && shown.contains("Hard Techno"), "{shown}");
    let out = lib.cli(&["tempo", "load", "--bpm", "165", "--switch"]).json();
    assert_eq!(str_of(at(&out, "switched")), "145 BPM view → 165 BPM view");
    let now = first(&db);
    assert!(now[0] == "Hard Techno" && now[2].contains("Hype 09"), "{now:?}");
    assert_eq!(lib.rb_backups().len(), n + 1, "one write");
    lib.cli(&["tempo", "load", "--bpm", "165", "--previous"]);
    assert_eq!(first(&db)[0], "Techno");
    let r = lib.run(&["tempo", "load", "--bpm", "165", "--previous"]);
    assert!(r.code != 0 && r.both().contains("wasn't switched to from another view"), "{}", r.both());
    lib.cli(&["tempo", "native"]);
    assert_eq!(first(&db), before);
}
