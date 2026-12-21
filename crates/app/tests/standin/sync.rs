//! `sync` (all writers in one go) and `sync --copy` into a made-up collection.nml and master.db: a preview writes
//! nothing, a sync writes, one undo puts the library back byte for byte (tests/test_sync.py ported,
//! docs/RUST-tests.md; text_tells_a_step_that_ran_from_a_skipped_one is a unit test in library/plans.rs,
//! rekordbox_backups_in_time_order one in library/rbwrite.rs).
//!
//! pytest gave every track a fixed hype score so the sync made two writes; three tracks are too few to score (20),
//! so here hype is set in collection.db, which the crates step reads: the second write is the crates step's.

use crate::common;
use common::*;
use rusqlite::types::Value;
use std::path::{Path, PathBuf};

/// The made-up library scanned and tagged, hype 9 on every track (a "Peak" crate for the crates step).
fn scanned() -> Lib {
    let lib = library();
    lib.scan();
    lib.cli(&["tag", "--multi"]);
    let c = open_db(lib.data.join("collection.db"));
    c.execute("UPDATE tracks SET hype = 9", []).unwrap();
    lib
}

fn sync(lib: &Lib, more: &[&str]) -> Json {
    let mut a = vec!["sync", "--json"];
    a.extend(more);
    lib.cli(&a).json()
}

fn step<'a>(j: &'a Json, s: &str) -> &'a Json {
    at(at(j, "steps"), s)
}

fn skipped(j: &Json, s: &str) -> String {
    match get(step(j, s), "skipped") {
        Some(Json::Str(m)) => m.clone(),
        _ => panic!("{s} not skipped: {}", store::pyjson::dumps(step(j, s))),
    }
}

/// The steps that wrote (made a backup), in order.
fn written(j: &Json) -> Vec<String> {
    match at(j, "steps") {
        Json::Object(o) => o.iter().filter(|(_, r)| get(r, "backup").is_some_and(Json::truthy)).map(|(k, _)| k.clone()).collect(),
        _ => panic!(),
    }
}

fn undone(j: &Json) -> Vec<String> {
    list(at(j, "undone")).iter().map(|s| str_of(s).to_string()).collect()
}

fn n(j: &Json, k: &str) -> i64 {
    int(at(j, k))
}

/// sync.run(dry_run=True), sync.run(), sync.undo() on the library at `path` (collection.nml or master.db).
fn check(lib: &Lib, path: &Path) -> Json {
    let before = std::fs::read(path).unwrap();
    let prev = sync(lib, &["--dry-run"]);
    assert!(at(&prev, "dry_run").truthy() && at(step(&prev, "genres"), "changed").truthy(), "{}", store::pyjson::dumps(&prev));
    skipped(&prev, "cues"); // nothing approved
    assert!(std::fs::read(path).unwrap() == before && get(&prev, "undo").is_none());

    let out = sync(lib, &[]);
    assert!(at(&out, "changed").truthy() && at(&out, "undo").truthy());
    assert!(std::fs::read(path).unwrap() != before);
    let w = written(&out);
    assert_eq!(w, ["genres", "crates"], "{}", store::pyjson::dumps(&out));

    let u = lib.cli(&["sync", "--undo"]).json();
    assert_eq!(undone(&u), w.iter().rev().cloned().collect::<Vec<_>>());
    assert!(std::fs::read(path).unwrap() == before);
    let again = lib.run(&["sync", "--undo"]);
    assert!(again.code != 0 && again.both().contains("No sync"), "{}", again.both());
    out
}

fn skip_if_running() -> bool {
    if traktor_running() || rekordbox_running() {
        eprintln!("skipped: Traktor or Rekordbox is running on this computer");
        return true;
    }
    false
}

#[test]
fn sync_traktor() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let out = check(&lib, &lib.nml);
    skipped(&out, "grids"); // nothing approved
}

#[test]
fn sync_rekordbox() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    let out = check(&lib, &db);
    assert!(skipped(&out, "grids").contains("Nothing approved"));
}

/// The crates step's backup is setplan's (collection.nml.before-set-…): the undo used to look for traktor's only
/// and stopped ("Undo stopped: restored …, expected the sync's …").
#[test]
fn undo_puts_back_the_crates() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let before = std::fs::read(&lib.nml).unwrap();
    let out = sync(&lib, &["--only", "genres,crates"]);
    assert_eq!(written(&out), ["genres", "crates"]);
    assert!(str_of(at(step(&out, "crates"), "backup")).contains("collection.nml.before-set-"));
    assert_eq!(undone(&lib.cli(&["sync", "--undo"]).json()), ["crates", "genres"]);
    assert!(std::fs::read(&lib.nml).unwrap() == before);
}

#[test]
fn undo_refuses_after_the_app_changed_it() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    sync(&lib, &[]);
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    std::fs::write(&lib.nml, t + "\n").unwrap();
    let r = lib.run(&["sync", "--undo"]);
    assert!(r.code != 0 && r.both().contains("changed since"), "{}", r.both());
}

/// Another write into the DJ app after the sync (or copy) `args`: its undo refuses before it restores anything, forced or
/// not (it put the newest backup back first, the other write's, and then said "Undo stopped"), and the Setup tab
/// doesn't offer it. That write undone, both are back.
fn undo_refuses_after_another_write(lib: &Lib, path: &Path, args: &[&str], field: &str) {
    let offered = || at(&lib.web().get("/api/setup"), field).truthy();
    let undo: Vec<&str> = if args.contains(&"--copy") { vec!["sync", "--copy", "--undo"] } else { vec!["sync", "--undo"] };
    let before = std::fs::read(path).unwrap();
    let out = sync(lib, args);
    assert!(!written(&out).is_empty() && offered(), "{}", store::pyjson::dumps(&out));
    lib.cli(&["edit", lib.files[1].to_str().unwrap(), "--colour", "Violet"]);
    let edited = std::fs::read(path).unwrap();
    assert!(!offered());
    for force in [false, true] {
        let r = lib.run(&[&undo[..], if force { &["--force"] } else { &[] }].concat());
        assert!(r.code != 0 && r.both().contains("written again since"), "{}", r.both());
        assert!(std::fs::read(path).unwrap() == edited, "the refused undo changed {}", path.display());
    }
    lib.cli(&["traktor", "--undo"]); // the edit's
    assert!(offered());
    assert_eq!(undone(&lib.cli(&undo).json()).len(), written(&out).len());
    assert!(std::fs::read(path).unwrap() == before && !offered());
}

#[test]
fn undo_refuses_after_another_write_traktor() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    undo_refuses_after_another_write(&lib, &lib.nml, &["--only", "genres,crates"], "sync_undo");
    traktor_values(&lib, "House", 2);
    other_db(&lib, &lib.master_db(&[(0, 7)], None, &[]));
    undo_refuses_after_another_write(&lib, &lib.nml, &["--copy", "--only", "colours"], "copy_undo");
}

#[test]
fn undo_refuses_after_another_write_rekordbox() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    undo_refuses_after_another_write(&lib, &db, &["--only", "genres,crates"], "sync_undo");
    undo_refuses_after_another_write(&lib, &db, &["--copy", "--only", "playlists"], "copy_undo");
}

/// One step of a sync undone by itself (the plain undo), then the rest with `sync --undo`: it looked for changes in the DJ
/// app only when no step had been undone yet, so it went over what was saved since. `saved`: the app saves a change.
fn undo_checks_after_one_step_was_undone(lib: &Lib, path: &Path, saved: &dyn Fn()) {
    let before = std::fs::read(path).unwrap();
    let sync_both = || {
        let (code, j) = lib.web().post("/api/colours/mark", &body(vec![("action", Json::Str("Blue".into())),
            ("paths", Json::List(vec![Json::Str(lib.files[0].to_str().unwrap().into())]))]));
        assert_eq!(code, 200, "{}", store::pyjson::dumps(&j));
        assert_eq!(written(&sync(lib, &["--only", "colours,genres"])), ["colours", "genres"]);
        lib.cli(&["traktor", "--undo"]); // the genres'
    };
    sync_both();
    assert_eq!(undone(&lib.cli(&["sync", "--undo"]).json()), ["colours"]); // nothing saved since: no need to force
    assert!(std::fs::read(path).unwrap() == before);

    sync_both();
    saved();
    let now = std::fs::read(path).unwrap();
    let r = lib.run(&["sync", "--undo"]);
    assert!(r.code != 0 && r.both().contains("changed since"), "{}", r.both());
    assert!(std::fs::read(path).unwrap() == now, "the refused undo changed {}", path.display());
    assert_eq!(undone(&lib.cli(&["sync", "--undo", "--force"]).json()), ["colours"]);
    assert!(std::fs::read(path).unwrap() == before);
}

#[test]
fn undo_checks_after_one_step_was_undone_traktor() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    undo_checks_after_one_step_was_undone(&lib, &lib.nml, &|| {
        let t = std::fs::read_to_string(&lib.nml).unwrap();
        std::fs::write(&lib.nml, t + "\n").unwrap();
    });
}

#[test]
fn undo_checks_after_one_step_was_undone_rekordbox() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    undo_checks_after_one_step_was_undone(&lib, &db, &|| {
        rb_open(&db).execute("UPDATE djmdContent SET Commnt = 'typed in Rekordbox' WHERE ID = '2'", []).unwrap();
    });
}

/// The cues (new, moved, deleted) and the grid fix approved on one track: an undo of the write, by the sync's or the plain
/// one, approves them again as they were. Moves and deletions were gone for good, new cues came back unasked with
/// the next sync, and the plain undo lost the grid fix.
fn undo_brings_back_approvals(lib: &Lib, path: &Path, track: &str) {
    let web = lib.web();
    let before = std::fs::read(path).unwrap();
    let p = || ("path", Json::Str(track.into()));
    let post = |url: &str, b: Vec<(&str, Json)>| {
        let (code, j) = web.post(url, &body(b));
        assert_eq!(code, 200, "{url}: {}", store::pyjson::dumps(&j));
    };
    let plan = |t: &str| post("/api/cues/approve", vec![p(), ("plan", store::pyjson::loads(t).unwrap())]);
    let approved = || ["/api/cues", "/api/grid"].map(|u| get(&web.get(&format!("{u}?path={}", qs(track))), "approved").cloned().unwrap_or(Json::Null));
    plan(r#"{"add": [{"ms": 8500, "name": "Break", "type": "cue"}], "move": [{"from_ms": 2500, "to_ms": 4500, "hotcue": 0}],
             "remove": [{"ms": 6500, "hotcue": 1, "type": "cue"}]}"#);
    post("/api/grid/approve", vec![p(), ("shift_ms", Json::Float(20.0))]);
    let mine = approved();
    assert!(mine.iter().all(Json::truthy), "{mine:?}");

    // a sync with both, undone; then with a change in the DJ app since, forced (the grids' undo refused that too)
    for force in [false, true] {
        let out = sync(lib, &["--only", "cues,grids"]);
        assert_eq!(written(&out), ["cues", "grids"], "{}", store::pyjson::dumps(&out));
        let c = step(&out, "cues");
        assert_eq!((n(c, "cues_added"), n(c, "cues_moved"), n(c, "cues_deleted")), (1, 1, 1), "{}", store::pyjson::dumps(c));
        assert_eq!(approved(), [Json::Null, Json::Null]);
        if force {
            if path.extension().is_some_and(|e| e == "nml") {
                let t = std::fs::read_to_string(path).unwrap();
                std::fs::write(path, t + "\n").unwrap();
            } else {
                rb_open(path).execute("UPDATE djmdContent SET Commnt = 'typed in Rekordbox' WHERE ID = '2'", []).unwrap();
            }
            assert_ne!(lib.run(&["sync", "--undo"]).code, 0);
            assert_eq!(approved(), [Json::Null, Json::Null]);
            lib.cli(&["sync", "--undo", "--force"]);
        } else {
            lib.cli(&["sync", "--undo"]);
        }
        assert!(std::fs::read(path).unwrap() == before);
        assert_eq!(approved(), mine);
    }
    // the plain undo, one write at a time
    lib.cli(&["cues", "apply"]);
    lib.cli(&["grids", "apply"]);
    assert_eq!(approved(), [Json::Null, Json::Null]);
    lib.cli(&["traktor", "--undo"]);
    assert_eq!(approved(), [Json::Null, mine[1].clone()]);
    let j = job(&web, "traktor_undo", Json::Object(vec![]), false);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    assert_eq!(approved(), mine);
    // the cues cleared now stay out: the undone write isn't one to put back
    plan("{}");
    let out = sync(lib, &["--only", "cues"]);
    assert!(skipped(&out, "cues").contains("in place"), "{}", store::pyjson::dumps(&out));
    assert!(std::fs::read(path).unwrap() == before);
}

#[test]
fn undo_brings_back_approvals_traktor() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    traktor_cues(&lib, &(cue_v2("AutoGrid", 4, 500.0, -1) + &cue_v2("Drop", 0, 2500.0, 0) + &cue_v2("Wrong", 0, 6500.0, 1)));
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    let f = lib.files.iter().find(|f| t[..t.find("</ENTRY>").unwrap()].contains(&format!("FILE=\"{}\"", esc(f.file_name().unwrap().to_str().unwrap())))).unwrap();
    undo_brings_back_approvals(&lib, &lib.nml, f.to_str().unwrap());
}

#[test]
fn undo_brings_back_approvals_rekordbox() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], Some(12000), &[cue("1", 2500, -1, 1, "Drop"), cue("1", 6500, -1, 2, "Wrong")]);
    grid_all(&db, 0.5);
    lib.choose_rekordbox(&db);
    undo_brings_back_approvals(&lib, &db, lib.files[0].to_str().unwrap());
}

/// A crates write has a backup name of its own: after one the sync isn't offered either, and a sync with a crates step
/// refuses before it puts the later one's back. So does one whose own backup was deleted.
#[test]
fn undo_refuses_after_a_later_crates_write() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let offered = || at(&lib.web().get("/api/setup"), "sync_undo").truthy();
    let crates_again = || {
        // a name changed by hand in the folder the crates go into: there's something to write again
        let t = std::fs::read_to_string(&lib.nml).unwrap();
        assert!(t.contains("NAME=\"Peak"), "no Peak crate");
        std::fs::write(&lib.nml, t.replace("NAME=\"Peak", "NAME=\"Was Peak")).unwrap();
        lib.cli(&["crates", "--traktor"]);
    };
    sync(&lib, &["--only", "genres,crates"]);
    assert!(offered());
    crates_again();
    assert!(!offered());
    let now = std::fs::read(&lib.nml).unwrap();
    let r = lib.run(&["sync", "--undo", "--force"]);
    assert!(r.code != 0 && r.both().contains("can't be undone any more"), "{}", r.both());
    assert!(std::fs::read(&lib.nml).unwrap() == now);

    let lib = scanned();
    let out = sync(&lib, &["--only", "genres,crates"]);
    let now = std::fs::read(&lib.nml).unwrap();
    std::fs::remove_file(str_of(at(step(&out, "genres"), "backup"))).unwrap();
    let r = lib.run(&["sync", "--undo"]);
    assert!(r.code != 0 && r.both().contains("isn't there any more"), "{}", r.both());
    assert!(std::fs::read(&lib.nml).unwrap() == now);

    // a sync without a crates step: the later crates write's backup has the other name
    let lib = scanned();
    sync(&lib, &["--only", "genres"]);
    let offered = || at(&lib.web().get("/api/setup"), "sync_undo").truthy();
    assert!(offered());
    lib.cli(&["crates", "--traktor"]);
    assert!(!offered());
}

/// One track's file moved to a new folder, one new analysed file the DJ app doesn't list.
fn move_and_add(lib: &Lib) -> (PathBuf, PathBuf) {
    let dest = lib.music.join("Moved").join(lib.files[0].file_name().unwrap());
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    std::fs::rename(&lib.files[0], &dest).unwrap();
    let extra = lib.music.join("Extra").join("brand new.flac");
    std::fs::create_dir_all(extra.parent().unwrap()).unwrap();
    std::fs::copy(&lib.files[1], &extra).unwrap();
    lib.scan();
    (dest, extra)
}

#[test]
fn tracks_traktor() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    // the made-up NML's FILESIZE is a stand-in; Traktor's is the real size in kB
    let kb = std::fs::metadata(&lib.files[0]).unwrap().len() / 1024;
    let t = std::fs::read_to_string(&lib.nml).unwrap().replace("FILESIZE=\"200\"", &format!("FILESIZE=\"{kb}\""));
    std::fs::write(&lib.nml, t).unwrap();
    let (dest, extra) = move_and_add(&lib);
    let before = std::fs::read(&lib.nml).unwrap();
    let prev = sync(&lib, &["--dry-run", "--only", "tracks"]);
    let tr = step(&prev, "tracks");
    assert!(n(tr, "relinked") == 1 && n(tr, "added") == 1, "{}", store::pyjson::dumps(tr));
    assert!(std::fs::read(&lib.nml).unwrap() == before);
    sync(&lib, &["--only", "tracks"]);
    let paths: Vec<String> = lib.entries().into_iter().map(|(p, _)| p).collect();
    assert!(paths.iter().all(|p| Path::new(p).exists()), "{paths:?}");
    assert!([&dest, &extra].iter().all(|f| paths.iter().any(|p| p == f.to_str().unwrap())), "{paths:?}");
    assert_eq!(collection_entries_of(&std::fs::read(&lib.nml).unwrap()), collection_entries_of(&before) + 1);
    skipped(&sync(&lib, &["--dry-run", "--only", "tracks"]), "tracks"); // nothing left to do
    lib.cli(&["sync", "--undo"]);
    assert!(std::fs::read(&lib.nml).unwrap() == before);
}

fn collection_entries_of(nml: &[u8]) -> usize {
    let t = String::from_utf8_lossy(nml);
    let k = t.find("<COLLECTION ENTRIES=\"").unwrap() + 21;
    t[k..k + t[k..].find('"').unwrap()].parse().unwrap()
}

/// Paths in master.db and how many of them are missing on disk.
fn rb_tracks(db: &Path) -> (Vec<String>, usize) {
    let p: Vec<String> = rb_query(db, "SELECT FolderPath FROM djmdContent").into_iter().map(|r| r[0].clone()).collect();
    let missing = p.iter().filter(|p| !Path::new(p.as_str()).exists()).count();
    (p, missing)
}

#[test]
fn tracks_rekordbox() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    move_and_add(&lib); // while Traktor is the app: its Recordings folder stays out of the scan
    lib.choose_rekordbox(&db);
    let out = sync(&lib, &["--only", "tracks"]);
    let tr = step(&out, "tracks");
    assert!(n(tr, "relinked") == 1 && n(tr, "added") == 1, "{}", store::pyjson::dumps(tr));
    let (paths, missing) = rb_tracks(&db);
    assert!(missing == 0 && paths.len() == lib.files.len() + 1, "{paths:?}");
    lib.cli(&["sync", "--undo"]);
    assert_eq!(rb_tracks(&db).1, 1);
}

/// A tiny mono WAV (10 ms of silence).
fn write_wav(f: &Path) {
    let data = vec![0u8; 882];
    let mut w = b"RIFF".to_vec();
    w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    for v in [16u32, 1 | (1 << 16), 44100, 88200, 2 | (16 << 16)] {
        w.extend_from_slice(&v.to_le_bytes());
    }
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(data.len() as u32).to_le_bytes());
    w.extend(data);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, w).unwrap();
}

/// Two loops saved as samples and one whose file is gone, as the page's saved_sample table lists them.
fn saved_samples(lib: &Lib, folder: &Path) -> Vec<PathBuf> {
    let files = vec![folder.join("A - Loop 1.wav"), folder.join("B - Loop 2.wav")];
    for f in &files {
        write_wav(f);
    }
    let c = open_db(lib.data.join("collection.db"));
    c.execute("CREATE TABLE IF NOT EXISTS saved_sample (file TEXT PRIMARY KEY, src_name TEXT, start REAL, len REAL)", [])
        .unwrap();
    for f in files.iter().chain([&folder.join("Gone.wav")]) {
        c.execute("INSERT INTO saved_sample (file, src_name, start, len) VALUES (?1, 'x.flac', 1.0, 2.0)", [f.to_str().unwrap()])
            .unwrap();
    }
    files
}

fn sample_rows(lib: &Lib) -> Vec<String> {
    let c = open_db(lib.data.join("collection.db"));
    let mut q = c.prepare("SELECT file FROM saved_sample ORDER BY file").unwrap();
    q.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
}

#[test]
fn samples_traktor() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let files = saved_samples(&lib, &lib.tmp.0.join("Samples"));
    let before = std::fs::read(&lib.nml).unwrap();
    let prev = sync(&lib, &["--dry-run", "--only", "samples"]);
    let s = step(&prev, "samples");
    assert!(n(s, "added") == 2 && n(s, "forgotten") == 1, "{}", store::pyjson::dumps(s));
    assert!(std::fs::read(&lib.nml).unwrap() == before);
    assert_eq!(sample_rows(&lib).len(), 3); // a preview forgets nothing
    let out = sync(&lib, &["--only", "samples"]);
    let s = step(&out, "samples");
    assert!(n(s, "added") == 2 && n(s, "relinked") == 0 && at(s, "backup").truthy(), "{}", store::pyjson::dumps(s));
    assert_eq!(sample_rows(&lib), files.iter().map(|f| f.to_str().unwrap().to_string()).collect::<Vec<_>>());
    assert!(std::fs::read_to_string(&lib.nml).unwrap().contains("A - Loop 1.wav"));
    assert!(skipped(&sync(&lib, &["--dry-run", "--only", "samples"]), "samples").contains("already in"));
    lib.cli(&["sync", "--undo"]);
    assert!(std::fs::read(&lib.nml).unwrap() == before);
}

/// Only "nothing to add" is worded as "already in": the library not found says so (it read "every saved sample is
/// already in Traktor" before).
#[test]
fn samples_and_copy_say_when_the_library_is_gone() {
    let lib = scanned();
    saved_samples(&lib, &lib.tmp.0.join("Samples"));
    std::fs::remove_file(&lib.nml).unwrap();
    let m = skipped(&sync(&lib, &["--dry-run", "--only", "samples"]), "samples");
    // on Linux the Traktor steps are skipped before the collection is looked for
    let said = if cfg!(target_os = "linux") { "Traktor doesn't run on Linux" } else { "collection.nml" };
    assert!(!m.contains("already in") && m.contains(said), "{m}");
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    std::fs::remove_dir_all(db.parent().unwrap()).unwrap();
    let m = skipped(&sync(&lib, &["--dry-run", "--only", "samples"]), "samples");
    assert!(m.contains(&format!("{}, isn't there any more", db.display())), "{m}");
}

#[test]
fn samples_rekordbox() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    saved_samples(&lib, &lib.tmp.0.join("Samples"));
    let sampler = lib.home.join("Music").join("rekordbox").join("Sampler");
    let prev = sync(&lib, &["--dry-run", "--only", "samples"]);
    assert_eq!(n(step(&prev, "samples"), "added"), 2);
    assert!(!sampler.exists());
    let out = sync(&lib, &["--only", "samples"]);
    assert_eq!(n(step(&out, "samples"), "added"), 2);
    let mut copies: Vec<String> = std::fs::read_dir(sampler.join("Track Analyzer loops")).unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    copies.sort();
    assert_eq!(copies, ["A - Loop 1.wav", "B - Loop 2.wav"]);
    lib.cli(&["sync", "--undo"]);
}

/// `scan --traktor` reads every DJ app: a track added in Traktor while Rekordbox is chosen still gets scanned; a
/// missing app is left out unless it's the chosen one.
#[test]
fn scan_reads_every_dj_app() {
    let lib = library();
    let only_rb = lib.music.join("Elsewhere").join("only in rekordbox.flac");
    write_flac(&only_rb, 330.0, 3.0);
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &[lib.files[1].clone(), lib.files[2].clone(), only_rb.clone()], &[],
                            None, &[]);
    lib.choose_rekordbox(&db);
    lib.cli(&["scan", "--traktor", "--workers", "1"]);
    let mut got: Vec<String> = lib.db().prepare("SELECT path FROM tracks WHERE type='track'").unwrap()
        .query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    got.sort();
    let mut want: Vec<String> = lib.files.iter().chain([&only_rb]).map(|f| f.to_str().unwrap().to_string()).collect();
    want.sort();
    assert_eq!(got, want);

    std::fs::remove_file(&lib.nml).unwrap(); // Traktor gone: left out while Rekordbox is chosen
    lib.cli(&["scan", "--traktor", "--workers", "1"]);
    library::find::choose_app(&lib.data.join("settings.json"), "traktor").unwrap();
    assert_ne!(lib.run(&["scan", "--traktor", "--workers", "1"]).code, 0);
}

/// Cue markers on the first ENTRY of collection.nml.
fn traktor_cues(lib: &Lib, cues: &str) {
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    let k = t.find("</ENTRY>").unwrap();
    std::fs::write(&lib.nml, format!("{}{cues}{}", &t[..k], &t[k..])).unwrap();
}

fn cue_v2(name: &str, kind: i64, ms: f64, hot: i64) -> String {
    format!("<CUE_V2 NAME=\"{name}\" TYPE=\"{kind}\" START=\"{ms:.1}\" LEN=\"0\" REPEATS=\"-1\" HOTCUE=\"{hot}\"></CUE_V2>")
}

/// djmdCue rows with a time: (InMsec, Kind, Comment), sorted.
fn cue_rows(db: &Path) -> Vec<(i64, i64, String)> {
    let mut v: Vec<(i64, i64, String)> = rb_query(db, "SELECT InMsec, Kind, Comment FROM djmdCue WHERE InMsec IS NOT NULL")
        .into_iter().map(|r| (r[0].parse().unwrap(), r[1].parse().unwrap(), r[2].clone())).collect();
    v.sort();
    v
}

/// Traktor's hot cues go into a Rekordbox track that has no beat grid yet (no ANLZ files, e.g. just added by a
/// sync): cues are times, so they're written at once, at the same time (no MP3 shift for these FLACs).
#[test]
fn copy_cues_into_ungridded_rekordbox_track() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    traktor_cues(&lib, &(cue_v2("AutoGrid", 4, 100.0, -1) + &cue_v2("Drop", 0, 2500.0, 2)));
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    let out = sync(&lib, &["--copy", "--only", "cues"]);
    assert_eq!(n(step(&out, "cues"), "cues_added"), 1, "{}", store::pyjson::dumps(&out));
    assert_eq!(cue_rows(&db), [(2500, 3, "Drop".to_string())]);
}

/// A preview writes nothing, so a track the tracks step would add isn't in Rekordbox yet: the cue step's preview
/// still lists the Traktor cues it will copy into it.
#[test]
fn copy_cues_preview_counts_tracks_the_sync_adds() {
    let lib = scanned();
    traktor_cues(&lib, &(cue_v2("AutoGrid", 4, 100.0, -1) + &cue_v2("Drop", 0, 2500.0, 2) + &cue_v2("n.n.", 0, 4000.0, 3)));
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &lib.files[1..], &[], None, &[]); // the cued track not in it
    lib.choose_rekordbox(&db);
    let out = sync(&lib, &["--copy", "--dry-run", "--only", "tracks,cues"]);
    let tr = step(&out, "tracks");
    assert!(n(tr, "added") >= 1 && get(tr, "add_paths").is_none(), "{}", store::pyjson::dumps(tr));
    let c = step(&out, "cues");
    let changes: Vec<&str> = list(at(c, "changes")).iter().map(str_of).collect();
    assert!(changes[0].contains("added by this sync") && changes[1].contains("+  at"), "{changes:?}"); // "n.n.": no name
    assert!(n(c, "cues_added") == 2 && at(c, "changed").truthy(), "{}", store::pyjson::dumps(c));
    let out = lib.job_json(&["sync", "--copy", "--json", "--dry-run", "--only", "tracks,cues"]); // the page's rows say both too
    let told = |s: &str| store::pyjson::dumps(at(step(&out, s), "track_changes"));
    assert!(told("tracks").contains(r#""to": "added""#) && told("cues").matches(r#""do": "add""#).count() == 2, "{}{}", told("tracks"), told("cues"));
}

/// The ANLZ .DAT's PQTZ beat times in ms.
fn beat_times(dat: &[u8]) -> Vec<u32> {
    let t = dat.windows(4).position(|w| w == b"PQTZ").unwrap();
    let u32_at = |i: usize| u32::from_be_bytes(dat[i..i + 4].try_into().unwrap());
    let (head, count) = (u32_at(t + 4) as usize, u32_at(t + 20) as usize);
    (0..count).map(|k| u32_at(t + head + 8 * k + 4)).collect()
}

/// Traktor's grid replaces Rekordbox's in an analysed track (PQTZ in its .DAT, BPM in master.db); a track with no
/// ANLZ files is only listed; the copy's undo puts the .DAT back byte for byte.
#[test]
fn copy_traktor_grid_into_rekordbox() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    let k = t.find("</ENTRY>").unwrap();
    let t = format!("{}{}{}", &t[..k], cue_v2("AutoGrid", 4, 250.0, -1), &t[k..]);
    let k = t[k + 100..].find("</ENTRY>").unwrap() + k + 100;
    std::fs::write(&lib.nml, format!("{}{}{}", &t[..k], cue_v2("AutoGrid", 4, 80.0, -1), &t[k..])).unwrap();
    let db = lib.master_db(&[], Some(12500), &[]);
    lib.choose_rekordbox(&db);
    let dat = db.parent().unwrap().join("share/PIONEER/USBANLZ/abc/123/ANLZ0000.DAT");
    let before = write_dat(&dat, 0.3, &[125.0], 60);
    rb_anlz(&db, "1", &dat);
    let bpm = || rb_query(&db, "SELECT BPM FROM djmdContent WHERE ID = '1'")[0][0].clone();

    let prev = sync(&lib, &["--copy", "--dry-run", "--only", "grids"]);
    assert_eq!(n(step(&prev, "grids"), "tracks"), 1, "{}", store::pyjson::dumps(&prev));
    assert!(std::fs::read(&dat).unwrap() == before);
    let out = sync(&lib, &["--copy", "--only", "grids"]);
    let g = step(&out, "grids");
    assert!(n(g, "tracks") == 1 && list(at(g, "not_analysed")).len() == 1, "{}", store::pyjson::dumps(g));
    assert_eq!(bpm(), "12400");
    let times = beat_times(&std::fs::read(&dat).unwrap());
    assert!(times[0].abs_diff(250) <= 1 && *times.last().unwrap() <= 30000, "{:?}", &times[..3]);
    skipped(&sync(&lib, &["--copy", "--dry-run", "--only", "grids"]), "grids"); // already the same
    lib.cli(&["sync", "--undo", "--copy"]);
    assert!(std::fs::read(&dat).unwrap() == before);
    assert_eq!(bpm(), "12500");
}

/// The other way: Rekordbox's grid into Traktor's (TEMPO's BPM and the grid marker), cues where they are; a grid that
/// changes tempo in Rekordbox is left out with why, a track with no grid in Traktor is listed; the undo puts the
/// collection back byte for byte.
#[test]
fn copy_rekordbox_grid_into_traktor() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    let k = t.find("</ENTRY>").unwrap();
    let t = format!("{}{}{}", &t[..k], cue_v2("AutoGrid", 4, 250.0, -1), &t[k..]);
    let k = t[k + 100..].find("</ENTRY>").unwrap() + k + 100;
    std::fs::write(&lib.nml, format!("{}{}{}", &t[..k], cue_v2("AutoGrid", 4, 80.0, -1), &t[k..])).unwrap();
    let db = lib.master_db(&[], Some(12500), &[]);
    other_db(&lib, &db);
    let share = db.parent().unwrap().join("share/PIONEER/USBANLZ");
    let (d1, d2) = (share.join("a/1/ANLZ0000.DAT"), share.join("b/2/ANLZ0000.DAT"));
    write_dat(&d1, 0.3, &[125.0], 60);
    write_dat(&d2, 0.1, &[125.0, 128.0], 60);
    rb_anlz(&db, "1", &d1);
    rb_anlz(&db, "2", &d2);
    let before = std::fs::read(&lib.nml).unwrap();
    let prev = sync(&lib, &["--copy", "--dry-run", "--only", "grids"]);
    let g = step(&prev, "grids");
    assert_eq!(n(g, "tracks"), 1, "{}", store::pyjson::dumps(&prev));
    assert!(list(at(g, "skipped")).iter().any(|s| str_of(s).contains("changes tempo")), "{}", store::pyjson::dumps(g));
    assert_eq!(std::fs::read(&lib.nml).unwrap(), before);
    sync(&lib, &["--copy", "--only", "grids"]);
    let text = std::fs::read_to_string(&lib.nml).unwrap();
    let name = esc(&lib.files[0].file_name().unwrap().to_string_lossy());
    let entry = text.split("<ENTRY ").find(|x| x.contains(&name)).unwrap();
    assert!(entry.contains("BPM=\"125.000000\"") && entry.contains("START=\"300.000000\""), "{entry}");
    skipped(&sync(&lib, &["--copy", "--dry-run", "--only", "grids"]), "grids"); // already the same
    lib.cli(&["sync", "--undo", "--copy"]);
    assert_eq!(std::fs::read(&lib.nml).unwrap(), before);
}

/// Rekordbox holds a BPM to the hundredth, rounded or cut off: Traktor's 125.009 is its 125.00, so the copy leaves that
/// grid alone, and where only beat 1 differs it moves beat 1 and keeps Traktor's finer BPM (the audit of 2026-12-21:
/// 288 real tracks got Rekordbox's coarser BPM).
#[test]
fn copy_rekordbox_grid_keeps_traktors_finer_bpm() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let t = std::fs::read_to_string(&lib.nml).unwrap().replacen("BPM=\"124.000000\"", "BPM=\"125.009000\"", 1);
    let k = t.find("</ENTRY>").unwrap();
    std::fs::write(&lib.nml, format!("{}{}{}", &t[..k], cue_v2("AutoGrid", 4, 300.4, -1), &t[k..])).unwrap();
    let db = lib.master_db(&[], Some(12500), &[]);
    other_db(&lib, &db);
    let dat = db.parent().unwrap().join("share/PIONEER/USBANLZ/a/1/ANLZ0000.DAT");
    write_dat(&dat, 0.3, &[125.0], 60);
    rb_anlz(&db, "1", &dat);
    skipped(&sync(&lib, &["--copy", "--dry-run", "--only", "grids"]), "grids"); // the same to Rekordbox's precision
    let t = std::fs::read_to_string(&lib.nml).unwrap().replacen("START=\"300.4\"", "START=\"310.0\"", 1);
    std::fs::write(&lib.nml, t).unwrap();
    sync(&lib, &["--copy", "--only", "grids"]);
    let text = std::fs::read_to_string(&lib.nml).unwrap();
    let name = esc(&lib.files[0].file_name().unwrap().to_string_lossy());
    let entry = text.split("<ENTRY ").find(|x| x.contains(&name)).unwrap();
    assert!(entry.contains("BPM=\"125.009000\"") && entry.contains("START=\"300.000000\""), "{entry}");
}

/// Genre and colour on Traktor's first entry.
fn traktor_values(lib: &Lib, genre: &str, colour: i64) {
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    std::fs::write(&lib.nml, t.replacen("FILESIZE=\"200\"", &format!("GENRE=\"{genre}\" COLOR=\"{colour}\" FILESIZE=\"200\""), 1))
        .unwrap();
}

/// Rekordbox's master.db as the one to copy from, Traktor staying the chosen app.
fn other_db(lib: &Lib, db: &Path) {
    library::find::choose_database(&lib.data.join("settings.json"), Some(db.to_str().unwrap())).unwrap();
}

/// (genre, colour ID) of the track at `f` in master.db.
fn rb_row(db: &Path, f: &Path) -> (String, String) {
    let r = rb_query(db, &format!("SELECT IFNULL(g.Name, ''), c.ColorID FROM djmdContent c LEFT JOIN djmdGenre g ON g.ID = c.GenreID \
                                   WHERE c.FolderPath = '{}'", rb_path(f).replace('\'', "''")));
    (r[0][0].clone(), r[0][1].clone())
}

/// Tracks Rekordbox lacks, Traktor's genre and colour, its playlist in a "From Traktor" folder; one undo for all
/// of it, separate from the sync's.
#[test]
fn copy_traktor_into_rekordbox() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    traktor_values(&lib, "Techno", 3);
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &lib.files[..1], &[], None, &[]);
    lib.choose_rekordbox(&db);
    let before = std::fs::read(&db).unwrap();
    let prev = sync(&lib, &["--copy", "--dry-run"]);
    assert!(str_of(at(&prev, "from")) == "Traktor" && std::fs::read(&db).unwrap() == before);
    let tr = step(&prev, "tracks");
    assert_eq!(n(tr, "added"), lib.files.len() as i64 - 1, "{}", store::pyjson::dumps(tr)); // not the recording
    assert_eq!(n(tr, "recordings_left_out"), 1);
    assert_eq!(list(at(step(&prev, "playlists"), "changes")).iter().map(str_of).collect::<Vec<_>>(),
               ["From Traktor (Track Analyzer) / Chill: 2 tracks"]);
    let out = sync(&lib, &["--copy"]);
    assert!(n(step(&out, "genres"), "genres_changed") == 1 && n(step(&out, "colours"), "colours_changed") == 1,
            "{}", store::pyjson::dumps(&out));
    assert_eq!(store::pyjson::dumps(at(step(&out, "playlists"), "playlists")), "{\"Chill\": 2}");
    assert_eq!(rb_row(&db, &lib.files[0]), ("Techno".to_string(), "4".to_string())); // our 3 (Yellow) is Rekordbox's 4
    let mut names: Vec<String> = rb_query(&db, "SELECT Name FROM djmdPlaylist").into_iter().map(|r| r[0].clone()).collect();
    names.sort();
    assert_eq!(names, ["Chill", "From Traktor (Track Analyzer)"]);
    let again = sync(&lib, &["--copy", "--dry-run"]);
    for s in ["tracks", "genres", "colours"] {
        skipped(&again, s);
    }
    let r = lib.run(&["sync", "--undo"]); // the copy has its own undo
    assert!(r.code != 0 && r.both().contains("No sync"), "{}", r.both());
    lib.cli(&["sync", "--undo", "--copy"]);
    assert_eq!(rb_tracks(&db).0.len(), 1);
    let r = lib.run(&["sync", "--undo", "--copy"]);
    assert!(r.code != 0 && r.both().contains("No copy"), "{}", r.both());
}

/// The other way: Rekordbox's colour into Traktor (an empty Rekordbox genre erases nothing); undo is byte for byte.
#[test]
fn copy_rekordbox_into_traktor() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    traktor_values(&lib, "House", 2);
    other_db(&lib, &lib.master_db(&[(0, 7)], None, &[])); // Rekordbox's 7 is our 5 (Blue)
    let before = std::fs::read(&lib.nml).unwrap();
    let out = sync(&lib, &["--copy", "--only", "genres,colours"]);
    skipped(&out, "genres");
    assert_eq!(str_of(at(&out, "from")), "Rekordbox");
    assert_eq!(n(step(&out, "colours"), "colours_changed"), 1);
    assert!(std::fs::read_to_string(&lib.nml).unwrap().contains("GENRE=\"House\" COLOR=\"5\""));
    lib.cli(&["sync", "--undo", "--copy"]);
    assert!(std::fs::read(&lib.nml).unwrap() == before);
}

/// A WAV in Rekordbox's sampler folder goes into Traktor (as it is) by the samples step, never the tracks step.
#[test]
fn copy_samples_rekordbox_into_traktor() {
    let lib = scanned();
    let wav = lib.home.join("Music/rekordbox/Sampler/OSC_SAMPLER/Kick.wav");
    std::fs::create_dir_all(wav.parent().unwrap()).unwrap();
    std::fs::write(&wav, b"RIFF0000WAVE").unwrap();
    let files: Vec<PathBuf> = lib.files.iter().cloned().chain([wav]).collect();
    other_db(&lib, &make_master_db(&lib.tmp.0.join("rekordbox"), &files, &[], None, &[]));
    let prev = sync(&lib, &["--copy", "--dry-run", "--only", "tracks,samples"]);
    skipped(&prev, "tracks");
    assert_eq!(n(step(&prev, "samples"), "added"), 1, "{}", store::pyjson::dumps(step(&prev, "samples")));
}

/// Both apps' own files in the copy, either way: Traktor's `_RECORDINGS` and Rekordbox's recordings folder (its
/// settings') are left out and counted, a loop Traktor lists and Rekordbox's drum captures go to the samples step,
/// Rekordbox's demo tracks go nowhere.
#[test]
fn copy_leaves_out_both_apps_own_files() {
    let lib = scanned();
    let rec = lib.tmp.0.join("1TB").join("rb mixes").join("set.wav");
    let drum = lib.tmp.0.join("Drums").join("kick.wav");
    let demo = lib.home.join("Music").join("PioneerDJ").join("Demo Tracks").join("demo.wav");
    let tk_rec = lib.tmp.0.join("Shared").join("Recording_2026-12-13.wav");
    let tk_loop = lib.tmp.0.join("Shared").join("Loop_1.wav");
    for f in [&rec, &drum, &demo, &tk_rec, &tk_loop] {
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, b"RIFF0000WAVE").unwrap();
    }
    lib.rb_settings(&[("RecordSaveDirectory", rec.parent().unwrap()), ("DrumCaptureSaveDirectory", drum.parent().unwrap())]);
    // Traktor → Rekordbox: its collection holds all of them, its lists name the recording and the loop
    let mut all: Vec<PathBuf> = lib.files.iter().cloned().collect();
    all.extend([lib.recording.clone(), rec.clone(), drum.clone(), demo.clone(), tk_rec.clone(), tk_loop.clone()]);
    let key = |f: &Path| { let l = location(f); esc(&format!("{}{}{}", l[2].1, l[0].1, l[1].1)) };
    let lists = format!("<NODE TYPE=\"PLAYLIST\" NAME=\"_RECORDINGS\"><PLAYLIST ENTRIES=\"1\" TYPE=\"LIST\" UUID=\"1\"><ENTRY>\
                         <PRIMARYKEY TYPE=\"TRACK\" KEY=\"{}\"></PRIMARYKEY>\n</ENTRY>\n</PLAYLIST>\n</NODE>\n<NODE TYPE=\"PLAYLIST\" \
                         NAME=\"_LOOPS\"><PLAYLIST ENTRIES=\"1\" TYPE=\"LIST\" UUID=\"2\"><ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"{}\">\
                         </PRIMARYKEY>\n</ENTRY>\n</PLAYLIST>\n</NODE>\n</SUBNODES>", key(&tk_rec), key(&tk_loop));
    std::fs::write(&lib.nml, collection_nml(&all, &lib.files[..2]).replacen("</SUBNODES>", &lists, 1)).unwrap();
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &lib.files[..1], &[], None, &[]);
    lib.choose_rekordbox(&db);
    let prev = sync(&lib, &["--copy", "--dry-run", "--only", "tracks,samples"]);
    let tr = step(&prev, "tracks");
    assert_eq!(n(tr, "added"), lib.files.len() as i64 - 1, "{}", store::pyjson::dumps(tr));
    assert_eq!(n(tr, "recordings_left_out"), 3); // Traktor's folder, its list, Rekordbox's folder
    let smp = step(&prev, "samples");
    assert_eq!(n(smp, "added"), 2, "{}", store::pyjson::dumps(smp)); // the listed loop and the drum capture

    // Rekordbox → Traktor: master.db holds the tracks Traktor has and Rekordbox's own files
    std::fs::write(&lib.nml, collection_nml(&lib.files, &lib.files[..2])).unwrap();
    library::find::choose_app(&lib.data.join("settings.json"), "traktor").unwrap();
    let mut rb: Vec<PathBuf> = lib.files.clone();
    rb.extend([rec, drum, demo]);
    other_db(&lib, &make_master_db(&lib.tmp.0.join("rekordbox"), &rb, &[], None, &[]));
    let prev = sync(&lib, &["--copy", "--dry-run", "--only", "tracks,samples"]);
    assert_eq!(skipped(&prev, "tracks"), "every track in Rekordbox is already in Traktor (1 recordings left out)");
    assert_eq!(n(step(&prev, "samples"), "added"), 1, "{}", store::pyjson::dumps(step(&prev, "samples")));
}

/// A playlist gone from Rekordbox (here renamed) goes from Traktor's "From Rekordbox (Track Analyzer)" folder too;
/// one Traktor saved again (">" raw in its name) is replaced, not given a twin.
#[test]
fn copy_removes_playlists_gone_from_rekordbox() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    let c = rb_open(&db);
    for (id, name) in [("501", "Warmers"), ("502", "A > B")] {
        rb_insert(&c, "djmdPlaylist", &[("ID", Value::Text(id.into())), ("Seq", Value::Integer(1)),
                                        ("Name", text(name)), ("Attribute", Value::Integer(0)), ("ParentID", text("root"))]);
        rb_insert(&c, "djmdSongPlaylist", &[("ID", text(&format!("sp{id}"))), ("PlaylistID", text(id)), ("ContentID", text("1")),
                                            ("TrackNo", Value::Integer(1))]);
    }
    drop(c);
    other_db(&lib, &db);
    let out = sync(&lib, &["--copy", "--only", "playlists"]);
    assert_eq!(store::pyjson::dumps(at(step(&out, "playlists"), "playlists")), "{\"Warmers\": 1, \"A > B\": 1}", "{}", store::pyjson::dumps(&out));
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    assert!(t.contains("NAME=\"Warmers\"") && t.contains("NAME=\"A &gt; B\""));
    std::fs::write(&lib.nml, t.replace("A &gt; B", "A > B")).unwrap(); // as Traktor writes it
    rb_open(&db).execute("UPDATE djmdPlaylist SET Name = 'Openers' WHERE ID = '501'", []).unwrap();
    let out = sync(&lib, &["--copy", "--only", "playlists"]);
    let p = step(&out, "playlists");
    assert_eq!(list(at(p, "removed")).iter().map(str_of).collect::<Vec<_>>(), ["Warmers"], "{}", store::pyjson::dumps(p));
    assert!(list(at(p, "changes")).iter().map(str_of).any(|c| c == "From Rekordbox (Track Analyzer) / Warmers: removed"));
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    assert!(!t.contains("NAME=\"Warmers\"") && t.contains("NAME=\"Openers\""));
    assert_eq!(t.matches("NAME=\"A &gt; B\"").count() + t.matches("NAME=\"A > B\"").count(), 1, "a twin");
    as_traktor_saves(&lib);
    let again = sync(&lib, &["--copy", "--dry-run", "--only", "playlists"]);
    let p = step(&again, "playlists"); // nothing left to do
    assert!(!at(p, "changed").truthy() && list(at(p, "removed")).is_empty(), "{}", store::pyjson::dumps(p));
}

/// Only the copies' own two folders are left out: a playlist or folder of yours called "From …" was skipped without a word,
/// both ways.
#[test]
fn copy_takes_playlists_of_yours_called_from() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    let c = rb_open(&db);
    for (id, name, folder, parent) in [("501", "From the attic", 0, "root"), ("502", "From Ana", 1, "root"), ("503", "Warmers", 0, "502"),
                                       ("504", "From Traktor (Track Analyzer)", 1, "root"), ("505", "Chill", 0, "504")] {
        rb_insert(&c, "djmdPlaylist", &[("ID", text(id)), ("Seq", Value::Integer(id.parse::<i64>().unwrap() - 500)), ("Name", text(name)),
                                        ("Attribute", Value::Integer(folder)), ("ParentID", text(parent))]);
        if folder == 0 {
            rb_insert(&c, "djmdSongPlaylist", &[("ID", text(&format!("sp{id}"))), ("PlaylistID", text(id)), ("ContentID", text("1")),
                                                ("TrackNo", Value::Integer(1))]);
        }
    }
    drop(c);
    other_db(&lib, &db);
    let copied = || store::pyjson::dumps(at(step(&sync(&lib, &["--copy", "--only", "playlists"]), "playlists"), "playlists"));
    assert_eq!(copied(), "{\"From the attic\": 1, \"From Ana / Warmers\": 1}");
    // and back: Traktor's own list, not the folder the copy just made
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    assert!(t.contains("NAME=\"From Rekordbox (Track Analyzer)\""));
    std::fs::write(&lib.nml, t.replace("NAME=\"Chill\"", "NAME=\"From Chill\"")).unwrap();
    lib.choose_rekordbox(&db);
    assert!(copied().starts_with("{\"From Chill\": "), "{}", copied());
    assert!(!copied().contains("attic"), "{}", copied());
}

/// --nml: the slots free in that collection count, not in the one chosen on the Setup tab (a copy with --nml once
/// compared Rekordbox's cues against the chosen collection's).
#[test]
fn copy_cues_count_the_free_slots_of_the_collection_given() {
    let lib = scanned();
    let grid = cue_v2("AutoGrid", 4, 0.0, -1);
    let t = std::fs::read_to_string(&lib.nml).unwrap().replace("</ENTRY>", &format!("{grid}</ENTRY>"));
    let other = lib.tmp.0.join("other").join("collection.nml");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, &t).unwrap();
    std::fs::write(&lib.nml, &t).unwrap();
    traktor_cues(&lib, &cue_v2("Held", 0, 500.0, 0)); // slot 1 taken in the chosen collection
    let db = lib.master_db(&[], Some(12000), &[cue("1", 1000, -1, 1, "Drop")]); // a BPM: grids() skips a track without
    grid_all(&db, 0.0);
    other_db(&lib, &db);
    let c = step(&sync(&lib, &["--copy", "--dry-run", "--only", "cues"]), "cues").clone();
    assert!(get(&c, "cues_added").is_none_or(|v| int(v) == 0), "{}", store::pyjson::dumps(&c));
    let o = sync(&lib, &["--copy", "--dry-run", "--only", "cues", "--nml", other.to_str().unwrap()]);
    let c = step(&o, "cues");
    assert_eq!(n(c, "cues_added"), 1, "{}", store::pyjson::dumps(c));
    assert!(store::pyjson::dumps(at(c, "changes")).contains("Drop"));
}

/// The bar counts what a write would write: approved cues that are in Traktor already, or whose beat grid changed, say so
/// (the preview found nothing to do and the bar kept counting them).
#[test]
fn approved_cues_with_nothing_to_write_say_why() {
    let lib = scanned();
    let grid = cue_v2("AutoGrid", 4, 100.0, -1);
    let clean = std::fs::read_to_string(&lib.nml).unwrap();
    traktor_cues(&lib, &grid);
    let p = lib.files.iter().find(|f| {
        let t = clean[..clean.find("</ENTRY>").unwrap()].to_string();
        t.contains(&format!("FILE=\"{}\"", esc(f.file_name().unwrap().to_str().unwrap())))
    }).unwrap().to_str().unwrap().to_string();
    let web = lib.web();
    let plan = format!("{{\"path\": {}, \"plan\": {{\"add\": [{{\"ms\": 2500, \"name\": \"Drop\", \"type\": \"cue\"}}]}}}}", store::pyjson::dumps(&Json::Str(p.clone())));
    let (code, j) = web.post("/api/cues/approve", &plan);
    assert_eq!(code, 200, "{}", store::pyjson::dumps(&j));
    let wait = || {
        let t = web.get("/api/tracks");
        let r = list(at(&t, "tracks")).iter().find(|r| str_of(at(r, "path")) == p).unwrap().clone();
        assert!(get(&r, "cues_approved").is_some());
        get(&r, "cues_wait").map(|w| str_of(w).to_string())
    };
    assert_eq!(wait(), None);
    std::fs::write(&lib.nml, &clean).unwrap();
    traktor_cues(&lib, &(grid + &cue_v2("Drop", 0, 2500.0, 0))); // set by hand meanwhile
    assert_eq!(wait().as_deref(), Some("done"));
    std::fs::write(&lib.nml, &clean).unwrap();
    traktor_cues(&lib, &cue_v2("AutoGrid", 4, 180.0, -1));
    assert!(wait().is_some_and(|w| w.contains("beat grid changed")), "{:?}", wait());
}

/// The bar's one write: the colours picked and the cues approved on the page, in one preview, one sync and one undo.
#[test]
fn colours_and_cues_are_written_together() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    traktor_cues(&lib, &cue_v2("AutoGrid", 4, 100.0, -1));
    let before = std::fs::read(&lib.nml).unwrap();
    let t = String::from_utf8(before.clone()).unwrap();
    let f = lib.files.iter().find(|f| t[..t.find("</ENTRY>").unwrap()].contains(&format!("FILE=\"{}\"", esc(f.file_name().unwrap().to_str().unwrap())))).unwrap();
    let path = Json::Str(f.to_str().unwrap().into());
    let web = lib.web();
    let (code, j) = web.post("/api/cues/approve", &body(vec![("path", path.clone()),
        ("plan", store::pyjson::loads(r#"{"add": [{"ms": 2500, "name": "Drop", "type": "cue"}]}"#).unwrap())]));
    assert_eq!(code, 200, "{}", store::pyjson::dumps(&j));
    let pick = || web.post("/api/colours/mark", &body(vec![("paths", Json::List(vec![path.clone()])), ("action", Json::Str("Blue".into()))])).0;
    assert_eq!(pick(), 200);
    let only = || Json::Object(vec![("only".into(), Json::List(["cues", "grids", "colours"].iter().map(|s| Json::Str(s.to_string())).collect()))]);
    let field = |j: &Json, s: &str| store::pyjson::dumps(at(list(at(&list(at(step(at(j, "result"), s), "track_changes"))[0], "changes")).first().unwrap(), "field"));

    let j = job(&web, "sync", only(), true);
    assert_eq!((field(&j, "colours"), field(&j, "cues")), ("\"colour\"".into(), "\"cues\"".into()), "{}", store::pyjson::dumps(&j));
    assert!(std::fs::read(&lib.nml).unwrap() == before);

    let j = job(&web, "sync", only(), false);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    assert_eq!(written(at(&j, "result")), ["cues", "colours"], "{}", store::pyjson::dumps(&j));
    let es = entries(&lib.nml);
    assert_eq!(attr(info_of(&es, f), "COLOR"), Some("5"));
    assert!(std::fs::read_to_string(&lib.nml).unwrap().contains("NAME=\"Drop\""));
    let size = str_of(at(&list(at(&web.get("/api/history"), "changes"))[0], "size")).to_string();
    assert!(size.contains("1 colour") && size.contains("cues on 1 track"), "{size}");
    assert_eq!(skipped(&sync(&lib, &["--only", "colours", "--dry-run"]), "colours"), "nothing marked to recolour");

    let j = job(&web, "sync_undo", Json::Object(vec![]), false);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    assert!(std::fs::read(&lib.nml).unwrap() == before);

    // a whole sync writes the colour picked, not the one the model would give a track without one
    open_db(lib.data.join("collection.db")).execute("UPDATE tracks SET color='Red', color_confidence=1", []).unwrap();
    assert_eq!(pick(), 200);
    let prev = sync(&lib, &["--dry-run"]);
    assert_eq!((n(step(&prev, "colours"), "colours_changed"), n(step(&prev, "genres"), "colours_set")), (1, 2), "{}", store::pyjson::dumps(&prev));
    sync(&lib, &["--only", "tracks,colours,genres"]);
    assert_eq!(attr(info_of(&entries(&lib.nml), f), "COLOR"), Some("5"));
}

/// The Tracks tab's Accept suggestions → Genres (/api/genres/mark), written by the tray's sync step `genre_picks`:
/// only the accepted track gets its analysed genre in the DJ app, a preview keeps the mark, a write clears it, and
/// the files' tags stay as they are.
fn genre_picks(lib: &Lib, genre_in_app: &dyn Fn(&Path) -> String) {
    let (picked, other) = (&lib.files[0], &lib.files[1]);
    let c = open_db(lib.data.join("collection.db"));
    let want: String = c.query_row("SELECT genre FROM tracks WHERE path=?", [picked.to_str().unwrap()], |r| r.get(0)).unwrap();
    drop(c);
    assert!(!want.is_empty());
    let (tag_before, other_before, picked_before) = (tag(picked, "genre"), genre_in_app(other), genre_in_app(picked));
    {
        let web = lib.web();
        let (code, j) = web.post("/api/genres/mark", &body(vec![("paths", Json::List(vec![Json::Str(picked.to_str().unwrap().into())])),
                                                                 ("on", Json::Bool(true))]));
        assert_eq!((code, int(at(&j, "marked")), int(at(&j, "picked"))), (200, 1, 1), "{}", store::pyjson::dumps(&j));
        let tracks = web.get("/api/tracks");
        let row = list(at(&tracks, "tracks")).iter().find(|t| str_of(at(t, "path")) == picked.to_str().unwrap()).unwrap();
        assert!(str_of(at(row, "genre_set")).starts_with(&want), "{}", store::pyjson::dumps(row));
    }
    let prev = sync(lib, &["--only", "genre_picks", "--dry-run"]);
    assert!(at(step(&prev, "genre_picks"), "changed").truthy(), "{}", store::pyjson::dumps(&prev));
    let out = sync(lib, &["--only", "genre_picks"]);
    assert_eq!(written(&out), ["genre_picks"], "{}", store::pyjson::dumps(&out));
    assert!(genre_in_app(picked).starts_with(&want), "{} vs {want}", genre_in_app(picked));
    assert_eq!(genre_in_app(other), other_before);
    assert_eq!(tag(picked, "genre"), tag_before);
    assert!(skipped(&sync(lib, &["--only", "genre_picks"]), "genre_picks").contains("nothing accepted"));
    // the sync undone: the genre is as it was, and accepted again, to write once more
    assert_eq!(undone(&lib.cli(&["sync", "--undo"]).json()), ["genre_picks"]);
    assert_eq!(genre_in_app(picked), picked_before);
    let tracks = lib.web().get("/api/tracks");
    let set: Vec<&str> = list(at(&tracks, "tracks")).iter().filter(|t| get(t, "genre_set").is_some_and(Json::truthy)).map(|t| str_of(at(t, "path"))).collect();
    assert_eq!(set, [picked.to_str().unwrap()]);
    assert_eq!(written(&sync(lib, &["--only", "genre_picks"])), ["genre_picks"]);
    assert!(genre_in_app(picked).starts_with(&want));
}

#[test]
fn genre_picks_traktor() {
    let lib = library();
    lib.scan();
    if skip_if_running() {
        return;
    }
    let nml = lib.nml.clone();
    genre_picks(&lib, &|f| attr(info_of(&entries(&nml), f), "GENRE").unwrap_or("").to_string());
}

/// A track's row in /api/tracks: the DJ app's key, the key it mixes in, the choice ("" without one), whether it waits.
fn key_row(lib: &Lib, f: &Path) -> (String, String, String, bool) {
    let tracks = lib.web().get("/api/tracks");
    let row = list(at(&tracks, "tracks")).iter().find(|t| str_of(at(t, "path")) == f.to_str().unwrap()).unwrap().clone();
    let s = |k: &str| get(&row, k).map_or(String::new(), |v| match v { Json::Str(s) => s.clone(), _ => String::new() });
    (s("traktor_camelot"), s("mix_camelot"), s("key_pick"), get(&row, "key_set").is_some_and(Json::truthy))
}

fn decide_key(lib: &Lib, f: &Path, key: Option<&str>) -> (u16, Json) {
    lib.web().post("/api/key/decide", &body(vec![("path", Json::Str(f.to_str().unwrap().into())), ("key", key.map_or(Json::Null, |k| Json::Str(k.into())))]))
}

fn keyed(dj: &str, mix: &str, pick: &str, waits: bool) -> (String, String, String, bool) {
    (dj.into(), mix.into(), pick.into(), waits)
}

/// The key check's choices (/api/key/decide), written together by the sync step `keys`: the DJ app's own key settles the
/// track with nothing to write; another waits, is previewed, written into MUSICAL_KEY and INFO's KEY with one backup, and
/// waits again after the undo. A key changed in Traktor since is left alone, and the choice no longer stands.
#[test]
fn key_picks_traktor() {
    let lib = library();
    let vals = |nml: &Path| -> Vec<Option<String>> {
        let text = std::fs::read_to_string(nml).unwrap();
        text.split("<ENTRY ").skip(1).filter(|e| e.contains("<LOCATION")).map(|e| e.split("<MUSICAL_KEY VALUE=\"").nth(1)
            .map(|v| v.split('"').next().unwrap().to_string())).collect()
    };
    let put = |from: &str, to: &str| {  // every track's key in the collection: 14 = D minor (7A)
        let t = std::fs::read_to_string(&lib.nml).unwrap();
        std::fs::write(&lib.nml, t.replace(from, to)).unwrap();
    };
    put("</INFO>", "</INFO>\n<MUSICAL_KEY VALUE=\"14\"></MUSICAL_KEY>");
    lib.scan();
    if skip_if_running() {
        return;
    }
    let (a, b) = (&lib.files[0], &lib.files[1]);
    let all = vals(&lib.nml);
    assert!(all.len() >= 2 && all.iter().all(|v| v.as_deref() == Some("14")), "{all:?}");
    assert_eq!(key_row(&lib, a), keyed("7A", "7A", "", false));
    let nothing = |out: &Json| skipped(out, "keys").contains("nothing to write");
    assert!(nothing(&sync(&lib, &["--only", "keys"])));
    // Traktor's is right: settled, nothing to write
    assert_eq!(decide_key(&lib, a, Some("7A")).0, 200);
    assert_eq!(key_row(&lib, a), keyed("7A", "7A", "7A", false));
    assert!(nothing(&sync(&lib, &["--only", "keys"])));
    // another one, and taken back; a key that isn't one
    assert_eq!(decide_key(&lib, a, Some("10B")).0, 200);
    assert_eq!(key_row(&lib, a), keyed("7A", "7A", "10B", true));
    assert_eq!(decide_key(&lib, a, None).0, 200);
    assert_eq!(key_row(&lib, a), keyed("7A", "7A", "", false));
    assert_ne!(decide_key(&lib, a, Some("13C")).0, 200);
    // a preview keeps the choices, the write takes both in one go
    for (f, k) in [(a, "10B"), (b, "8A")] {
        assert_eq!(decide_key(&lib, f, Some(k)).0, 200);
    }
    let before = std::fs::read(&lib.nml).unwrap();
    let prev = sync(&lib, &["--only", "keys", "--dry-run"]);
    assert_eq!(int(at(step(&prev, "keys"), "keys_changed")), 2, "{}", store::pyjson::dumps(&prev));
    assert_eq!(std::fs::read(&lib.nml).unwrap(), before);
    assert_eq!(key_row(&lib, a), keyed("7A", "7A", "10B", true));
    assert_eq!(written(&sync(&lib, &["--only", "keys"])), ["keys"]);
    let e = entries(&lib.nml);
    assert_eq!((attr(info_of(&e, a), "KEY"), attr(info_of(&e, b), "KEY")), (Some("3d"), Some("1m")));
    let now = vals(&lib.nml);
    assert_eq!(now.iter().filter(|v| v.as_deref() == Some("2")).count(), 1, "{now:?}"); // D major
    assert_eq!(now.iter().filter(|v| v.as_deref() == Some("21")).count(), 1, "{now:?}"); // A minor
    assert_eq!(now.iter().filter(|v| v.as_deref() == Some("14")).count(), all.len() - 2, "{now:?}");
    assert_eq!(key_row(&lib, a), keyed("10B", "10B", "10B", false));
    assert!(nothing(&sync(&lib, &["--only", "keys"])));
    lib.scan(); // settled over a rescan too
    assert_eq!(key_row(&lib, b), keyed("8A", "8A", "8A", false));
    // the sync undone: Traktor's keys are back, and the choices wait again
    assert_eq!(undone(&lib.cli(&["sync", "--undo"]).json()), ["keys"]);
    assert_eq!(std::fs::read(&lib.nml).unwrap(), before);
    assert_eq!((key_row(&lib, a), key_row(&lib, b)), (keyed("7A", "7A", "10B", true), keyed("7A", "7A", "8A", true)));
    // changed in Traktor since (9 = A major, 11B): left alone, and to check again
    put("VALUE=\"14\"", "VALUE=\"9\"");
    let out = sync(&lib, &["--only", "keys"]);
    assert!(written(&out).is_empty() && str_of(at(step(&out, "keys"), "note")).starts_with("2 tracks left alone"), "{}", store::pyjson::dumps(&out));
    assert_eq!(key_row(&lib, a), keyed("11B", "11B", "", false));
}

/// With Rekordbox, as with Traktor: a chosen key waits, is previewed, written into KeyID under Rekordbox's own name for it
/// (a djmdKey row that means it in any notation, "3d" for 10B and "Am" for 8A, is used; none is added), settles, and waits again after the undo. A rescan keeps
/// the choice until Rekordbox's key changes.
#[test]
fn key_picks_rekordbox() {
    let lib = library();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    let c = rb_open(&db);
    for (id, name) in [("1", "7A"), ("2", "9A"), ("3", "Am"), ("4", "3d")] {
        rb_insert(&c, "djmdKey", &[("ID", rusqlite::types::Value::Text(id.into())), ("ScaleName", rusqlite::types::Value::Text(name.into()))]);
    }
    c.execute_batch("UPDATE djmdContent SET KeyID = '1'").unwrap();
    drop(c);
    lib.choose_rekordbox(&db);
    let (f, g) = (&lib.files[0], &lib.files[1]);
    let rescan = || { lib.cli(&["scan", lib.music.to_str().unwrap(), "--workers", "1"]); };
    rescan();
    assert_eq!(key_row(&lib, f), keyed("7A", "7A", "", false));
    assert_eq!(decide_key(&lib, f, Some("10B")).0, 200);
    assert_eq!(key_row(&lib, f), keyed("7A", "7A", "10B", true));
    rescan();
    assert_eq!(key_row(&lib, f), keyed("7A", "7A", "10B", true));
    assert_eq!(decide_key(&lib, g, Some("8A")).0, 200);
    let before = std::fs::read(&db).unwrap();
    let prev = sync(&lib, &["--only", "keys", "--dry-run"]);
    assert_eq!(int(at(step(&prev, "keys"), "keys_changed")), 2, "{}", store::pyjson::dumps(&prev));
    assert_eq!(std::fs::read(&db).unwrap(), before);
    assert_eq!(written(&sync(&lib, &["--only", "keys"])), ["keys"]);
    let name = |f: &Path| rb_query(&db, &format!("SELECT k.ScaleName FROM djmdContent c JOIN djmdKey k ON k.ID = c.KeyID \
                                                  WHERE c.FolderPath = '{}'", f.to_str().unwrap().replace('\'', "''"))).remove(0).remove(0);
    assert_eq!((name(f), name(g)), ("3d".to_string(), "Am".to_string()));
    assert_eq!(rb_query(&db, "SELECT count(*) FROM djmdKey").remove(0).remove(0), "4", "no row added");
    assert_eq!(rb_query(&db, "SELECT count(*) FROM djmdKey WHERE ScaleName = 'Am'").remove(0).remove(0), "1", "the one there is used");
    assert_eq!(key_row(&lib, f), keyed("10B", "10B", "10B", false));
    assert!(skipped(&sync(&lib, &["--only", "keys"]), "keys").contains("nothing to write"));
    sync(&lib, &["--undo"]);
    assert_eq!(std::fs::read(&db).unwrap(), before);
    assert_eq!(key_row(&lib, f).3, true, "waits again");
    assert_eq!(decide_key(&lib, f, None).0, 200);
    assert_eq!(decide_key(&lib, f, Some("10B")).0, 200);
    rb_open(&db).execute_batch("UPDATE djmdContent SET KeyID = '2'").unwrap();
    rescan();
    assert_eq!(key_row(&lib, f), keyed("9A", "9A", "", false));
}

#[test]
fn genre_picks_rekordbox() {
    let lib = library();
    lib.scan();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    genre_picks(&lib, &|f| rb_row(&db, f).0);
}

/// With Rekordbox chosen, `sync --copy --nml` copies from that Traktor collection (its help: "path to collection.nml
/// (Traktor; ...)"); it was opened as master.db and Traktor read from the Setup tab's.
#[test]
fn copy_into_rekordbox_reads_the_collection_given() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let other = lib.tmp.0.join("other").join("collection.nml");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    std::fs::write(&other, t.replacen("FILESIZE=\"200\"", "GENRE=\"Dub\" FILESIZE=\"200\"", 1)).unwrap();
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &lib.files, &[], None, &[]);
    lib.choose_rekordbox(&db);
    let out = sync(&lib, &["--copy", "--only", "genres", "--nml", other.to_str().unwrap()]);
    assert_eq!(n(step(&out, "genres"), "genres_changed"), 1, "{}", store::pyjson::dumps(&out));
    assert_eq!(rb_row(&db, &lib.files[0]).0, "Dub");
}

/// A playlist gone from Traktor goes from the copy's "From Traktor" folder too (it stayed for good).
#[test]
fn copy_removes_playlists_gone_from_traktor() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &lib.files, &[], None, &[]);
    lib.choose_rekordbox(&db);
    sync(&lib, &["--copy", "--only", "playlists"]);
    let names = || { let mut v: Vec<String> = rb_query(&db, "SELECT Name FROM djmdPlaylist").into_iter().map(|r| r[0].clone()).collect(); v.sort(); v };
    assert_eq!(names(), ["Chill", "From Traktor (Track Analyzer)"]);
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    assert!(t.contains("NAME=\"Chill\""));
    std::fs::write(&lib.nml, t.replace("NAME=\"Chill\"", "NAME=\"Calm\"")).unwrap();
    let out = sync(&lib, &["--copy", "--only", "playlists"]);
    let p = step(&out, "playlists");
    assert_eq!(list(at(p, "removed")).iter().map(str_of).collect::<Vec<_>>(), ["Chill"], "{}", store::pyjson::dumps(p));
    assert_eq!(names(), ["Calm", "From Traktor (Track Analyzer)"]);
}

/// A track Rekordbox refuses to add (its path is on a row marked deleted) isn't counted as added, and a write that
/// added nothing changed nothing: no backup, nothing for the undo.
#[test]
fn tracks_rekordbox_counts_only_what_went_in() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &lib.files, &[], None, &[]);
    rb_open(&db).execute("UPDATE djmdContent SET rb_local_deleted = 1 WHERE ID = '2'", []).unwrap();
    lib.choose_rekordbox(&db);
    let before = std::fs::read(&db).unwrap();
    let out = sync(&lib, &["--only", "tracks"]);
    let tr = step(&out, "tracks");
    let show = store::pyjson::dumps(tr);
    assert!(n(tr, "added") == 0 && list(at(tr, "not_added")).len() == 1, "{show}");
    assert!(!at(tr, "changed").truthy() && get(tr, "backup").is_none() && list(at(tr, "examples")).is_empty(), "{show}");
    assert!(std::fs::read(&db).unwrap() == before && lib.rb_backups().is_empty());
}

/// Two saved samples with one file name each get a copy in Rekordbox's sampler: the second was mapped to the
/// first's copy and never added. A copy with the same bytes is used again on the next run.
#[test]
fn samples_rekordbox_with_one_name() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    saved_samples(&lib, &lib.tmp.0.join("Samples"));
    let twin = lib.tmp.0.join("More").join("A - Loop 1.wav");
    write_wav(&twin);
    let mut b = std::fs::read(&twin).unwrap();
    b.extend([1, 2]); // other bytes
    std::fs::write(&twin, b).unwrap();
    let c = open_db(lib.data.join("collection.db"));
    c.execute("INSERT INTO saved_sample (file, src_name, start, len) VALUES (?1, 'y.flac', 1.0, 2.0)", [twin.to_str().unwrap()]).unwrap();
    let out = sync(&lib, &["--only", "samples"]);
    assert_eq!(n(step(&out, "samples"), "added"), 3, "{}", store::pyjson::dumps(&out));
    let dir = lib.home.join("Music").join("rekordbox").join("Sampler").join("Track Analyzer loops");
    let mut copies: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    copies.sort();
    assert_eq!(copies, ["A - Loop 1 (2).wav", "A - Loop 1.wav", "B - Loop 2.wav"]);
    let sizes: Vec<u64> = ["A - Loop 1.wav", "A - Loop 1 (2).wav"].iter().map(|f| std::fs::metadata(dir.join(f)).unwrap().len()).collect();
    assert_ne!(sizes[0], sizes[1]);
    assert!(skipped(&sync(&lib, &["--dry-run", "--only", "samples"]), "samples").contains("already in"));
}

/// A second sync with nothing new writes nothing: no new bytes, no backup, and one undo still takes the first back.
/// Traktor's genre Smartlists went to the front of the tree each time, Rekordbox's crates were all made again.
fn sync_twice(lib: &Lib, path: &Path) {
    let before = std::fs::read(path).unwrap();
    let first = sync(lib, &[]);
    assert_eq!(written(&first), ["genres", "crates"], "{}", store::pyjson::dumps(&first));
    let once = std::fs::read(path).unwrap();
    for more in [&["--dry-run"][..], &[]] {
        let again = sync(lib, more);
        assert!(!at(&again, "changed").truthy() && get(&again, "undo").is_none(), "{}", store::pyjson::dumps(&again));
        assert!(written(&again).is_empty() && get(step(&again, "crates"), "list_changes").is_none());
        assert!(str_of(at(step(&again, "genres"), "smartlist_folder")).contains("already up to date"));
        assert!(std::fs::read(path).unwrap() == once);
    }
    assert_eq!(undone(&lib.cli(&["sync", "--undo"]).json()), ["crates", "genres"]);
    assert!(std::fs::read(path).unwrap() == before);
}

#[test]
fn a_second_sync_writes_nothing_traktor() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    sync_twice(&lib, &lib.nml);
    // the same once Traktor has saved the collection: it spells the folders its own way
    sync(&lib, &[]);
    as_traktor_saves(&lib);
    let saved = std::fs::read(&lib.nml).unwrap();
    let again = sync(&lib, &[]);
    assert!(!at(&again, "changed").truthy(), "{}", store::pyjson::dumps(&again));
    assert!(std::fs::read(&lib.nml).unwrap() == saved);
}

/// The collection's playlist tree as Traktor 4 saves it: indented, empty elements closed in their tag, ">" raw.
fn as_traktor_saves(lib: &Lib) {
    let t = std::fs::read_to_string(&lib.nml).unwrap();
    let (head, tree) = t.split_at(t.find("<PLAYLISTS>").unwrap());
    let tree = tree.replace("></SEARCH_EXPRESSION>", "/>").replace("></PRIMARYKEY>", "/>").replace("&gt;", ">")
        .replace("<NODE ", "\n    <NODE ").replace("<ENTRY>", "\n      <ENTRY>").replace("<PRIMARYKEY ", "\n        <PRIMARYKEY ");
    std::fs::write(&lib.nml, format!("{head}{tree}")).unwrap();
}

#[test]
fn a_second_sync_writes_nothing_rekordbox() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    sync_twice(&lib, &db);
}

/// The genres folder's lists follow the files' tags: one for a genre no file has any more goes, and the preview names
/// it. A file that can't be reached keeps its genre's list, and so do the tracks whose genre isn't being written when
/// one is accepted (that left only the accepted genre's list).
fn smartlists_follow_the_tags(lib: &Lib, path: &Path, lists: &dyn Fn() -> Vec<String>) {
    let f = &lib.files;
    for (f, g) in f.iter().zip(["House", "Techno", "Trance"]) {
        set_tag(f, "genre", g);
    }
    let gone = |j: &Json, s: &str| -> Vec<String> {
        get(step(j, s), "smartlists_removed").map_or(vec![], |l| list(l).iter().map(|x| str_of(x).to_string()).collect())
    };
    assert!(gone(&sync(lib, &["--only", "genres"]), "genres").is_empty());
    assert_eq!(lists(), ["House", "Techno", "Trance"]);

    set_tag(&f[2], "genre", "House");
    let before = std::fs::read(path).unwrap();
    let prev = sync(lib, &["--only", "genres", "--dry-run"]);
    assert_eq!(gone(&prev, "genres"), ["Trance"], "{}", store::pyjson::dumps(&prev));
    let text = lib.cli(&["sync", "--only", "genres", "--dry-run"]).out;
    assert!(text.contains("Smartlists to take out (their genre isn't in your files' tags any more): Trance"), "{text}");
    let page = lib.job_json(&["sync", "--only", "genres", "--dry-run", "--json"]); // the page's preview
    let rows = list(at(step(&page, "genres"), "list_changes"));
    assert_eq!(rows.iter().map(|l| ["name", "kind", "do"].map(|k| str_of(at(l, k)))).collect::<Vec<_>>(),
               [["Genres (Track Analyzer) / Trance", "smartlist", "removed"]]);
    assert!(std::fs::read(path).unwrap() == before);

    // the second track's drive is unplugged: its tag can't be read, so its genre's list stays
    let away = f[1].with_extension("away");
    std::fs::rename(&f[1], &away).unwrap();
    for only in [&["traktor", "--smartlists-only", "--no-colors", "--dry-run"][..], &["sync", "--only", "genres", "--json"]] {
        let j = lib.cli(only).json();
        let j = get(&j, "steps").map_or(&j, |s| at(s, "genres"));
        let j = get(j, "rekordbox").unwrap_or(j);
        assert_eq!(list(at(j, "smartlists_removed")).iter().map(str_of).collect::<Vec<_>>(), ["Trance"], "{only:?}");
    }
    std::fs::rename(&away, &f[1]).unwrap();
    assert_eq!(lists(), ["House", "Techno"]);

    let c = open_db(lib.data.join("collection.db"));
    c.execute("UPDATE tracks SET genre = 'Hard Trance', genre_2 = NULL, genre_3 = NULL, my_genre = NULL", []).unwrap();
    drop(c);
    let picked = Json::List(vec![Json::Str(f[2].to_str().unwrap().into())]);
    assert_eq!(lib.web().post("/api/genres/mark", &body(vec![("paths", picked), ("on", Json::Bool(true))])).0, 200);
    let out = sync(lib, &["--only", "genre_picks"]);
    assert!(gone(&out, "genre_picks").is_empty(), "{}", store::pyjson::dumps(&out));
    assert_eq!(lists(), ["Hard Trance", "House", "Techno"]);
    lib.cli(&["sync", "--undo"]);
    assert_eq!(lists(), ["House", "Techno"]);
}

#[test]
fn smartlists_follow_the_tags_traktor() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let nml = lib.nml.clone();
    smartlists_follow_the_tags(&lib, &nml, &|| {
        let t = std::fs::read_to_string(&nml).unwrap();
        regex::Regex::new(r#"TYPE="SMARTLIST" NAME="([^"]*)""#).unwrap().captures_iter(&t).map(|c| c[1].to_string()).collect()
    });
}

#[test]
fn smartlists_follow_the_tags_rekordbox() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    smartlists_follow_the_tags(&lib, &db, &|| {
        rb_query(&db, "SELECT p.Name FROM djmdPlaylist p JOIN djmdPlaylist f ON f.ID = p.ParentID \
                       WHERE f.Name = 'Genres (Track Analyzer)' ORDER BY p.Seq").into_iter().map(|r| r[0].clone()).collect()
    });
}

/// The copy's playlists in Rekordbox: only the ones that differ are made again, each in its place; a new one goes
/// where Traktor has it, and Traktor's order is followed when it changes.
#[test]
fn copy_leaves_playlists_already_the_same() {
    let lib = scanned();
    if skip_if_running() {
        return;
    }
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    let nml = std::fs::read_to_string(&lib.nml).unwrap();
    let s = nml.find("<NODE TYPE=\"PLAYLIST\" NAME=\"Chill\">").unwrap();
    let e = s + nml[s..].find("</NODE>\n").unwrap() + "</NODE>\n".len();
    let key = |i: usize| {
        let k = nml[s..e].match_indices("<ENTRY>").nth(i).unwrap().0 + s;
        nml[k..k + nml[k..].find("</ENTRY>\n").unwrap() + "</ENTRY>\n".len()].to_string()
    };
    let tracks = [key(0), key(1)];
    let set = |lists: &[(&str, &[usize])]| {
        let nodes: String = lists.iter().map(|(n, t)| {
            let entries: String = t.iter().map(|i| tracks[*i].as_str()).collect();
            format!("<NODE TYPE=\"PLAYLIST\" NAME=\"{n}\"><PLAYLIST ENTRIES=\"{}\" TYPE=\"LIST\" UUID=\"u{n}\">{entries}</PLAYLIST>\n</NODE>\n", t.len())
        }).collect();
        let t = format!("{}{nodes}{}", &nml[..s], &nml[e..]);
        std::fs::write(&lib.nml, t.replacen("<SUBNODES COUNT=\"1\">", &format!("<SUBNODES COUNT=\"{}\">", lists.len()), 1)).unwrap();
    };
    // (name, ID) in the folder's order
    let there = || -> Vec<(String, String)> {
        rb_query(&db, "SELECT Name, ID FROM djmdPlaylist WHERE ParentID <> 'root' ORDER BY CAST(Seq AS INTEGER)")
            .into_iter().map(|r| (r[0].clone(), r[1].clone())).collect()
    };
    let names = || there().into_iter().map(|p| p.0).collect::<Vec<_>>();
    let id = |n: &str| there().into_iter().find(|p| p.0 == n).unwrap().1;
    let copy = || {
        let out = sync(&lib, &["--copy", "--only", "playlists"]);
        let p = step(&out, "playlists").clone();
        (at(&p, "changed").truthy(), list(at(&p, "replaced")).iter().map(|v| str_of(v).to_string()).collect::<Vec<_>>())
    };

    set(&[("A", &[0, 1]), ("B", &[0, 1]), ("C", &[1])]);
    assert_eq!(copy(), (true, vec![]));
    assert_eq!(names(), ["A", "B", "C"]);
    let once = std::fs::read(&db).unwrap();
    assert_eq!(copy(), (false, vec![]));
    assert!(std::fs::read(&db).unwrap() == once);

    let (a, c) = (id("A"), id("C"));
    set(&[("A", &[0, 1]), ("B", &[1, 0]), ("C", &[1])]); // the same tracks in another order
    assert_eq!(copy(), (true, vec!["B".to_string()]));
    assert_eq!(names(), ["A", "B", "C"]);
    assert_eq!((id("A"), id("C")), (a, c));
    let b = id("B");
    let in_b = rb_query(&db, &format!("SELECT ContentID FROM djmdSongPlaylist WHERE PlaylistID = '{b}' ORDER BY TrackNo"));
    let in_a = rb_query(&db, &format!("SELECT ContentID FROM djmdSongPlaylist WHERE PlaylistID = '{}' ORDER BY TrackNo", id("A")));
    assert!(in_b.len() == 2 && in_b.iter().rev().eq(in_a.iter()));

    set(&[("N", &[0]), ("A", &[0, 1]), ("M", &[1]), ("B", &[1, 0]), ("C", &[1])]); // two new ones
    assert_eq!(copy(), (true, vec![]));
    assert_eq!(names(), ["N", "A", "M", "B", "C"]);

    set(&[("C", &[1]), ("A", &[0, 1]), ("B", &[1, 0])]); // moved in Traktor, two gone
    assert!(copy().0);
    assert_eq!(names(), ["C", "A", "B"]);
    assert!(!copy().0);
}

/// A Rekordbox newer than the one tested with is noted, as a newer Traktor is: on every write and preview, and on Setup.
#[test]
fn a_newer_rekordbox_is_noted() {
    let lib = scanned();
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &lib.files[..1], &[], None, &[]);
    lib.choose_rekordbox(&db);
    lib.rb_settings(&[]);
    let f = if cfg!(windows) { lib.home.join("AppData").join("Roaming") } else { lib.home.join("Library").join("Application Support") }
        .join("Pioneer").join("rekordbox6").join("rekordbox3.settings");
    let tested = sync(&lib, &["--dry-run", "--only", "tracks"]);
    assert!(get(step(&tested, "tracks"), "untested").is_none());
    std::fs::write(&f, "<PROPERTIES>\n  <VALUE name=\"LaunchedVersion\" val=\"80100\"/>\n</PROPERTIES>\n").unwrap();
    let newer = sync(&lib, &["--dry-run", "--only", "tracks"]);
    assert!(str_of(at(step(&newer, "tracks"), "untested")).contains("Rekordbox 8.1.0 isn't verified"), "{}", store::pyjson::dumps(&newer));
    let st = lib.web().get("/api/setup");
    let v = at(at(at(&st, "dj_app"), "rekordbox"), "version");
    assert_eq!((str_of(at(v, "rekordbox")), str_of(at(v, "untested"))), ("8.1.0", "newer"));
}

/// A key edited by hand goes into Rekordbox as into Traktor, under Rekordbox's own name for it.
#[test]
fn key_edit_into_rekordbox() {
    let lib = library();
    if skip_if_running() {
        return;
    }
    lib.scan();
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    let f = &lib.files[0];
    let out = lib.cli(&["edit", f.to_str().unwrap(), "--key", "4A"]).json();
    assert!(store::pyjson::dumps(at(&out, "traktor")).contains("Key"), "{}", store::pyjson::dumps(&out));
    let got = rb_query(&db, &format!("SELECT k.ScaleName FROM djmdContent c JOIN djmdKey k ON k.ID = c.KeyID WHERE c.FolderPath = '{}'",
                                     f.to_str().unwrap().replace('\'', "''")));
    assert_eq!(got, vec![vec!["Fm".to_string()]]);
    // the same key in another notation stays as it is; a new row is spelled as Rekordbox spells it (flats, but F#)
    let c = rb_open(&db);
    rb_insert(&c, "djmdKey", &[("ID", rusqlite::types::Value::Text("90".into())), ("ScaleName", rusqlite::types::Value::Text("9m".into()))]);
    c.execute_batch("UPDATE djmdContent SET KeyID = '90'").unwrap();
    drop(c);
    let out = lib.cli(&["edit", f.to_str().unwrap(), "--key", "4A"]).json();
    assert!(!store::pyjson::dumps(at(&out, "traktor")).contains("Key"), "{}", store::pyjson::dumps(&out));
    lib.cli(&["edit", f.to_str().unwrap(), "--key", "4B"]);
    let got = rb_query(&db, &format!("SELECT k.ScaleName FROM djmdContent c JOIN djmdKey k ON k.ID = c.KeyID WHERE c.FolderPath = '{}'",
                                     f.to_str().unwrap().replace('\'', "''")));
    assert_eq!(got, vec![vec!["Ab".to_string()]]);
}
