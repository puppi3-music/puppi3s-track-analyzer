//! Scan → tag → write into Traktor → undo, on the made-up library, as you'd run them (tests/test_traktor_write.py
//! ported, docs/RUST-tests.md). Not named traktor_write: its test binary (traktor_write-<hash>) was "Traktor" to the
//! running check (pgrep's traktor.*, tasklist's traktor*.exe) on Linux and Windows, so writes were refused or skipped.

mod common;
use common::*;
use std::collections::BTreeSet;

fn scanned(lib: &Lib) -> BTreeSet<String> {
    let con = lib.db();
    let mut st = con.prepare("SELECT path FROM tracks").unwrap();
    st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(Result::unwrap).collect()
}

fn paths(files: &[std::path::PathBuf]) -> BTreeSet<String> {
    files.iter().map(|f| f.to_str().unwrap().to_string()).collect()
}

/// A worker process that dies (the system killing it for memory) loses only its own track: the pool starts another
/// one for the tracks left. Before, two workers both dying ended the scan as if it had finished, the third track
/// never analysed and never said (docs/notes/bugs.md).
#[test]
fn tracks_left_when_every_worker_died_are_still_analysed() {
    let lib = library();
    let names: Vec<String> = lib.files.iter().map(|f| f.file_name().unwrap().to_str().unwrap().to_string()).collect();
    // the first two tracks a scan hands out (path order) end their worker
    let die = |n: &str| names[..2].contains(&n.to_string());
    let table: Vec<(String, store::pyjson::Json)> = TRACKS.iter().map(|(_, n, g, c)| {
        let mut v = vec![store::pyjson::Json::Str(g.to_string()), store::pyjson::Json::Str(c.to_string())];
        if die(n) {
            v.push(store::pyjson::Json::Str("die".into()));
        }
        (n.to_string(), store::pyjson::Json::List(v))
    }).collect();
    std::fs::write(lib.tmp.0.join("stand-in.json"), store::pyjson::dumps(&store::pyjson::Json::Object(table))).unwrap();
    let out = lib.cli(&["scan", lib.music.to_str().unwrap(), "--workers", "2", "--nml", lib.nml.to_str().unwrap()]);
    assert!(out.out.contains("\"analyzed\": 3") && out.out.contains("\"errors\": 2"), "{}\n{}", out.out, out.err);
    let con = lib.db();
    let rows: Vec<(String, Option<String>)> = con.prepare("SELECT path, error FROM tracks ORDER BY path").unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
    assert_eq!(rows.len(), 3, "{rows:?}");
    for (p, e) in rows {
        let name = std::path::Path::new(&p).file_name().unwrap().to_str().unwrap().to_string();
        if die(&name) {
            assert!(e.as_deref().is_some_and(|e| e.starts_with("RuntimeError: the worker process stopped")), "{p}: {e:?}");
        } else {
            assert_eq!(e, None, "{p}");
        }
    }
}

/// Sets a file's date, `days` after one long ago.
fn date(f: &std::path::Path, days: u64) {
    std::fs::File::options().write(true).open(f).unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + days * 86400)).unwrap();
}

/// {file's name: (its row's genre, title, whether its size and date are the file's)}.
fn rows_of(lib: &Lib) -> std::collections::BTreeMap<String, (String, Option<String>, bool)> {
    let con = lib.db();
    let mut st = con.prepare("SELECT path, filename, genre, title, size, mtime FROM tracks").unwrap();
    st.query_map([], |r| {
        let now = library::collection::stat(&r.get::<_, String>(0)?).unwrap();
        Ok((r.get(1)?, (r.get(2)?, r.get(3)?, (r.get(4)?, r.get(5)?) == now)))
    }).unwrap().map(Result::unwrap).collect()
}

/// A scan analyses again only a file whose sound changed: not one with a new date, or new tags. Their rows and cached
/// analysis follow the file. The sound counts even when the size is the same.
#[test]
fn only_a_changed_sound_is_analysed_again() {
    let lib = library();
    let [a, b, c] = &lib.files[..3] else { panic!() };
    let name = |f: &std::path::Path| f.file_name().unwrap().to_str().unwrap().to_string();
    write_flac(c, 330.0, 2.0);
    let size = c.metadata().unwrap().len();
    lib.files.iter().for_each(|f| date(f, 0));
    lib.scan();
    let mark = || rusqlite::Connection::open(lib.data.join("collection.db")).unwrap()
        .execute_batch("UPDATE tracks SET genre = 'Kept'").unwrap(); // an analysis would put the stand-in's back
    mark();
    cache_put(&lib.data, a, &[0.5; 4]);
    date(a, 1);
    set_tag(b, "title", "Another title");
    date(b, 2);
    write_flac(c, 550.0, 2.0);
    date(c, 3);
    assert_eq!(c.metadata().unwrap().len(), size);
    let out = lib.scan();
    assert!(out.out.contains("\"analyzed\": 1"), "{}\n{}", out.out, out.err);
    assert!(out.err.contains("2 files have the same sound"), "{}", out.err);
    let r = rows_of(&lib);
    assert_eq!((r[&name(a)].0.as_str(), r[&name(b)].0.as_str()), ("Kept", "Kept"));
    assert_ne!(r[&name(c)].0, "Kept");
    assert_eq!(r[&name(b)].1.as_deref(), Some("Another title"));
    assert!(r.values().all(|x| x.2), "{r:?}");
    let keys: Vec<String> = rusqlite::Connection::open(lib.data.join("cache.db")).unwrap().prepare("SELECT k FROM emb").unwrap()
        .query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(keys, [store::cache_key(a.to_str().unwrap(), CACHE_VERSION).unwrap()]);
    // nothing left to do, and the changed one's new sound is what counts from now on
    assert!(!lib.scan().out.contains("this_run"));
    mark();
    date(c, 4);
    assert!(!lib.scan().out.contains("this_run"));
    assert_eq!(rows_of(&lib)[&name(c)].0, "Kept");
}

/// A library scanned before there were fingerprints: they're saved on the next scan, without analysing. A file that has
/// a new date by then isn't analysed either, when its size is the same; one with another size is.
#[test]
fn a_track_without_a_fingerprint_gets_one() {
    let lib = library();
    let [a, b, _] = &lib.files[..3] else { panic!() };
    let sql = |s: &str| rusqlite::Connection::open(lib.data.join("collection.db")).unwrap().execute_batch(s).unwrap();
    let analysed = |out: &Out, n: usize| assert!(if n == 0 { !out.out.contains("this_run") } else { out.out.contains(&format!("\"analyzed\": {n}")) },
                                                 "{n}: {}\n{}", out.out, out.err);
    lib.scan();
    sql("DROP TABLE audio_print");
    let out = lib.scan();
    assert!(out.err.contains("Saving audio fingerprints for 3 files"), "{}", out.err);
    analysed(&out, 0);
    sql("DROP TABLE audio_print");
    date(a, 1);
    write_flac(b, 330.0, 2.5);
    date(b, 1);
    analysed(&lib.scan(), 1);
    // from here on the sound is compared, the one let in by its size too
    let (size, n) = (a.metadata().unwrap().len(), lib.db().query_row("SELECT COUNT(*) FROM audio_print", [], |r| r.get::<_, i64>(0)).unwrap());
    assert_eq!(n, 3);
    let mut bytes = std::fs::read(a).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 1;
    std::fs::write(a, bytes).unwrap();
    date(a, 2);
    assert_eq!(a.metadata().unwrap().len(), size);
    analysed(&lib.scan(), 1);
    // a row analysed by something that doesn't know of fingerprints: its saved one no longer counts
    sql("UPDATE tracks SET scanned_at = '2030-01-01 00:00'");
    analysed(&lib.scan(), 0);
    date(a, 3);
    analysed(&lib.scan(), 0);
    let all = lib.cli(&["scan", lib.music.to_str().unwrap(), "--rescan", "--workers", "1", "--nml", lib.nml.to_str().unwrap()]);
    analysed(&all, 3);
}

fn wait_for(seconds: u64, mut cond: impl FnMut() -> bool) -> bool {
    let t = std::time::Instant::now();
    while t.elapsed() < std::time::Duration::from_secs(seconds) {
        if cond() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// The stand-in table with these seconds per track (path order), as genre, colour, seconds.
fn stand_in_seconds(lib: &Lib, seconds: &[f64]) {
    use store::pyjson::Json;
    let mut names: Vec<(String, &str, &str)> = lib.files.iter().map(|f| {
        let n = f.file_name().unwrap().to_str().unwrap();
        let (_, _, g, c) = TRACKS.iter().find(|t| t.1 == n).unwrap();
        (f.to_str().unwrap().to_string(), *g, *c)
    }).collect();
    names.sort();
    let table = names.iter().zip(seconds).map(|((f, g, c), s)| {
        (std::path::Path::new(f).file_name().unwrap().to_str().unwrap().to_string(),
         Json::List(vec![Json::Str(g.to_string()), Json::Str(c.to_string()), Json::Float(*s)]))
    }).collect();
    std::fs::write(lib.tmp.0.join("stand-in.json"), store::pyjson::dumps(&Json::Object(table))).unwrap();
}

/// An error in the scan loop (here collection.db locked by another program when the first result is saved) stops
/// the workers at once. Before, the scan waited for every track left (a minute here; Python's pool.close() and
/// join() did the same) before saying anything.
#[test]
fn a_scan_error_stops_the_workers_at_once() {
    use std::io::Read;
    use std::sync::{Arc, Mutex};
    let lib = library();
    stand_in_seconds(&lib, &[1.0, 1.0, 60.0]);
    let start = std::time::Instant::now();
    let mut child = lib.command(&["scan", lib.music.to_str().unwrap(), "--workers", "2", "--nml", lib.nml.to_str().unwrap()])
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    let err = Arc::new(Mutex::new(String::new()));
    let mut stderr = child.stderr.take().unwrap();
    let e2 = err.clone();
    let reader = std::thread::spawn(move || {
        let mut b = [0u8; 4096];
        while let Ok(n) = stderr.read(&mut b) {
            if n == 0 {
                break;
            }
            e2.lock().unwrap().push_str(&String::from_utf8_lossy(&b[..n]));
        }
    });
    assert!(wait_for(60, || err.lock().unwrap().contains("Using 2 workers")), "{}", err.lock().unwrap());
    let lock = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap();
    lock.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let st = child.wait().unwrap();
    let took = start.elapsed();
    drop(lock);
    reader.join().unwrap();
    let err = err.lock().unwrap().clone();
    assert_eq!(st.code(), Some(1), "{err}");
    assert!(err.contains("database is locked"), "{err}");
    assert!(took < std::time::Duration::from_secs(40), "the scan took {took:?}: it waited for the 60 s track\n{err}");
}

#[test]
fn scan_finds_the_tracks_traktor_has() {
    let lib = library();
    lib.scan();
    let got = scanned(&lib);
    assert_eq!(got, paths(&lib.files)); // the recording is left out (Traktor Settings.tsi)
    // Traktor's paths and the scan's are the same strings, so every track matches
    let in_nml: BTreeSet<String> = lib.entries().into_iter().map(|(p, _)| p).collect();
    assert!(got.is_subset(&in_nml));
}

#[test]
fn write_into_traktor_and_undo() {
    let lib = library_alone();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    let mut tk = FakeTraktor::new(&lib.tmp.0);
    lib.scan();
    let told = |out: &Json| list(at(out, "track_changes")).iter().filter(|t| store::pyjson::dumps(t).contains(r#""field": "genre""#)).count();
    assert_eq!(told(&lib.job_json(&["tag", "--multi"])), TRACKS.len()); // as the page's "Write genres into your files' tags"
    let nml = &lib.nml;
    let before = std::fs::read(nml).unwrap();

    let out = lib.job_json(&["traktor", "--dry-run"]);
    assert_eq!(told(&out), TRACKS.len()); // the preview lists every one
    assert!(list(at(&out, "list_changes")).iter().all(|l| str_of(at(l, "do")) == "new" && str_of(at(l, "kind")) == "smartlist"));
    assert_eq!(int(at(&out, "matched_scanned_tracks")), TRACKS.len() as i64);
    assert_eq!(int(at(&out, "genres_updated")), TRACKS.len() as i64);
    assert_eq!(int(at(&out, "colours_set")), TRACKS.len() as i64);
    assert_eq!(std::fs::read(nml).unwrap(), before);

    let out = lib.cli(&["traktor"]).json();
    assert_eq!(at(&out, "changed"), &Json::Bool(true));
    let after = lib.entries();
    for (f, (_, _, genre, colour)) in lib.files.iter().zip(TRACKS) {
        assert_eq!(attr(info_of(&after, f), "GENRE"), Some(genre));
        assert_eq!(attr(info_of(&after, f), "COLOR"), Some(traktor_colour(colour).to_string().as_str()));
    }
    assert_eq!(attr(info_of(&after, &lib.recording), "GENRE"), None);
    let text = std::fs::read_to_string(nml).unwrap();
    assert!(text.contains("東京 Night - ナイト.flac") && text.contains("Été")); // names kept, in UTF-8
    assert!(!text.contains("\r\n")); // Traktor writes LF; so do we
    let doc = library::xml::parse(text.as_bytes()).unwrap();
    let lists: BTreeSet<&str> = doc.iter(doc.root, "NODE").into_iter()
        .filter(|&n| doc.els[n].get("TYPE") == Some("SMARTLIST")).filter_map(|n| doc.els[n].get("NAME")).collect();
    for g in ["Deep House", "Progressive House", "Tech House", "Trance"] {
        assert!(lists.contains(g), "no smart playlist {g}: {lists:?}");
    }
    assert!(std::fs::read_dir(nml.parent().unwrap()).unwrap()
        .any(|e| e.unwrap().file_name().to_string_lossy().starts_with(BACKUP_PREFIX)));

    // Traktor open: every write and the undo refuse, and nothing changes
    let written = std::fs::read(nml).unwrap();
    tk.start();
    for args in [&["traktor"][..], &["traktor", "--undo"]] {
        let r = lib.run(args);
        assert!(r.code != 0 && r.both().contains("Traktor is running"), "{args:?}: {}", r.both());
    }
    assert_eq!(std::fs::read(nml).unwrap(), written);

    // closed again: the undo puts back the collection byte for byte
    tk.stop();
    lib.cli(&["traktor", "--undo"]);
    assert_eq!(std::fs::read(nml).unwrap(), before);

    // Traktor saved the collection after our write: the undo refuses, --force (the page's "Undo anyway") restores
    lib.cli(&["traktor"]);
    let saved = String::from_utf8(std::fs::read(nml).unwrap()).unwrap()
        .replacen("MODIFIED_TIME=\"40000\"", "MODIFIED_TIME=\"40001\"", 1);
    std::fs::write(nml, saved).unwrap();
    let r = lib.run(&["traktor", "--undo"]);
    assert!(r.code != 0 && r.both().contains("--force"), "{}", r.both());
    lib.cli(&["traktor", "--undo", "--force"]);
    assert_eq!(std::fs::read(nml).unwrap(), before);
}

/// `traktor --genres-from-analysis` (the page's "only in Traktor"): the files' tags stay as they were.
#[test]
fn genres_only_in_traktor() {
    let lib = library();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    lib.scan();
    set_manual_genre(&lib, &lib.files[2], "My Own Genre"); // set by hand: goes in as typed
    let before = std::fs::read(&lib.nml).unwrap();
    let files: Vec<Vec<u8>> = lib.files.iter().map(|f| std::fs::read(f).unwrap()).collect();

    let out = lib.cli(&["traktor", "--genres-from-analysis"]).json();
    assert_eq!(int(at(&out, "genres_updated")), TRACKS.len() as i64);
    let after = lib.entries();
    assert_eq!(attr(info_of(&after, &lib.files[0]), "GENRE"), Some(TRACKS[0].2)); // both genres, as tag --multi picks them
    assert_eq!(attr(info_of(&after, &lib.files[1]), "GENRE"), Some(TRACKS[1].2));
    assert_eq!(attr(info_of(&after, &lib.files[2]), "GENRE"), Some("My Own Genre"));
    let now: Vec<Vec<u8>> = lib.files.iter().map(|f| std::fs::read(f).unwrap()).collect();
    assert!(now == files, "a file was touched");
    lib.cli(&["traktor", "--undo"]);
    assert_eq!(std::fs::read(&lib.nml).unwrap(), before);
}

/// A fresh library's first scan scores hype (it used to wait for `hype`, leaving the column empty); a scan with
/// nothing new leaves the scores as they are, unless there are none yet. Three tracks are too few to score (20), so
/// the scorer's "(hype not scored: …)" line shows each time it was asked (pytest counted calls of a stand-in).
#[test]
fn first_scan_scores_hype() {
    let lib = library();
    let asked = |o: &Out| o.err.contains("(hype not scored: Need at least 20 scanned tracks");
    let set = |lib: &Lib, v: Option<i64>| {
        let con = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap();
        con.execute("UPDATE tracks SET hype = ?1", [v]).unwrap();
    };
    assert!(asked(&lib.scan()));
    set(&lib, Some(5));
    let o = lib.scan(); // nothing new and hype already there: left as it is
    assert!(!asked(&o), "{}", o.err);
    set(&lib, None);
    assert!(asked(&lib.scan())); // nothing new, but no hype yet: scored
}

/// collection.set_manual(path, "genre", value): the hand value in `manual`, the columns it replaced kept in `was`,
/// without holding it (`edit --genre` holds it too, and the writers then leave the track alone).
fn set_manual_genre(lib: &Lib, path: &std::path::Path, value: &str) {
    let con = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap();
    let p = path.to_str().unwrap();
    con.execute("CREATE TABLE IF NOT EXISTS manual (path TEXT, field TEXT, value TEXT, was TEXT, at TEXT, \
                 PRIMARY KEY (path, field))", []).unwrap();
    let was: (Option<String>, Option<String>) = con
        .query_row("SELECT genre, my_genre FROM tracks WHERE path=?1", [p], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    let was = Json::List([was.0, was.1].into_iter().map(|v| v.map_or(Json::Null, Json::Str)).collect());
    con.execute("INSERT INTO manual VALUES (?1, 'genre', ?2, ?3, '2026-12-03 12:00')",
                [p, value, &store::pyjson::dumps(&was)]).unwrap();
    con.execute("UPDATE tracks SET genre=?1, my_genre=?1 WHERE path=?2", [value, p]).unwrap();
}

/// Straight from one tempo view to another (the page's "Switch Traktor to 165 BPM…"): one write whose preview shows
/// what really changes, and its undo (`tempo load --previous`) back to the view before, as it was; then back to normal,
/// as it was before any view. A plain load while a view is loaded points to the page's buttons.
#[test]
fn switch_between_tempo_views_and_back() {
    let lib = library();
    lib.scan();
    let first = lib.files[0].to_str().unwrap();
    for (b, genre) in [("145", "Techno"), ("165", "Trance")] {
        lib.cli(&["tempo", "scan", "--bpm", b, "--workers", "1"]);
        let c = rusqlite::Connection::open(lib.data.join(format!("at-{b}")).join("collection.db")).unwrap();
        c.execute("UPDATE tracks SET genre = NULL, genre_2 = NULL, genre_3 = NULL, hype = NULL, color_position = 2.0, \
                   native_color_position = 2.0", []).unwrap();
        assert_eq!(c.execute("UPDATE tracks SET genre = ?1 WHERE path = ?2", [genre, first]).unwrap(), 1);
    }
    let read = || std::fs::read_to_string(&lib.nml).unwrap();
    let genre = || attr(info_of(&lib.entries(), &lib.files[0]), "GENRE").map(str::to_string);
    let state = || store::pyjson::loads(&std::fs::read_to_string(lib.data.join("tempo-loaded.json")).unwrap()).unwrap();
    let original = read();
    lib.cli(&["tempo", "load", "--bpm", "145"]);
    let at145 = read();
    assert_eq!(genre().as_deref(), Some("Techno"));

    let r = lib.run(&["tempo", "load", "--bpm", "165"]);
    assert!(r.code != 0 && r.both().contains("Switch Traktor back to normal… on the Tempo view tab")
            && r.both().contains("Switch Traktor to 165 BPM…") && !r.both().contains("dj-track-analyzer tempo"), "{}", r.both());

    let pre = lib.job_json(&["tempo", "load", "--bpm", "165", "--switch", "--dry-run"]);
    let show = store::pyjson::dumps(&pre);
    assert_eq!(str_of(at(&pre, "switched")), "145 BPM view → 165 BPM view", "{show}");
    assert!(matches!(at(&pre, "changed"), Json::Bool(true)) && show.contains("Trance"), "{show}");
    assert_eq!(read(), at145, "a preview writes nothing");

    lib.cli(&["tempo", "load", "--bpm", "165", "--switch"]);
    let at165 = read();
    assert_eq!(genre().as_deref(), Some("Trance"));
    assert!(at165.contains("Genres @165 (Track Analyzer)") && !at165.contains("Genres @145 (Track Analyzer)"));
    let st = state();
    assert_eq!((num(at(&st, "bpm")), list(at(&st, "previous")).iter().map(num).collect::<Vec<_>>()), (165.0, vec![145.0]));

    lib.cli(&["tempo", "load", "--previous"]);
    assert_eq!(read(), at145, "the switch's undo: the 145 BPM view as it was");
    assert!(get(&state(), "previous").is_none());
    let r = lib.run(&["tempo", "load", "--previous"]);
    assert!(r.code != 0 && r.both().contains("wasn't switched to from another view"), "{}", r.both());

    lib.cli(&["tempo", "native"]);
    assert_eq!(read(), original);
}

/// The tempo view loaded, then collection.nml moved (another computer, another folder): switching back finds it
/// through the collection chosen on the Setup tab, and the normal writers still see the view there.
#[test]
fn switch_back_after_the_collection_moved() {
    let lib = library();
    let folder = "Genres @165 (Track Analyzer)";
    let moved = lib.tmp.0.join("Traktor 4.4.2").join("collection.nml");
    std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
    let node = format!("<NODE TYPE=\"FOLDER\" NAME=\"{folder}\"><SUBNODES COUNT=\"0\"></SUBNODES></NODE>\n");
    let text = std::fs::read_to_string(&lib.nml).unwrap();
    let root = "<NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"1\">";
    assert!(text.contains(root));
    std::fs::write(&moved, text.replacen(root, &format!("<NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"2\">{node}"), 1))
        .unwrap();
    let gone = lib.tmp.0.join("gone").join("collection.nml");
    let state = Json::Object(vec![("bpm".into(), Json::Float(165.0)), ("collection".into(), Json::Str(gone.to_str().unwrap().into())),
                                  ("tracks".into(), Json::Object(vec![]))]);
    std::fs::create_dir_all(&lib.data).unwrap();
    std::fs::write(lib.data.join("tempo-loaded.json"), store::pyjson::dumps(&state)).unwrap();

    let r = lib.run(&["tempo", "native"]); // the found collection isn't the view's: says where to choose it
    assert!(r.code != 0 && r.both().contains("Setup tab"), "{}", r.both());

    let setting = Json::Object(vec![("traktor_collection".into(), Json::Str(moved.to_str().unwrap().into()))]);
    std::fs::write(lib.data.join("settings.json"), store::pyjson::dumps(&setting)).unwrap();
    let r = lib.run(&["traktor"]);
    assert!(r.code != 0 && r.both().contains("165 BPM view is loaded"), "{}", r.both());
    lib.cli(&["tempo", "native"]);
    assert!(!std::fs::read_to_string(&moved).unwrap().contains(folder));
    assert!(!lib.data.join("tempo-loaded.json").exists());
}

/// Traktor and Rekordbox are the source of truth: a track taken out of them goes, though its file is still there,
/// unless it's under a folder being scanned or an app that's here couldn't be read (1.5.0's #89,
/// test_track_taken_out_of_traktor_is_forgotten; its `colors apply` leg needs a trained colour model, so it isn't run).
#[test]
fn track_taken_out_of_traktor_is_forgotten() {
    let lib = library();
    let nml = lib.nml.to_str().unwrap();
    let traktor_scan = || lib.cli(&["scan", "--traktor", "--workers", "1", "--nml", nml]);
    traktor_scan();
    let taken_out = lib.files[0].to_str().unwrap().to_string();
    assert!(scanned(&lib).contains(&taken_out));
    let mut kept = lib.files[1..].to_vec();
    kept.push(lib.recording.clone());
    std::fs::write(&lib.nml, collection_nml(&kept, &lib.files[1..2])).unwrap();
    lib.cli(&["scan", lib.music.to_str().unwrap(), "--traktor", "--workers", "1", "--nml", nml]);
    assert!(scanned(&lib).contains(&taken_out)); // under the scanned folder: still a track of yours

    // Rekordbox chosen in Setup but its master.db can't be read: it may hold the track
    let db = lib.tmp.0.join("rekordbox").join("master.db");
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    std::fs::write(&db, b"not a database").unwrap();
    let settings = lib.data.join("settings.json");
    std::fs::create_dir_all(&lib.data).unwrap();
    library::find::choose_database(&settings, Some(db.to_str().unwrap())).unwrap();
    let out = traktor_scan();
    assert!(out.err.contains("Scan: Rekordbox left out (Couldn't read Rekordbox's database"), "{}", out.err);
    assert!(out.err.contains("Keeping tracks that are in none of your DJ apps this time: Rekordbox couldn't be read"),
            "{}", out.err);
    assert!(scanned(&lib).contains(&taken_out));

    library::find::choose_database(&settings, None).unwrap();
    let out = traktor_scan();
    assert!(out.err.contains("Removed 1 entries for files that no longer exist or are no longer in your DJ apps"),
            "{}", out.err);
    let left = scanned(&lib);
    assert!(!left.contains(&taken_out) && lib.files[0].exists());
    assert!(paths(&lib.files[1..]).is_subset(&left));
}

/// A track on a drive that isn't plugged in stays in the scan; one whose drive is there but the file isn't goes.
#[cfg(windows)]
#[test]
fn unplugged_drive_keeps_its_tracks() {
    let lib = library();
    lib.scan();
    let free = "QRSTUVWXYZ".chars().find(|d| !std::path::Path::new(&format!("{d}:\\")).exists()).unwrap();
    let unplugged = format!("{free}:\\DJ\\Track on a USB stick.flac");
    let deleted = lib.music.parent().unwrap().join("elsewhere").join("deleted.flac"); // outside the scanned folder
    let deleted = deleted.to_str().unwrap().to_string();
    {
        let con = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap();
        for p in [&unplugged, &deleted] {
            con.execute("INSERT INTO tracks (path, type) VALUES (?1, 'track')", [p]).unwrap();
        }
    }
    lib.scan();
    let left = scanned(&lib);
    assert!(left.contains(&unplugged)); // its drive isn't there: unplugged, kept
    assert!(!left.contains(&deleted)); // its drive is there, the file isn't: gone
}
