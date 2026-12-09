//! Commands on the made-up library that stop with a message or run on a fresh data folder (tests/test_cli.py,
//! test_cues_show.py, test_cues_scan_fresh.py and test_tempo_lexicon_rs.py's fresh-install case ported,
//! docs/RUST-tests.md).

mod common;
use common::*;

/// `analyze --out` into a folder that doesn't exist yet crashed with FileNotFoundError on the .part file; the folder
/// is made now, as scan's --csv does (docs/notes/bugs.md).
#[test]
fn analyze_out_makes_its_folder() {
    let lib = library();
    let out = lib.tmp.0.join("new").join("dir").join("a.json");
    lib.cli(&["analyze", lib.files[0].to_str().unwrap(), "--out", out.to_str().unwrap()]);
    let j = store::pyjson::loads(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!((str_of(at(&j, "type")), at(&j, "bpm")), ("track", &Json::Float(124.0)));
    let parts = std::fs::read_dir(out.parent().unwrap()).unwrap()
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".part")).count();
    assert_eq!(parts, 0);
}

/// Stage 16: on Simple (a fresh data folder: no settings.json, no cache.db) `-h` lists the everyday commands and how
/// to see the rest, and `help --all` every command; `"mode": "full"` lists every command on `-h`.
#[test]
fn help_lists_the_everyday_commands_on_simple() {
    let lib = library();
    let listed = |h: &str| h.lines().filter(|l| l.starts_with("    ") && !l.starts_with("     "))
        .map(|l| l.split_whitespace().next().unwrap().to_string()).collect::<Vec<_>>();
    let simple = lib.cli(&["-h"]).out;
    assert_eq!(listed(&simple), ["web", "setup", "scan", "sync", "update", "stats"], "{simple}");
    assert!(simple.contains("{web,setup,scan,sync,update,stats}") && simple.trim_end().ends_with("more: dj-track-analyzer help --all"),
            "{simple}");
    let all = lib.cli(&["help", "--all"]).out;
    assert!(listed(&all).len() > 20 && listed(&all).contains(&"regenre".to_string()) && !all.contains(" more: "), "{all}");
    assert!(lib.cli(&["help", "grids"]).out.starts_with("usage: dj-track-analyzer grids"));
    assert!(!lib.data.join("settings.json").exists(), "-h doesn't save a mode");
    std::fs::create_dir_all(&lib.data).unwrap();
    std::fs::write(lib.data.join("settings.json"), r#"{"mode": "full"}"#).unwrap();
    let full = lib.cli(&["-h"]).out;
    assert_eq!(listed(&full), listed(&all), "{full}");
}

/// A bad --offset was read only after the (hour-long) analysis; it stops the run before anything is decoded now
/// (docs/notes/bugs.md).
#[test]
fn bad_offset_stops_first() {
    let lib = library();
    let r = lib.run(&["analyze", lib.files[0].to_str().unwrap(), "--offset", "1:x"]);
    assert!(r.code != 0 && r.both().contains("--offset takes seconds"), "{}", r.both());
}

/// `styles` before setup said only "FileNotFoundError: [Errno 2] No such file or directory", no file and no way out
/// (docs/notes/bugs.md).
#[test]
fn styles_before_setup_says_to_run_it() {
    let lib = library();
    let r = lib.run(&["styles"]);
    assert!(r.code == 1 && r.err.trim() == "Style models missing. Run `dj-track-analyzer setup` first.", "{}", r.both());
}

#[test]
fn a_tag_run_with_errors_isnt_up_to_date() {
    let lib = library_alone();
    lib.scan();
    let set_ro = |ro: bool| for f in &lib.files {
        let mut p = std::fs::metadata(f).unwrap().permissions();
        p.set_readonly(ro);
        std::fs::set_permissions(f, p).unwrap();
    };
    set_ro(true);
    let r = lib.run(&["tag", "--multi"]);
    set_ro(false);
    assert!(int(at(&r.json(), "errors")) > 0 && int(at(&r.json(), "written")) == 0, "{}", r.both());
    assert!(!r.both().contains("Nothing to change"), "{}", r.both());
}

/// The made-up collection with Traktor's AutoGrid marker on the first track.
fn with_autogrid(lib: &Lib) {
    let text = std::fs::read_to_string(&lib.nml).unwrap();
    let title = format!("TITLE=\"{}\"", esc(lib.files[0].file_stem().unwrap().to_str().unwrap()));
    let at = text.find(&title).unwrap();
    let end = at + text[at..].find("</ENTRY>").unwrap();
    let cue = "<CUE_V2 NAME=\"AutoGrid\" DISPL_ORDER=\"0\" TYPE=\"4\" START=\"12.5\" LEN=\"0\" REPEATS=\"-1\" HOTCUE=\"0\"></CUE_V2>\n";
    std::fs::write(&lib.nml, format!("{}{cue}{}", &text[..end], &text[end..])).unwrap();
}

/// `cues show` on a track whose file can't be decoded: a plain message, as `cues scan` lists it, not a traceback
/// (docs/notes/bugs.md).
#[test]
fn cues_show_unreadable_file() {
    let lib = library();
    with_autogrid(&lib);
    let f = &lib.files[0];
    std::fs::write(f, b"not audio at all".repeat(64)).unwrap();
    let r = lib.run(&["cues", "show", f.file_stem().unwrap().to_str().unwrap(), "--nml", lib.nml.to_str().unwrap()]);
    let want = format!("Couldn't listen to {}: ", f.file_name().unwrap().to_str().unwrap());
    assert!(r.code != 0 && r.both().lines().any(|l| l.starts_with(&want)), "{}", r.both());
}

/// The track panel on a track not listened to yet: the page is told what's needed (`need`), and shows its own button
/// rather than the terminal command in `note`. Listened to, the note is gone.
#[test]
fn page_says_what_a_tracks_cues_need() {
    let lib = library();
    with_autogrid(&lib);
    lib.scan();
    let web = lib.web();
    let path = lib.files[0].to_str().unwrap();
    let cues = || web.get(&format!("/api/cues?path={}", qs(path)));
    let before = cues();
    assert_eq!(get(&before, "need").map(str_of), Some("listen"), "{}", store::pyjson::dumps(&before));
    let (code, j) = web.post("/api/cues/rescan", &format!("{{\"path\": {}}}", store::pyjson::dumps(&Json::Str(path.into()))));
    assert_eq!(code, 200, "{}", store::pyjson::dumps(&j));
    let after = cues();
    assert!(get(&after, "need").is_none() && get(&after, "note").is_none(), "{}", store::pyjson::dumps(&after));
}

/// `cues scan` on a fresh data folder: cache.db has no `bars` or `wave` table yet, and the Rust side read `bars`
/// before making it, so the whole command went to Python (docs/notes/bugs.md).
#[test]
fn cues_scan_fresh_cache() {
    let lib = library();
    with_autogrid(&lib);
    lib.cli(&["cues", "scan"]);
}

/// A scan checks the beat grids of the tracks it analysed (and listens to them for cues), once grids have been
/// checked; never before, and not with --no-grid-check. Only the tracks with a grid in Traktor (here the first).
#[test]
fn scan_checks_grids_once_they_have_been_checked() {
    let lib = library();
    with_autogrid(&lib);
    let path = lib.files[0].to_str().unwrap();
    let cache = || rusqlite::Connection::open(lib.data.join("cache.db")).unwrap();
    let bars = || cache().query_row("SELECT COUNT(*) FROM bars WHERE path=?", [path], |r| r.get::<_, i64>(0)).unwrap_or(0);
    let scan = |extra: &[&str]| {
        let mut a = vec!["scan", lib.music.to_str().unwrap(), "--workers", "1", "--nml", lib.nml.to_str().unwrap(), "--rescan"];
        a.extend_from_slice(extra);
        lib.cli(&a).json()
    };
    assert!(get(&scan(&[]), "grids").is_none(), "grids never checked: the scan leaves them alone");
    assert_eq!(bars(), 0);
    lib.cli(&["grids", "check", "--workers", "1", "--nml", lib.nml.to_str().unwrap()]);
    assert!(get(&scan(&["--no-grid-check"]), "grids").is_none());
    assert_eq!(bars(), 0);
    let out = scan(&[]);
    let g = at(&out, "grids");
    assert_eq!((int(at(g, "tracks")), int(at(g, "listened")), int(at(g, "measured_now"))), (1, 1, 0), "{}", store::pyjson::dumps(g));
    assert_eq!(int(at(g, "no_grid")), lib.files.len() as i64 - 1);
    assert_eq!(bars(), 1);
    // nothing new: both come from the cache
    let g2 = scan(&[]);
    assert_eq!((int(at(at(&g2, "grids"), "listened")), int(at(at(&g2, "grids"), "measured_now"))), (0, 0));
}

/// A fresh install: no data folder yet. The tempo status (and the page's /api/libraries, which shares it) read the
/// folder for at-* views and failed with FileNotFoundError, so the launcher's page never answered.
#[test]
fn tempo_status_before_the_data_folder_exists() {
    let lib = library();
    assert!(!lib.data.exists());
    let out = lib.cli(&["tempo", "status"]).json();
    assert_eq!(at(&out, "views"), &Json::Object(vec![]));
    assert_eq!(str_of(at(&out, "loaded_in_traktor")), "normal (no tempo view)");
}
