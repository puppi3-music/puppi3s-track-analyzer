//! The stems cache as the app runs it (stemcache.rs), on the separator's stand-in network (separate::stand_in, taken
//! through TRACK_ANALYZER_STEMS_MODEL in this build only) on the CPU: `stems-cache --make` for files, a playlist and
//! every scanned track, tracks made once, the dry run, a stopped batch resumed, the limit, the folder moved, Clear,
//! the words when a quality's model isn't there, the Setup tab's numbers and choices, the page's job; and, with the
//! stand-in Traktor open, the wait before each track (stopped while waiting, then resumed) and "run anyway".

use crate::common;
use common::*;
use std::io::BufRead;
use store::pyjson::Json;

fn model(lib: &Lib) -> std::path::PathBuf {
    separate::stand_in::write(&lib.data.join("stand-in-model"), "scformer", &separate::stand_in::shares(4))
}

fn run(lib: &Lib, m: &std::path::Path, args: &[&str]) -> (i32, String) {
    let r = lib.command(&[&["stems-cache"][..], args].concat()).env("TRACK_ANALYZER_STEMS_MODEL", m).env("TRACK_ANALYZER_DEVICE", "cpu")
        .output().unwrap();
    (r.status.code().unwrap_or(-1), String::from_utf8_lossy(&r.stdout).into_owned() + &String::from_utf8_lossy(&r.stderr))
}

fn ok(lib: &Lib, m: &std::path::Path, args: &[&str]) -> String {
    let (code, out) = run(lib, m, args);
    assert_eq!(code, 0, "stems-cache {args:?}: {out}");
    out
}

fn entries(dir: &std::path::Path) -> usize {
    stems::Cache::new(dir).entries().len()
}

#[test]
fn stems_cache_command_and_page() {
    let lib = library();
    std::fs::create_dir_all(&lib.data).unwrap();
    let m = model(&lib);
    let f: Vec<&str> = lib.files.iter().map(|p| p.to_str().unwrap()).collect();
    let cache = lib.data.join("stems");

    // empty; then two tracks made, and the second run finds them
    assert!(ok(&lib, &m, &[]).contains("Stems cache: 0 tracks"));
    let out = ok(&lib, &m, &["--make", f[0], f[1], "--quality", "fast"]);
    assert!(out.contains("Stems at Fast quality (stand-in, 4 stems): 2 tracks") && out.contains("Made stems for 2 tracks"), "{out}");
    assert!(out.contains("[1/2  ~") && out.contains("[2/2  ~"), "a counter per track: {out}");
    assert_eq!(entries(&cache), 2);
    // a batch where no track could be made fails (the job shows it), naming the first one and why; nothing to resume
    let broken = lib.data.join("broken.mp3");
    std::fs::write(&broken, b"not audio at all").unwrap();
    let (code, out) = run(&lib, &m, &["--make", broken.to_str().unwrap(), "--quality", "fast"]);
    assert!(code != 0 && out.contains("No stems were made: 1 of 1 tracks couldn't be (the first, broken.mp3:"), "{code} {out}");
    assert!(!lib.data.join("stems-queue.json").exists());
    assert_eq!(entries(&cache), 2);
    // this computer's speed, kept for the estimates: learned from tracks of a minute or more only
    assert!(!lib.data.join("stems-speed.json").exists(), "3 s tracks are mostly the model's fixed cost");
    let long = lib.data.join("long.flac");
    write_flac(&long, 330.0, 65.0);
    ok(&lib, &m, &["--make", long.to_str().unwrap(), "--quality", "fast"]);
    let speed = store::pyjson::loads(&std::fs::read_to_string(lib.data.join("stems-speed.json")).unwrap()).unwrap();
    assert!(num(at(at(&speed, "scformer"), "CPU")) > 0.0, "{speed:?}");
    let st = lib.cli(&["stems-cache"]).out;
    assert!(st.contains("Stems cache: 3 tracks"), "{st}");
    // the long one out again, so the counts below stay the library's tracks
    let c = stems::Cache::new(&cache);
    let sc = separate::Sidecar::beside(&m).unwrap();
    assert!(c.remove(&stems::key(&c, &long, &sc, "stand-in", &separate::Options::default()).unwrap()));
    assert_eq!(entries(&cache), 2);
    let out = ok(&lib, &m, &["--make", f[0], f[1], "--quality", "fast"]);
    assert!(out.contains("Nothing to make: every track has its stems.") && out.contains("(2 more have them already)"), "{out}");
    // the playlist (Chill: the first two) has them too; a file that isn't there is left out
    let out = ok(&lib, &m, &["--make", "--playlist", "chill", "--nml", lib.nml.to_str().unwrap(), "--quality", "fast"]);
    assert!(out.contains("Nothing to make"), "{out}");
    let gone = lib.music.join("gone.flac");
    let out = ok(&lib, &m, &["--make", gone.to_str().unwrap(), f[0], "--quality", "fast"]);
    assert!(out.contains("1 of the tracks asked for aren't on disk; left out."), "{out}");

    // every scanned track: none before a scan; after it, a dry run says what it would take and makes nothing
    let (code, out) = run(&lib, &m, &["--make", "--all"]);
    assert!(code != 0 && out.contains("No tracks to make stems for"), "{out}");
    lib.scan();
    let out = ok(&lib, &m, &["--make", "--all", "--quality", "fast", "--dry-run"]);
    let more = lib.files.len() - 2;
    assert!(out.contains(&format!(": {more} track{}, ", if more == 1 { "" } else { "s" })) && out.contains("Dry run: nothing made."), "{out}");
    assert_eq!(entries(&cache), 2);
    assert!(!lib.data.join("stems-queue.json").exists(), "a dry run keeps no queue");

    // a stopped batch (its queue as a stop leaves it) goes on with Resume; Forget drops one
    let q = |paths: &[&str]| {
        let l = Json::List(paths.iter().map(|p| Json::Str(p.to_string())).collect());
        let j = Json::Object(vec![("quality".into(), Json::Str("fast".into())), ("overlap".into(), Json::Null), ("add_up".into(), Json::Bool(true)),
                                  ("total".into(), Json::Int(paths.len() as i64 + 1)), ("done".into(), Json::Int(1)), ("paths".into(), l),
                                  ("failed".into(), Json::List(vec![]))]);
        std::fs::write(lib.data.join("stems-queue.json"), store::pyjson::dumps(&j)).unwrap();
    };
    q(&[f[2]]);
    assert!(ok(&lib, &m, &[]).contains("A stopped batch has 1 of 2 tracks left"));
    let out = ok(&lib, &m, &["--resume"]);
    assert!(out.contains("Resuming: 1 of 2 tracks left, at Fast quality.") && out.contains("Made stems for 1 track "), "{out}");
    assert!(!lib.data.join("stems-queue.json").exists());
    assert_eq!(entries(&cache), 3);
    q(&[f[2]]);
    assert!(ok(&lib, &m, &["--forget"]).contains("The stopped batch is forgotten"));
    let (code, out) = run(&lib, &m, &["--resume"]);
    assert!(code != 0 && out.contains("No stopped batch to resume"), "{out}");

    // the limit (saved; the cache is far under it), the folder moved with its stems, Clear
    assert!(ok(&lib, &m, &["--limit", "20"]).contains("Saved: the stems cache keeps up to 20 GB."));
    let to = lib.data.join("elsewhere").join("Stems");
    let out = ok(&lib, &m, &["--folder", to.to_str().unwrap()]);
    assert!(out.contains(&format!("The stems cache is now in {}", to.display())), "{out}");
    assert_eq!((entries(&to), entries(&cache)), (3, 0));
    let settings = std::fs::read_to_string(lib.data.join("settings.json")).unwrap();
    assert!(settings.contains("stems_folder") && settings.contains("stems_limit_gb"), "{settings}");
    let out = ok(&lib, &m, &["--make", f[0], "--quality", "fast"]);
    assert!(out.contains("Nothing to make"), "found where it moved: {out}");
    assert!(ok(&lib, &m, &["--clear"]).contains("Cleared the stems cache"));
    assert_eq!(entries(&to), 0);

    // without the stand-in, each quality's model is missing: words that point to the Setup tab
    let r = lib.command(&["stems-cache", "--make", f[0], "--quality", "best"]).output().unwrap();
    let out = String::from_utf8_lossy(&r.stderr).into_owned() + &String::from_utf8_lossy(&r.stdout);
    assert!(!r.status.success() && out.contains("Best stems need SubRoformer: press Download next to it on the Setup tab"), "{out}");
    let r = lib.command(&["stems-cache", "--make", f[0], "--quality", "best+"]).output().unwrap();
    let out = String::from_utf8_lossy(&r.stderr).into_owned();
    assert!(!r.status.success() && out.contains("Best+ stems need BS-RoFormer SW built from BS-Rofo-SW-Fixed.ckpt: Download SW on the Setup tab"), "{out}");

    // the page: the Setup tab's numbers, its choices saved, the job made from picked tracks
    let web = lib.web_with(&[], &[("TRACK_ANALYZER_STEMS_MODEL", m.as_os_str()), ("TRACK_ANALYZER_DEVICE", std::ffi::OsStr::new("cpu"))]);
    let st = at(&web.get("/api/setup"), "stems_cache").clone();
    assert_eq!(str_of(at(&st, "folder")), to.display().to_string());
    assert_eq!((num(at(&st, "limit_gb")), int(at(&st, "tracks"))), (20.0, 0));
    assert_eq!(list(at(&st, "qualities")).iter().map(|q| str_of(at(q, "key")).to_string()).collect::<Vec<_>>(), ["fast", "best", "best+"]);
    assert!(list(at(&st, "qualities")).iter().all(|q| at(q, "ready").truthy()), "the stand-in for every quality: {st:?}");
    let (code, r) = web.post("/api/stems/settings", &body(vec![("quality", Json::Str("best".into())), ("limit_gb", Json::Int(30))]));
    assert_eq!(code, 200, "{r:?}");
    assert_eq!((str_of(at(&r, "quality")), num(at(&r, "limit_gb")), int(at(&r, "removed"))), ("best", 30.0, 0));
    let (code, r) = web.post("/api/stems/settings", &body(vec![("quality", Json::Str("sw".into()))]));
    assert_eq!(code, 400, "{r:?}");
    let opts = Json::Object(vec![("paths".into(), Json::List(vec![Json::Str(f[0].into())])), ("quality".into(), Json::Str("fast".into()))]);
    let j = job(&web, "stems_make", opts, false);
    let log = list(at(&j, "lines")).iter().map(|l| str_of(l).to_string()).collect::<Vec<_>>().join("\n");
    assert!(log.contains("Made stems for 1 track "), "{j:?}");
    assert_eq!(entries(&to), 1);
    drop(web);
}

/// Before each track, while Traktor is open, it waits; stopped while waiting, the batch stays to resume; --run-anyway
/// doesn't wait.
#[test]
fn waits_while_traktor_is_open() {
    let lib = library_alone();
    std::fs::create_dir_all(&lib.data).unwrap();
    let m = model(&lib);
    let f = lib.files[0].to_str().unwrap();
    let mut tk = FakeTraktor::new(&lib.tmp.0);
    tk.start();
    let mut c = lib.command(&["stems-cache", "--make", f, "--quality", "fast"]);
    c.env("TRACK_ANALYZER_STEMS_MODEL", &m).env("TRACK_ANALYZER_DEVICE", "cpu").stdout(std::process::Stdio::piped());
    let mut child = c.spawn().unwrap();
    let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let t = std::time::Instant::now();
    loop {
        let l = lines.next().expect("ended before waiting").unwrap();
        if l.contains("Traktor is open: waiting for it to close before the next track") {
            break;
        }
        assert!(t.elapsed().as_secs() < 60, "no wait");
    }
    child.kill().unwrap();
    let _ = child.wait();
    assert!(lib.data.join("stems-queue.json").exists(), "stopped while waiting: the batch stays");
    assert_eq!(entries(&lib.data.join("stems")), 0);
    let out = ok(&lib, &m, &["--resume", "--run-anyway"]);
    assert!(out.contains("Made stems for 1 track ") && !out.contains("waiting"), "{out}");
    tk.stop();
    assert_eq!(entries(&lib.data.join("stems")), 1);
}
