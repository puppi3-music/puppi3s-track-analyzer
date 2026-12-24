//! Scan → tag → write into Traktor → undo, on the made-up library, as you'd run them (tests/test_traktor_write.py
//! ported, docs/RUST-tests.md). Not named traktor_write: its test binary (traktor_write-<hash>) was "Traktor" to the
//! running check (pgrep's traktor.*, tasklist's traktor*.exe) on Linux and Windows, so writes were refused or skipped.

use crate::common;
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

/// A Traktor folder outside the test's home stays out of reach, also where Windows' Documents is in OneDrive: the suite
/// once wrote into a real collection that way (docs/notes/bugs.md).
#[test]
fn a_test_never_finds_your_own_traktor() {
    let lib = library();
    let docs = lib.tmp.0.join("OneDrive").join("Documents");
    let own = docs.join("Native Instruments").join("Traktor 99.0.0").join("collection.nml"); // newer: it would win
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::copy(&lib.nml, &own).unwrap();
    let uses = |env: &[(&str, &std::path::Path)]| {
        let mut c = lib.command(&["scan", lib.music.to_str().unwrap(), "--workers", "1"]);
        for (k, v) in env {
            c.env(k, v);
        }
        assert!(c.output().unwrap().status.success());
        let r = lib.command(&["traktor"]).envs(env.iter().copied()).output().unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    };
    let (before, ours) = (std::fs::read(&own).unwrap(), std::fs::read(&lib.nml).unwrap());
    let one = lib.tmp.0.join("OneDrive");
    uses(&[("OneDrive", &one), ("OneDriveConsumer", &one), ("OneDriveCommercial", &one)]);
    assert!(std::fs::read(&own).unwrap() == before, "the collection outside the test's home was written");
    assert_eq!(std::fs::read_dir(own.parent().unwrap()).unwrap().count(), 1, "a backup beside it");
    assert!(std::fs::read(&lib.nml).unwrap() != ours, "the test's own wasn't");
    // and the variable is what decides: pointed there, the same command writes that one
    uses(&[("DJTA_DOCUMENTS", &docs)]);
    assert!(std::fs::read(&own).unwrap() != before);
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
    let mark = || open_db(lib.data.join("collection.db"))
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
    let keys: Vec<String> = open_db(lib.data.join("cache.db")).prepare("SELECT k FROM emb").unwrap()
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
    let sql = |s: &str| open_db(lib.data.join("collection.db")).execute_batch(s).unwrap();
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

/// Rows as an analysis leaves them in a cache.db (`data`: the data folder or a tempo view's) for a file of this length;
/// `scores`: how many styles the model files name (EffNet's, MAEST's).
fn cache_whole(data: &std::path::Path, path: &std::path::Path, ver: &str, seconds: f64, scores: (usize, usize)) {
    let mut c = Sqlite::open(&data.join("cache.db"));
    store::ensure_schema(&mut c, ver).unwrap();
    let p = path.to_str().unwrap();
    store::emb_put(&mut c, p, ver, seconds, &[0; 16], &vec![0; 4 * scores.0]).unwrap();
    store::deep_put(&mut c, p, ver, Some(&[0; 4]), &Json::Object(vec![]), None, None, Some(&vec![0; 4 * scores.1])).unwrap();
    store::Sql::commit(&mut c).unwrap();
}

/// A file replaced by other audio of the same length has nothing left in the cache to take for its own, whichever key it
/// was moved to before the scan (`regenre` finds it by its length); one with a new date or new tags keeps all of it.
#[test]
fn a_replaced_files_cached_analysis_is_dropped() {
    let lib = library();
    let [a, b, c] = &lib.files[..3] else { panic!() };
    lib.scan();
    lib.files.iter().for_each(|f| cache_whole(&lib.data, f, CACHE_VERSION, 3.0, (4, 4)));
    date(a, 1);
    set_tag(b, "title", "Another title");
    date(b, 2);
    write_flac(c, 550.0, 3.0);
    date(c, 3);
    let key = store::cache_key(c.to_str().unwrap(), CACHE_VERSION).unwrap();
    open_db(lib.data.join("cache.db"))
        .execute_batch(&format!("UPDATE emb SET k='{key}' WHERE path='{0}'; UPDATE deep SET k='{key}' WHERE path='{0}'", c.to_str().unwrap()))
        .unwrap(); // as regenre leaves it
    let out = lib.scan();
    assert!(out.out.contains("\"analyzed\": 1"), "{}\n{}", out.out, out.err);
    assert_eq!([a, b, c].map(|f| cache_rows(&lib.data, f)), [(1, 1), (1, 1), (0, 0)]);
}

/// A tempo view's scan keeps a file with a new date or new tags, and analyses one replaced by other audio of the same
/// length and BPM again; also when the view is from before it saved fingerprints.
#[test]
fn a_tempo_view_sees_a_replaced_file() {
    for old_view in [false, true] {
        let lib = library();
        let [a, b, c] = &lib.files[..3] else { panic!() };
        lib.files.iter().for_each(|f| date(f, 0));
        lib.scan();
        two_genres(&lib);
        std::fs::write(lib.data.join("models").join("discogs-maest-30s-pw-519l-2.json"), r#"{"classes": ["Electronic---House", "Electronic---Techno"]}"#).unwrap();
        let view = lib.data.join("at-145");
        let scan = || lib.cli(&["tempo", "scan", "--bpm", "145", "--workers", "1"]);
        scan();
        let vdb = open_db(view.join("collection.db"));
        let src = |f: &std::path::Path| vdb.query_row("SELECT source_bpm FROM tracks WHERE path=?1", [f.to_str().unwrap()],
                                                      |r| r.get::<_, f64>(0)).unwrap();
        let version = format!("{CACHE_VERSION}|tempo-145|r2c6cf-rms"); // colors.rs view_version
        lib.files.iter().for_each(|f| cache_whole(&view, f, &version, 3.0 * src(f) / 145.0, (2, 2)));
        let out = scan();
        assert!(!out.out.contains("this_run"), "{}\n{}", out.out, out.err);
        if old_view {
            // the normal scan's fingerprints, from before the view, are what there is to go by
            vdb.execute_batch("DROP TABLE audio_print").unwrap();
            open_db(lib.data.join("collection.db"))
                .execute_batch("UPDATE tracks SET scanned_at = '2025-01-01 00:00'; UPDATE audio_print SET scanned_at = '2025-01-01 00:00'").unwrap();
        }
        date(a, 1);
        set_tag(b, "title", "A title long enough to give the file another size, whatever padding its tags have left over".repeat(100).as_str());
        date(b, 2);
        write_flac(c, 550.0, if old_view { 3.1 } else { 3.0 }); // no fingerprint: the same size counts as the same sound
        date(c, 3);
        lib.scan();
        let out = scan();
        assert!(out.out.contains("\"analysed\": 1"), "{old_view}: {}\n{}", out.out, out.err);
        assert!(out.err.contains("2 files changed on disk"), "{}", out.err);
        assert_eq!(out.err.contains("another sound now"), !old_view, "{}", out.err);
        if !old_view {
            assert_eq!([a, b, c].map(|f| cache_rows(&view, f)), [(1, 1), (1, 1), (0, 0)]);
        }
        cache_whole(&view, c, &version, 3.0 * src(c) / 145.0, (2, 2));
        assert!(!scan().out.contains("this_run")); // nothing left to do
    }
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
    let lock = open_db(lib.data.join("collection.db"));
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

/// Traktor saves a recording elsewhere when its Recordings folder's drive isn't there (seen 2026-12-21: in /Users/Shared).
/// It's still in Traktor's `_RECORDINGS` list, so the scan leaves it out wherever it is, and a result from before goes.
#[test]
fn a_recording_traktor_lists_is_left_out_wherever_it_is() {
    let lib = library();
    let tk = lib.nml.parent().unwrap();
    std::fs::write(tk.join("Traktor Settings.tsi"), settings_tsi(&lib.tmp.0.join("1TB").join("Recordings"), &lib.music.join("Samples")))
        .unwrap();
    let loc = location(&lib.recording);
    let list = format!("<NODE TYPE=\"PLAYLIST\" NAME=\"_RECORDINGS\"><PLAYLIST ENTRIES=\"1\" TYPE=\"LIST\" UUID=\"1\">\
                        <ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"{}\"></PRIMARYKEY>\n</ENTRY>\n</PLAYLIST>\n</NODE>\n</SUBNODES>",
                       esc(&format!("{}{}{}", loc[2].1, loc[0].1, loc[1].1)));
    std::fs::write(&lib.nml, std::fs::read_to_string(&lib.nml).unwrap().replacen("</SUBNODES>", &list, 1)).unwrap();
    let mut all = lib.files.clone();
    all.push(lib.recording.clone());
    let (music, nml) = (lib.music.to_str().unwrap(), lib.nml.to_str().unwrap());
    lib.cli(&["scan", music, "--workers", "1", "--nml", nml, "--include-recordings"]);
    assert_eq!(scanned(&lib), paths(&all));
    let out = lib.scan().both();
    assert_eq!(scanned(&lib), paths(&lib.files), "{out}");
    assert!(out.contains("Skipping 1 files your DJ app lists as its recordings or loops"), "{out}");
    assert!(out.contains("Removed 1 earlier results for your DJ app's recordings and loops"), "{out}");
}

/// Rekordbox's own files: a recording in the folder its settings name (on a drive of its own), one in its default
/// Recording folder, a drum capture in the folder its settings name, a demo track it installed. Left out of the scan
/// and the Setup tab's counts as Traktor's are, with Rekordbox chosen and with Traktor chosen holding them too.
#[test]
fn rekordboxs_own_files_are_left_out_whichever_app_is_chosen() {
    let lib = library();
    let rec = lib.tmp.0.join("1TB").join("rb mixes").join("set.flac");
    let drum = lib.tmp.0.join("Drums").join("kick.flac");
    let own = [rec.clone(), drum.clone(), lib.home.join("Music").join("rekordbox").join("Recording").join("old.flac"),
               lib.home.join("Music").join("PioneerDJ").join("Demo Tracks").join("demo.flac")];
    for (i, f) in own.iter().enumerate() {
        write_flac(f, 150.0 + 20.0 * i as f64, 3.0);
    }
    lib.rb_settings(&[("RecordSaveDirectory", rec.parent().unwrap()), ("DrumCaptureSaveDirectory", drum.parent().unwrap())]);
    let all: Vec<std::path::PathBuf> = lib.files.iter().chain(&own).cloned().collect();
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &all, &[], None, &[]);
    lib.choose_rekordbox(&db);
    let nml = lib.nml.to_str().unwrap();
    let out = lib.cli(&["scan", "--traktor", "--workers", "1", "--nml", nml]).both();
    assert_eq!(scanned(&lib), paths(&lib.files), "{out}");
    let counts = |web: &Web| {
        let st = web.get("/api/setup");
        let rb = get(at(&st, "dj_app"), "rekordbox").map(|r| int(at(r, "tracks")));
        (int(at(at(&st, "scan"), "app_tracks")), int(at(at(&st, "scan"), "app_not_scanned")), rb)
    };
    let n = lib.files.len() as i64;
    assert_eq!(counts(&lib.web()), (n, 0, Some(n)));
    // Traktor chosen, its collection holding them too (as one copied from Rekordbox would)
    std::fs::write(&lib.nml, collection_nml(&all, &lib.files[..2])).unwrap();
    library::find::choose_app(&lib.data.join("settings.json"), "traktor").unwrap();
    lib.cli(&["scan", "--traktor", "--workers", "1", "--nml", nml]);
    assert_eq!(scanned(&lib), paths(&lib.files));
    assert_eq!(counts(&lib.web()), (n, 0, None));
    // --include-recordings keeps the recordings (both apps'), never the demo track
    lib.cli(&["scan", "--traktor", "--workers", "1", "--nml", nml, "--include-recordings"]);
    let got = scanned(&lib);
    assert!(got.contains(rec.to_str().unwrap()) && !got.contains(own[3].to_str().unwrap()), "{got:?}");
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
        let con = open_db(lib.data.join("collection.db"));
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
    let con = open_db(lib.data.join("collection.db"));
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
        let c = open_db(lib.data.join(format!("at-{b}")).join("collection.db"));
        c.execute("UPDATE tracks SET genre = NULL, genre_2 = NULL, genre_3 = NULL, hype = NULL, color_position = 2.0, \
                   native_color_position = 2.0", []).unwrap();
        assert_eq!(c.execute("UPDATE tracks SET genre = ?1, hype = 9 WHERE path = ?2", [genre, first]).unwrap(), 1);
    }
    let read = || std::fs::read_to_string(&lib.nml).unwrap();
    let genre = || attr(info_of(&lib.entries(), &lib.files[0]), "GENRE").map(str::to_string);
    let state = || store::pyjson::loads(&std::fs::read_to_string(lib.data.join("tempo-loaded.json")).unwrap()).unwrap();
    let original = read();
    lib.cli(&["tempo", "load", "--bpm", "145"]);
    let at145 = read();
    assert_eq!(genre().as_deref(), Some("Techno"));

    let st145 = state();
    // while the view is in the collection only playlists go in: a set, and the sync's crates, which are the view's own
    lib.cli(&["set", "--tempo", "145", "--tracks", "1", "--traktor", "--name", "At 145"]);
    assert!(read().contains("NAME=\"At 145\""));
    lib.cli(&["set", "--remove", "At 145"]);
    let out = lib.cli(&["sync", "--json"]).json();
    let show = store::pyjson::dumps(&out);
    assert!(str_of(at(at(at(&out, "steps"), "genres"), "skipped")).contains("145 BPM view is loaded"), "{show}");
    assert!(at(at(at(&out, "steps"), "crates"), "changed").truthy(), "{show}");
    assert!(read().contains("NAME=\"Warm-up @145\"") && !read().contains("NAME=\"Warm-up\""));
    lib.cli(&["sync", "--undo"]);
    assert_eq!(read(), at145, "the crates undone, the view still in");
    assert_eq!(state(), st145);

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

    // a sync's crates are the loaded view's, next to the normal ones, which stay as they are: after switching, the next
    // sync takes the other view's out, and after switching back all of them. Loading or switching writes none itself
    let crates = || {
        let t = read();
        ["Peak", "Peak @145", "Peak @165"].into_iter().filter(|n| t.contains(&format!("NAME=\"{n}\""))).collect::<Vec<_>>()
    };
    open_db(lib.data.join("collection.db")).execute("UPDATE tracks SET hype = 9", []).unwrap();
    let normal = || {
        let t = read();
        let i = t.find("<NODE TYPE=\"PLAYLIST\" NAME=\"Peak\">").unwrap();
        t[i..i + t[i..].find("</NODE>").unwrap()].to_string()
    };
    lib.cli(&["sync", "--only", "crates"]);
    let (mut now, peak) = (crates(), normal());
    assert_eq!(now, ["Peak"]);
    for (args, want) in [(&["tempo", "load", "--bpm", "145"][..], &["Peak", "Peak @145"][..]),
                         (&["tempo", "load", "--bpm", "165", "--switch"], &["Peak", "Peak @165"]), (&["tempo", "native"], &["Peak"])] {
        lib.cli(args);
        assert_eq!(crates(), now, "{args:?} leaves the crates to the next sync");
        lib.cli(&["sync", "--only", "crates"]);
        now = crates();
        assert_eq!(now, want);
        assert_eq!(normal(), peak);
    }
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
        let con = open_db(lib.data.join("collection.db"));
        for p in [&unplugged, &deleted] {
            con.execute("INSERT INTO tracks (path, type) VALUES (?1, 'track')", [p]).unwrap();
        }
    }
    lib.scan();
    let left = scanned(&lib);
    assert!(left.contains(&unplugged)); // its drive isn't there: unplugged, kept
    assert!(!left.contains(&deleted)); // its drive is there, the file isn't: gone
}

/// A scanned folder that isn't found (its drive unplugged, a share that's off) keeps its tracks too: they went, as "under
/// a scanned folder and not found", although the same tracks without the folder named stayed.
#[test]
fn a_folder_on_an_unplugged_drive_keeps_its_tracks() {
    let lib = library();
    lib.scan();
    let folder = if cfg!(windows) {
        let free = "QRSTUVWXYZ".chars().find(|d| !std::path::Path::new(&format!("{d}:\\")).exists()).unwrap();
        format!("{free}:\\DJ")
    } else if cfg!(target_os = "macos") {
        "/Volumes/No such drive of this test/DJ".to_string()
    } else {
        "/media/nobody/No such drive of this test/DJ".to_string()
    };
    let track = std::path::Path::new(&folder).join("Track on a USB stick.flac").to_str().unwrap().to_string();
    open_db(lib.data.join("collection.db")).execute("INSERT INTO tracks (path, type) VALUES (?1, 'track')", [&track]).unwrap();
    let out = lib.cli(&["scan", lib.music.to_str().unwrap(), &folder, "--workers", "1", "--nml", lib.nml.to_str().unwrap()]);
    assert!(out.err.contains(&format!("Skipping {folder}: not found")), "{}", out.err);
    assert!(scanned(&lib).contains(&track), "{}", out.err);
}

/// A folder the scan may not list (no permission, a share that stopped answering) is named with the system's reason, and
/// its tracks stay: the walk skipped it without a word, and they went as files that no longer exist.
#[cfg(unix)]
#[test]
fn a_folder_that_cant_be_read_keeps_its_tracks() {
    use std::os::unix::fs::PermissionsExt;
    let lib = library();
    let sub = lib.music.join("Locked");
    std::fs::create_dir(&sub).unwrap();
    let track = sub.join(lib.files[0].file_name().unwrap());
    std::fs::copy(&lib.files[0], &track).unwrap();
    lib.scan();
    let track = track.to_str().unwrap().to_string();
    assert!(scanned(&lib).contains(&track));
    let mode = |m| std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    if std::fs::read_dir(&sub).is_ok() {
        mode(0o755);
        return; // root reads anything (a container's tests)
    }
    let out = lib.run(&["scan", lib.music.to_str().unwrap(), "--workers", "1", "--nml", lib.nml.to_str().unwrap()]);
    mode(0o755);
    assert_eq!(out.code, 0, "{}\n{}", out.out, out.err);
    assert!(out.err.contains(&format!("Couldn't read {} (", sub.display())), "{}", out.err);
    assert!(out.err.contains("the tracks in it stay as they are"), "{}", out.err);
    assert!(scanned(&lib).contains(&track), "{}", out.err);
}

/// Style scores in the analysis cache for a file (two styles as strong as each other), so only the BPM decides between
/// the two genres of `two_genres`.
fn cache_scores(lib: &Lib, path: &std::path::Path) {
    let mut c = Sqlite::open(&lib.data.join("cache.db"));
    store::ensure_schema(&mut c, CACHE_VERSION).unwrap();
    let b = |x: &[f32]| x.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
    store::emb_put(&mut c, path.to_str().unwrap(), CACHE_VERSION, 3.0, &b(&[0.1; 4]), &b(&[0.6, 0.6])).unwrap();
    store::Sql::commit(&mut c).unwrap();
}

/// Two genre rules that differ in their BPM range only, and the model files the scores' names come from.
fn two_genres(lib: &Lib) {
    std::fs::write(lib.data.join("dj_genres.json"), r#"{"genres": {"Slow": {"needs": [["House"]], "bpm": [118, 128]},
                                                                  "Fast": {"needs": [["Techno"]], "bpm": [130, 140]}}}"#).unwrap();
    let models = lib.data.join("models");
    std::fs::create_dir_all(&models).unwrap();
    for (name, _) in &library::model_files::tables()[0] {
        std::fs::write(models.join(name), r#"{"classes": ["Electronic---House", "Electronic---Techno"]}"#).unwrap();
    }
}

/// (genre, genre_2, my_genre, COALESCE(traktor_bpm, bpm)) of a track.
fn genre_of(lib: &Lib, f: &std::path::Path) -> (String, Option<String>, Option<String>, f64) {
    lib.db().query_row("SELECT genre, genre_2, my_genre, COALESCE(traktor_bpm, bpm) FROM tracks WHERE path=?1", [f.to_str().unwrap()],
                       |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap()
}

/// The genre rules go by BPM: a BPM changed in Traktor (the next scan) or by hand (`edit --bpm`, and `--clear bpm`)
/// gives the track its genres at the new one, from the cached scores. A genre set by hand stays, and a track with no
/// cached scores keeps its genres with a line saying so.
#[test]
fn a_new_bpm_works_the_genres_out_again() {
    let lib = library();
    let [a, hand, uncached] = &lib.files[..3] else { panic!() };
    lib.scan();
    two_genres(&lib);
    cache_scores(&lib, a);
    cache_scores(&lib, hand);
    set_manual_genre(&lib, hand, "Mine");
    let before = genre_of(&lib, uncached);
    let same = lib.scan(); // no BPM changed: nothing worked out again
    assert!(!same.err.contains("New BPM"), "{}", same.err);
    assert_eq!(genre_of(&lib, a).0, "Deep House");

    let nml = std::fs::read_to_string(&lib.nml).unwrap();
    std::fs::write(&lib.nml, nml.replace("BPM=\"124.000000\"", "BPM=\"134.000000\"")).unwrap();
    let out = lib.scan();
    assert!(out.err.contains("New BPM for 2 tracks: genres worked out again, 1 with another") && out.err.contains("New BPM for 1 track whose"), "{}", out.err);
    assert_eq!(genre_of(&lib, a), ("Fast".into(), Some("Slow".into()), None, 134.0));
    assert_eq!(genre_of(&lib, hand), ("Mine".into(), Some("Slow".into()), Some("Mine".into()), 134.0));
    assert_eq!(genre_of(&lib, uncached), (before.0, before.1, before.2, 134.0));
    assert!(!lib.scan().err.contains("New BPM"));
    let csv = std::fs::read_to_string(lib.data.join("collection.csv")).unwrap();
    assert!(csv.contains("Fast"), "{csv}");

    let p = a.to_str().unwrap();
    lib.cli(&["edit", p, "--bpm", "124"]);
    assert_eq!(genre_of(&lib, a), ("Slow".into(), Some("Fast".into()), None, 124.0));
    assert!(!lib.scan().err.contains("New BPM")); // the hand BPM stays over Traktor's
    lib.cli(&["edit", p, "--clear", "bpm"]);
    assert_eq!(genre_of(&lib, a), ("Fast".into(), Some("Slow".into()), None, 134.0));
    // the hand genre taken off: the genre at the BPM the track has now, not the one it was set over
    lib.cli(&["edit", hand.to_str().unwrap(), "--clear", "genre"]);
    assert_eq!(genre_of(&lib, hand).0, "Fast");
}

/// Our BPM is the one that fits the whole track: tracks scanned before that get it on the next scan, once, without being
/// analysed again, and the genres that go with it where the DJ app has no BPM. The Setup switch puts Essentia's back
/// at once, and then no scan fits any; switched on again, the next scan does.
#[test]
fn a_scan_fits_the_bpm_of_tracks_scanned_before() {
    let lib = library();
    let [in_traktor, ours, short] = &lib.files[..3] else { panic!() };
    write_beat(in_traktor, 126.0, 60.0);
    write_beat(ours, 126.0, 60.0); // `short`: three seconds of a tone, no beat to find
    let nml = std::fs::read_to_string(&lib.nml).unwrap();
    let name = ours.file_stem().unwrap().to_str().unwrap();
    let at_entry = nml.find(&format!("TITLE=\"{name}\"")).unwrap();
    let tempo = at_entry + nml[at_entry..].find("<TEMPO").unwrap();
    let end = tempo + nml[tempo..].find("</TEMPO>").unwrap() + "</TEMPO>".len();
    std::fs::write(&lib.nml, format!("{}{}", &nml[..tempo], &nml[end..])).unwrap();
    // (bpm, bpm_essentia, genre) of the three
    let rows = || [in_traktor, ours, short].map(|f| lib.db().query_row("SELECT bpm, bpm_essentia, genre FROM tracks WHERE path=?1",
        [f.to_str().unwrap()], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, Option<f64>>(1)?, r.get::<_, String>(2)?))).unwrap());
    let bpms = |r: &[(f64, Option<f64>, String); 3]| [(r[0].0, r[0].1), (r[1].0, r[1].1), (r[2].0, r[2].1)];
    let (before, fitted) = ([(124.0, None); 3], [(126.0, Some(124.0)), (126.0, Some(124.0)), (124.0, Some(124.0))]);

    // as a version before the fit left them
    std::fs::create_dir_all(&lib.data).unwrap();
    let settings = lib.data.join("settings.json");
    store::settings::save(&settings, "bpm_mode", Some(Json::Str("essentia".into()))).unwrap();
    lib.scan();
    assert_eq!(bpms(&rows()), before);
    store::settings::save(&settings, "bpm_mode", None).unwrap();
    two_genres(&lib);
    std::fs::write(lib.data.join("dj_genres.json"), r#"{"genres": {"Slow": {"needs": [["House"]], "bpm": [118, 124]},
                                                                  "Fast": {"needs": [["Techno"]], "bpm": [126, 140]}}}"#).unwrap();
    cache_scores(&lib, in_traktor);
    cache_scores(&lib, ours);
    let web = lib.web();
    let status = || at(&web.get("/api/setup"), "bpm").clone();
    let n = |j: &Json, k: &str| matches!(at(j, k), Json::Int(i) if *i == 3);
    assert!(str_of(at(&status(), "mode")) == "fitted" && n(&status(), "waiting"));

    let out = lib.scan();
    assert!(out.err.contains("3 tracks to fit the BPM to") && out.err.contains("BPM fitted to 3 of 3 tracks: 2 changed")
            && out.err.contains("New BPM for 1 track: genres worked out again") && !out.out.contains("this_run"), "{}\n{}", out.err, out.out);
    let got = rows();
    assert_eq!(bpms(&got), fitted);
    assert_eq!(got[1].2, "Fast");
    assert_ne!(got[0].2, "Fast"); // Traktor's BPM is the one its genres go by, and it didn't change
    assert!(n(&status(), "fitted"));
    assert!(!lib.scan().err.contains("the BPM to"));

    let switch = |mode: &str| web.post("/api/bpm/use", &body(vec![("mode", Json::Str(mode.into()))]));
    assert!(switch("traktor").0 >= 400);
    let (st, r) = switch("essentia");
    assert!(st == 200 && str_of(at(&r, "mode")) == "essentia" && n(&r, "waiting"), "{}", store::pyjson::dumps(&r));
    assert_eq!(bpms(&rows()), before);
    assert_eq!(rows()[1].2, "Slow");
    assert!(!lib.scan().err.contains("the BPM to"));
    assert_eq!(bpms(&rows()), before);

    assert_eq!(switch("fitted").0, 200);
    lib.scan();
    assert_eq!(bpms(&rows()), fitted);
    assert_eq!(rows()[1].2, "Fast");
}

/// Tracks scanned before there was a CNN key get it on the next scan, without being analysed again; one whose file
/// isn't there waits, and a scan with none missing says nothing.
#[test]
fn a_scan_fills_in_missing_keys() {
    let lib = library();
    lib.scan(); // the stand-in analysis gives no CNN key, as an old version didn't
    let keys = || -> Vec<(Option<String>, Option<String>, Option<f64>)> {
        let con = lib.db();
        let mut st = con.prepare("SELECT cnn_key, cnn_camelot, cnn_confidence FROM tracks ORDER BY path").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
    };
    assert!(keys().len() == 3 && keys().iter().all(|k| k.1.is_none()));
    let out = lib.scan();
    assert!(out.err.contains("3 tracks need the CNN key") && !out.out.contains("this_run"), "{}\n{}", out.err, out.out);
    let got = keys();
    assert!(got.iter().all(|k| k.0.is_some() && k.1.is_some() && k.2.is_some()), "{got:?}");
    assert!(!lib.scan().err.contains("CNN key"));
    assert_eq!(keys(), got);
}

/// A file only partly readable (a damaged or unfinished download) is analysed as any other, with a note on the track: the
/// scan's output, the spreadsheet and the page say so, it isn't an error, and a good copy analysed later clears it.
#[test]
fn a_partly_unreadable_file_gets_a_note() {
    let lib = library();
    let f = &lib.files[0];
    let name = f.file_name().unwrap().to_str().unwrap();
    let note = "0:35 of 5:45 couldn't be read: the file may be damaged or cut short";
    let table = |extra: &str| std::fs::write(lib.tmp.0.join("stand-in.json"), format!("{{{}: [\"House\", \"Red\"{extra}]}}",
        store::pyjson::dumps(&store::pyjson::Json::Str(name.into())))).unwrap();
    let on_page = || -> Vec<(String, String)> {
        list(at(&lib.web().get("/api/tracks"), "tracks")).iter()
            .filter_map(|t| get(t, "audio_note").map(|n| (str_of(at(t, "path")).to_string(), str_of(n).to_string()))).collect()
    };
    table(&format!(", \"note: {note}\""));
    let out = lib.scan();
    assert!(out.err.contains(note) && out.out.contains("\"errors\": 0"), "{}\n{}", out.err, out.out);
    assert_eq!(on_page(), [(f.to_str().unwrap().to_string(), note.to_string())]);
    let con = lib.db();
    assert_eq!(con.query_row("SELECT COUNT(*) FROM tracks WHERE error IS NULL AND genre IS NOT NULL", [], |r| r.get::<_, i64>(0)).unwrap(), 3);
    assert!(std::fs::read_to_string(lib.data.join("collection.csv")).unwrap().contains(note));
    assert!(!lib.scan().out.contains("this_run")); // not tried again, as a failed track is

    table("");
    lib.cli(&["scan", lib.music.to_str().unwrap(), "--rescan", "--nml", lib.nml.to_str().unwrap()]);
    assert!(on_page().is_empty());
}
