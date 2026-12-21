//! The Setup tab: choosing where Traktor's collection is (pasted, picked or automatic; checked; only from this page)
//! and the page's install and undo-anyway buttons (tests/test_collection_choice.py and test_tools.py's page tests
//! ported, docs/RUST-tests.md).

use crate::common;
use common::*;

const NML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no" ?><NML VERSION="20"><COLLECTION ENTRIES="0"></COLLECTION></NML>"#;

fn traktor_folder(root: &std::path::Path, version: &str) -> std::path::PathBuf {
    let d = root.join("Native Instruments").join(format!("Traktor {version}"));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("collection.nml"), NML).unwrap();
    d
}

fn choose(web: &Web, b: Vec<(&str, Json)>) -> (u16, Json) {
    web.post("/api/traktor/collection", &body(b))
}

fn path_body(p: &str) -> Vec<(&'static str, Json)> {
    vec![("path", Json::Str(p.into()))]
}

/// The collection chosen in settings.json, if any.
fn chosen(lib: &Lib) -> Option<String> {
    let t = std::fs::read_to_string(lib.data.join("settings.json")).unwrap_or_else(|_| "{}".into());
    match get(&store::pyjson::loads(&t).unwrap(), "traktor_collection") {
        Some(Json::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

fn real(p: &std::path::Path) -> String {
    library::pathpy::canonical(p).unwrap().display().to_string()
}

#[test]
fn pasted_path_is_used_everywhere() {
    let lib = library();
    let web = lib.web();
    let d = traktor_folder(&lib.tmp.0.join("Elsewhere"), "4.5.0");
    let nml = d.join("collection.nml");
    let (st, r) = choose(&web, path_body(&format!("\"{}\"", nml.display()))); // Explorer's Copy as path adds the quotes
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&r));
    assert_eq!(chosen(&lib).as_deref(), Some(real(&nml).as_str()));
    // the page's checks and the CLI read it
    assert_eq!(str_of(at(at(&web.get("/api/setup"), "traktor"), "collection")), real(&nml));
    std::fs::remove_file(&nml).unwrap();
    let r = lib.run(&["traktor", "--dry-run"]);
    assert!(r.err.contains("isn't there any more"), "{}", r.both());
    std::fs::write(&nml, NML).unwrap();
    assert_eq!(choose(&web, path_body(&d.display().to_string())).0, 200); // the Traktor folder itself is fine too
    let (st, r) = choose(&web, vec![("auto", Json::Bool(true))]);
    assert_eq!(st, 200);
    assert_eq!(str_of(at(&r, "collection")), real(&lib.nml)); // the one found by itself
    assert_eq!(chosen(&lib), None);
}

#[test]
fn wrong_files_are_refused() {
    let lib = library();
    let web = lib.web();
    let root = lib.tmp.0.join("w");
    let d = traktor_folder(&root, "4.5.0");
    std::fs::create_dir_all(d.join("History")).unwrap();
    let history = d.join("History").join("history_2026y11m02d_20h00m00s.nml");
    std::fs::write(&history, NML).unwrap();
    std::fs::write(root.join("collection.nml"), "not traktor").unwrap();
    for bad in [history, root.join("collection.nml"), root.join("nope.nml"), "".into()] {
        let (st, r) = choose(&web, path_body(&bad.display().to_string()));
        assert_eq!(st, 400, "{bad:?}: {}", store::pyjson::dumps(&r));
        assert!(at(&r, "error").truthy());
    }
    assert_eq!(chosen(&lib), None);
}

#[test]
fn only_this_page_may_choose() {
    let lib = library();
    let web = lib.web();
    let d = traktor_folder(&lib.tmp.0, "4.5.0");
    let b = body(path_body(&d.display().to_string()));
    let (st, _) = web.request_from("http://evil.example", "POST", "/api/traktor/collection", Some(&b));
    assert_eq!(st, 403);
    assert_eq!(chosen(&lib), None);
}

#[test]
fn chosen_collection_gone_says_so() {
    let lib = library();
    let web = lib.web();
    let d = traktor_folder(&lib.tmp.0, "4.5.0");
    assert_eq!(choose(&web, path_body(&d.display().to_string())).0, 200);
    std::fs::remove_file(d.join("collection.nml")).unwrap();
    let r = lib.run(&["traktor", "--dry-run"]);
    assert_ne!(r.code, 0);
    assert!(r.err.contains("isn't there any more"), "{}", r.both());
    lib.scan(); // --nml still wins
}

/// Browse…: the file dialog (osascript on a Mac, zenity on Linux) stood in for by a script on the page's PATH that
/// answers what `answer` holds, or is cancelled when there's no such file.
#[cfg(unix)]
#[test]
fn cancelled_dialog_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let lib = library();
    let bin = lib.tmp.0.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let answer = lib.tmp.0.join("answer");
    for name in ["osascript", "zenity"] {
        std::fs::write(bin.join(name), format!("#!/bin/sh\ncat '{}' 2>/dev/null || exit 1\n", answer.display())).unwrap();
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::ffi::OsString::from(format!("{}:/usr/bin:/bin", bin.display()));
    let web = lib.web_with(&[], &[("PATH", &path)]);
    let (st, r) = choose(&web, vec![("browse", Json::Bool(true))]);
    assert_eq!((st, store::pyjson::dumps(&r)), (200, r#"{"cancelled": true}"#.to_string()));
    assert_eq!(chosen(&lib), None);
    let d = traktor_folder(&lib.tmp.0, "4.5.0");
    std::fs::write(&answer, format!("{}\n", d.join("collection.nml").display())).unwrap();
    let (st, r) = choose(&web, vec![("browse", Json::Bool(true))]);
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&r));
    assert_eq!(str_of(at(&r, "collection")), real(&d.join("collection.nml")));
}

/// The Setup tab draws the install button from setup's `install`, not from whether Homebrew is there; Undo anyway
/// sends force: true (the job's command: page_sync.rs).
#[test]
fn page_buttons() {
    let lib = library();
    let web = lib.web();
    let (st, page) = web.request("GET", "/", None);
    assert_eq!(st, 200);
    assert!(page.contains("st.install[name] ? jb(`su-install-${name}`, st.install[name])"));
    assert!(page.contains(r#"go("install", { tool: "rubberband" })"#));
    assert!(page.contains("write(act, { ...opts, force: true })"));
    let setup = web.get("/api/setup");
    assert!(matches!(get(at(&setup, "install"), "rubberband"), Some(Json::Str(_) | Json::Null)));
}

/// The notice about new music: the tracks in Traktor's collection never scanned, named.
#[test]
fn tracks_not_scanned_are_named() {
    let lib = library();
    let web = lib.web();
    let left = |web: &Web| {
        let d = web.get("/api/setup");
        let sc = at(&d, "scan");
        let names = list(at(sc, "app_not_scanned_names")).iter().map(|n| str_of(n).to_string()).collect::<Vec<_>>();
        (int(at(sc, "app_not_scanned")), names)
    };
    let (n, names) = left(&web);
    assert!(n > 0 && names.len() == (n as usize).min(5), "{n} {names:?}");
    assert!(names.iter().all(|f| !f.contains(['/', '\\'])), "{names:?}");
    lib.scan();
    assert_eq!(left(&web), (0, vec![]));
}

/// The other way: files a folder's scan found that Traktor's collection doesn't have (writes leave them out), named.
#[test]
fn scanned_files_not_in_the_dj_app_are_named() {
    let lib = library();
    let web = lib.web();
    let extra = |web: &Web| {
        let d = web.get("/api/setup");
        let sc = at(&d, "scan");
        let names = list(at(sc, "scanned_not_in_app_names")).iter().map(|n| str_of(n).to_string()).collect::<Vec<_>>();
        (int(at(sc, "scanned_not_in_app")), names)
    };
    lib.scan();
    assert_eq!(extra(&web), (0, vec![]));
    write_flac(&lib.music.join("Only Here.flac"), 330.0, 3.0);
    lib.scan();
    assert_eq!(extra(&web), (1, vec!["Only Here.flac".to_string()]));
}

/// The notice about tracks without a colour: the ones in Traktor that have none there and one suggested here, until one
/// is picked or their colour is held.
#[test]
fn tracks_waiting_for_a_colour_are_counted() {
    let lib = library();
    lib.scan();
    let web = lib.web();
    let count = || int(at(at(&web.get("/api/setup"), "scan"), "uncoloured"));
    let bare: Vec<String> = {
        let d = web.get("/api/tracks");
        list(at(&d, "tracks")).iter().filter(|t| str_of(at(t, "type")) == "track" && !get(t, "traktor_color").is_some_and(Json::truthy)
            && get(t, "color").is_some_and(Json::truthy)).map(|t| str_of(at(t, "path")).to_string()).collect()
    };
    assert!(bare.len() >= 2, "{bare:?}");
    assert_eq!(count(), bare.len() as i64);
    let one = |p: &str| Json::List(vec![Json::Str(p.into())]);
    let mark = |a: Json| web.post("/api/colours/mark", &body(vec![("paths", one(&bare[0])), ("action", a)])).0;
    assert_eq!(mark(Json::Str("Red".into())), 200);
    assert_eq!(count(), bare.len() as i64 - 1);
    assert_eq!(mark(Json::Null), 200);
    assert_eq!(count(), bare.len() as i64);
}

/// The next-step strip (docs/UX.md B1): hidden for good by its ×, done after a sync.
#[test]
fn next_step() {
    let lib = library();
    let web = lib.web();
    let step = |web: &Web, k: &str| at(at(&web.get("/api/setup"), "next_step"), k).clone();
    assert_eq!((step(&web, "hidden"), step(&web, "synced"), step(&web, "pace")), (Json::Bool(false), Json::Bool(false), Json::Null));
    assert_eq!(step(&web, "linux"), Json::Bool(cfg!(target_os = "linux")));
    let hide = |web: &Web, v: Json| web.post("/api/next-step", &body(vec![("hidden", v)])).0;
    assert_eq!(hide(&web, Json::Str("yes".into())), 400);
    assert_eq!(hide(&web, Json::Bool(true)), 200);
    drop(web);
    let web = lib.web(); // kept in settings.json, beside the others
    assert_eq!(step(&web, "hidden"), Json::Bool(true));
    assert_eq!(hide(&web, Json::Bool(false)), 200);
    assert_eq!(step(&web, "hidden"), Json::Bool(false));
    let b = body(vec![("hidden", Json::Bool(true))]);
    assert_eq!(web.request_from("http://evil.example", "POST", "/api/next-step", Some(&b)).0, 403);
    // a write to the DJ app before this version: the sync's record
    std::fs::write(lib.data.join("sync-last.json"), r#"{"app": "traktor", "steps": []}"#).unwrap();
    assert_eq!(step(&web, "synced"), Json::Bool(true));
    std::fs::remove_file(lib.data.join("sync-last.json")).unwrap();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    // a preview isn't a sync; one that ended well is, also after its undo took the record away
    job(&web, "sync", Json::Object(vec![]), true);
    assert_eq!(step(&web, "synced"), Json::Bool(false));
    let j = job(&web, "sync", Json::Object(vec![]), false);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    job(&web, "sync_undo", Json::Object(vec![]), false);
    assert_eq!(step(&web, "synced"), Json::Bool(true));
}

/// Stems on the GPU (gpu.rs, stage 1-6): the Setup tab's Auto / CPU / GPU saved in settings.json and read by the
/// `gpu` command; an environment variable wins; the device line comes from devices.json without opening a model;
/// the buttons' jobs are on the page.
#[test]
fn stems_device() {
    let lib = library();
    let web = lib.web();
    let saved = || {
        let t = std::fs::read_to_string(lib.data.join("settings.json")).unwrap_or_else(|_| "{}".into());
        get(&store::pyjson::loads(&t).unwrap(), "device").cloned()
    };
    let st = web.get("/api/setup");
    let gpu = at(&st, "gpu");
    assert_eq!(get(gpu, "choice"), Some(&Json::Str("auto".into())));
    assert_eq!(get(gpu, "env"), Some(&Json::Null));
    assert_eq!(get(gpu, "device"), Some(&Json::Null), "nothing remembered: the first use tells");
    assert!(matches!(get(gpu, "line"), Some(Json::Str(l)) if l.starts_with("Not used yet: ")), "{gpu:?}");
    if cfg!(target_os = "macos") {
        assert_eq!(get(gpu, "plugin"), Some(&Json::Null));
        assert_eq!(get(at(gpu, "caches"), "ours"), Some(&Json::Int(0)), "HOME is the test's: no compiled models");
    } else {
        assert_eq!(get(at(gpu, "plugin"), "installed"), Some(&Json::Bool(false)));
        assert_eq!(get(gpu, "caches"), Some(&Json::Null));
    }
    // stage 2-5: SC-Former offered with its download, CoreML's copy (macOS) and licence; nothing there to check yet
    assert_eq!((get(gpu, "model_ready"), get(gpu, "loop_model")), (Some(&Json::Bool(false)), Some(&Json::Null)));
    let models = list(at(gpu, "models"));
    assert_eq!(models.len(), 2, "SC-Former, and SubRoformer for Best stems (stems cache)");
    let sub = &models[1];
    assert_eq!((str_of(at(sub, "key")), get(sub, "ready")), ("subroformer", Some(&Json::Bool(false))));
    assert!(str_of(at(sub, "licence_url")).starts_with("https://"), "{sub:?}");
    let m = &models[0];
    assert_eq!((str_of(at(m, "key")), get(m, "ready")), ("scformer", Some(&Json::Bool(false))));
    assert!(str_of(at(m, "licence")).starts_with("MIT") && str_of(at(m, "licence_url")).starts_with("https://"), "{m:?}");
    assert!(matches!(get(m, "mb"), Some(Json::Int(n)) if *n > 10));
    assert_eq!(matches!(get(m, "coreml_mb"), Some(Json::Int(_))), cfg!(target_os = "macos"));
    let out = lib.cli(&["gpu"]).out;
    assert!(out.contains("SC-Former (loop parts): a ") && out.contains("Not downloaded yet: gpu --download scformer"), "{out}");
    let r = lib.command(&["gpu", "--check"]).output().unwrap();
    let out = String::from_utf8_lossy(&r.stdout).into_owned() + &String::from_utf8_lossy(&r.stderr);
    assert!(!r.status.success() && out.contains("Download SC-Former first: Download on the Setup tab"), "{out}");
    assert!(!lib.data.join("models").join("scformer-1").exists(), "Check now downloads nothing: {out}");

    // the page's picker
    let (code, r) = web.post("/api/gpu/device", &body(vec![("device", Json::Str("cpu".into()))]));
    assert_eq!(code, 200, "{r:?}");
    assert_eq!((get(&r, "choice"), get(&r, "line")), (Some(&Json::Str("cpu".into())), Some(&Json::Str("on the CPU only, as chosen".into()))));
    assert_eq!(saved(), Some(Json::Str("cpu".into())));
    let (code, _) = web.post("/api/gpu/device", &body(vec![("device", Json::Str("npu".into()))]));
    assert_ne!(code, 200);
    assert_eq!(saved(), Some(Json::Str("cpu".into())), "a bad value changes nothing");

    // the command line reads and saves the same choice; Auto removes it
    let out = lib.cli(&["gpu"]).out;
    assert!(out.contains("Stems run on the CPU only, as chosen.") && out.contains("Device: cpu."), "{out}");
    lib.cli(&["gpu", "--use", "gpu"]);
    assert_eq!(saved(), Some(Json::Str("gpu".into())));
    lib.cli(&["gpu", "--use", "auto"]);
    assert_eq!(saved(), None);
    // an environment variable wins, and is named
    let r = lib.command(&["gpu"]).env("TRACK_ANALYZER_DEVICE", "cpu").output().unwrap();
    let out = String::from_utf8_lossy(&r.stdout);
    assert!(out.contains("Stems run on the CPU only, as chosen.") && out.contains("(from TRACK_ANALYZER_DEVICE=cpu)"), "{out}");

    // a device remembered by another app version is checked again on the next use (the line is for the model loop parts
    // use: SC-Former, also before it's downloaded)
    let gpu_name = if cfg!(target_os = "macos") { "coreml" } else { "webgpu" };
    std::fs::write(lib.data.join("devices.json"), format!(r#"{{"scformer": {{"{gpu_name}": {{"ok": true, "snr_db": 89.0, "reason": "", "adapter": "Some GPU", "sha": "x", "fingerprint": "y", "app": "0.0.1"}}}}}}"#)).unwrap();
    if cfg!(target_os = "macos") {
        let out = lib.cli(&["gpu", "--use", "gpu"]).out;
        assert!(out.contains("Stems: Checked again after the update: "), "{out}");
        lib.cli(&["gpu", "--use", "auto"]);
    }

    let (_, page) = web.request("GET", "/", None);
    for js in [r#"go("install", { tool: "webgpu" })"#, r#"go("gpu_check", {})"#, r#"go("gpu_clear", {})"#, r#"go("gpu_download", { model: m.key })"#, r#"startJob("own_model", { file: copied }"#, r#"go("own_check", {})"#, r#"go("own_remove", {})"#, r#"postJSON("/api/gpu/device""#] {
        assert!(page.contains(js), "{js}");
    }
}

/// The user's own stems model (gpu.rs, stage 2-6c), on a made-up checkpoint and a stand-in network with SW's inputs,
/// outputs and shipped sidecar (TRACK_ANALYZER_OWN_GRAPH, this build only): another file is refused by its size before
/// it's copied, or by its sha256 in the job; the right one is uploaded, built and its copy deleted; checked on the
/// chosen device, with the reason when the GPU isn't used; removed again; downloaded instead (TRACK_ANALYZER_OWN_URL, a
/// file:// stand-in for its uploader's page), built and the download deleted, a wrong download refused and deleted
/// too; and the same from the command line, which only reads the file where it is. CoreML is real on macOS; elsewhere
/// the WebGPU plugin is named but not there.
#[test]
fn own_stems_model() {
    use std::io::{Read, Write};
    let lib = library();
    let g = lib.tmp.0.join("graph");
    std::fs::create_dir_all(&g).unwrap();
    // each stem's weight is in the checkpoint; the graph that ships lacks it. accel::onnx writes the finished model too
    // (constants last, as own_model.rs adds them), so the build is checked against another encoder's bytes.
    let w = [0.1f32, 0.2, 0.3, 0.15, 0.05, 0.12];
    let ckpt = [&b"PK-ish"[..], &w.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()].concat();
    let mut net = separate::accel::onnx::Graph::default();
    net.input("spec", &[1, 1151, 4100]).constant_i64("axis1", &[1]).node("Unsqueeze", &["spec", "axis1"], &["x"])
        .node("Mul", &["x", "w"], &["mask"]).output("mask", &[1, 6, 1151, 4100]);
    let (graph_file, graph_len) = (net.model(), net.graph().len());
    let model = net.constant("w", &[1, 6, 1, 1], &w).model();
    let sha = |b: &[u8]| {
        let p = lib.tmp.0.join("sha");
        std::fs::write(&p, b).unwrap();
        library::model_files::sha256_file(&p).unwrap()
    };
    std::fs::write(g.join("sw.graph.onnx"), &graph_file).unwrap();
    std::fs::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/stems/sw-own-1/sw.json"), g.join("sw.json")).unwrap();
    std::fs::write(g.join("sw.map.tsv"), format!(
        "#ckpt_size\t{}\n#ckpt_sha256\t{}\n#graph_at\t{}\n#graph_len\t{graph_len}\n#onnx_size\t{}\n#onnx_sha256\t{}\nw\t1,6,1,1\t6\t-\n",
        ckpt.len(), sha(&ckpt), graph_file.len() - graph_len, model.len(), sha(&model))).unwrap();

    // a plugin by hand that isn't there: nothing is downloaded where WebGPU would be tried
    let nope = lib.tmp.0.join("no-plugin").join(demucs::PLUGIN_FILE);
    // Download's source: the checkpoint as a file:// URL
    let served = lib.tmp.0.join("served");
    std::fs::create_dir_all(&served).unwrap();
    std::fs::write(served.join("good.ckpt"), &ckpt).unwrap();
    std::fs::write(served.join("bad.ckpt"), vec![7; ckpt.len()]).unwrap();
    let url = |name: &str| {
        let p = served.join(name).to_string_lossy().replace('\\', "/");
        std::ffi::OsString::from(if p.starts_with('/') { format!("file://{p}") } else { format!("file:///{p}") })
    };
    let good = url("good.ckpt");
    let web = lib.web_with(&[], &[("TRACK_ANALYZER_OWN_GRAPH", g.as_os_str()), ("TRACK_ANALYZER_WEBGPU_PLUGIN", nope.as_os_str()),
                                  ("TRACK_ANALYZER_OWN_URL", good.as_os_str())]);
    let own = || at(at(&web.get("/api/setup"), "gpu"), "own").clone();
    let o = own();
    assert_eq!((str_of(at(&o, "ckpt")), int(at(&o, "ckpt_size")), at(&o, "ready").truthy()), ("BS-Rofo-SW-Fixed.ckpt", ckpt.len() as i64, false));
    assert_eq!(get(&o, "line"), Some(&Json::Null));
    let uploads = lib.data.join("uploads");
    let built = lib.data.join("models").join("sw-own-1").join("sw.onnx");
    let send = |name: &str, bytes: &[u8]| -> (String, Json) {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", web.port)).unwrap();
        write!(s, "POST /api/own-model-upload?name={name} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Track-Analyzer: upload\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", web.port, bytes.len()).unwrap();
        s.write_all(bytes).unwrap();
        let mut a = String::new();
        s.read_to_string(&mut a).unwrap();
        let (head, b) = a.split_once("\r\n\r\n").unwrap();
        (head.lines().next().unwrap().to_string(), store::pyjson::loads(&b[b.find('{').unwrap()..=b.rfind('}').unwrap()]).unwrap())
    };
    let opts = |p: &str| Json::Object(vec![("file".into(), Json::Str(p.into()))]);
    // the copy goes just after the job is shown as ended
    let copy_gone = || {
        let t = std::time::Instant::now();
        while uploads.exists() {
            assert!(t.elapsed().as_secs() < 10, "the uploaded copy is still there");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };

    // another file: its size, before a byte of it is kept
    let (st, r) = send("other.ckpt", &[0; 10]);
    assert!(!st.contains("200") && str_of(at(&r, "error")).contains("other.ckpt isn't the BS-Rofo-SW-Fixed.ckpt this app accepts: it has 10 bytes"), "{st} {r:?}");
    assert!(!uploads.exists());
    // the right size, other bytes: the job says so, and nothing is left
    let (st, r) = send("mine.ckpt", &vec![7; ckpt.len()]);
    assert!(st.contains("200") && uploads.join("mine.ckpt").is_file(), "{st} {r:?}");
    let j = job(&web, "own_model", opts(str_of(at(&r, "path"))), false);
    assert!(str_of(at(&j, "error")).contains("its sha256 differs"), "{j:?}");
    assert!(!built.exists());
    copy_gone();
    // nothing to check yet
    assert!(str_of(at(&job(&web, "own_check", Json::Object(vec![]), false), "error")).contains("BS-RoFormer SW isn't added yet"));

    // the file itself: built, the copy deleted
    let (_, r) = send("mine.ckpt", &ckpt);
    let j = job(&web, "own_model", opts(str_of(at(&r, "path"))), false);
    assert!(!at(&j, "error").truthy(), "{j:?}");
    assert_eq!(std::fs::read(&built).unwrap(), model);
    copy_gone();
    let o = own();
    assert!(at(&o, "ready").truthy() && matches!(get(&o, "line"), Some(Json::Str(_))), "{o:?}");
    assert!(!at(at(&web.get("/api/setup"), "gpu"), "model_ready").truthy(), "Check now leaves it out");
    // Check SW…: opened as stems would be, and its device line then says what it runs on
    let mac = cfg!(target_os = "macos");
    let j = job(&web, "own_check", Json::Object(vec![]), false);
    let log = list(at(&j, "lines")).iter().map(|l| str_of(l)).collect::<Vec<_>>().join("\n");
    assert!(!at(&j, "error").truthy() && log.contains("Checking BS-RoFormer SW on Auto") && log.contains(if mac { "✓ BS-RoFormer SW runs on the GPU (CoreML, " } else { "Details: CPU; WebGPU not used: " }), "{log}");
    assert!(log.contains("  Timing it on ") && log.contains("Speed on this computer: about "), "Check SW… times it too, and says so first: {log}");
    let o = own();
    if mac {
        assert!(str_of(at(&o, "line")).starts_with("on the GPU (CoreML, Apple ") && str_of(at(&o, "device")) == "CoreML", "{o:?}");
    }
    assert!(matches!(get(&o, "speed"), Some(Json::Float(x)) if *x > 0.0), "its speed, for the row and Make stems: {o:?}");

    let j = job(&web, "own_remove", Json::Object(vec![]), false);
    assert!(!at(&j, "error").truthy() && !built.parent().unwrap().exists(), "{j:?}");
    assert!(!at(&own(), "ready").truthy());

    // Download SW: fetched, built, the download deleted; the bar moves (curl's meter read, not shown raw)
    assert_eq!(str_of(at(&own(), "source")), "huggingface.co/enerjazzer/BS-ROFO-SW-Fixed");
    let j = job(&web, "gpu_download", Json::Object(vec![("model".into(), Json::Str("sw".into()))]), false);
    let log = store::pyjson::dumps(&j);
    assert!(!at(&j, "error").truthy() && log.contains("Step 1 of 2: downloading BS-Rofo-SW-Fixed.ckpt") && log.contains("The download is deleted"), "{log}");
    assert!(!log.contains("Dload"), "{log}");
    assert_eq!(std::fs::read(&built).unwrap(), model);
    let left: Vec<_> = std::fs::read_dir(lib.data.join("models")).unwrap().flatten().map(|e| e.file_name()).filter(|n| n.to_string_lossy().contains(".ckpt")).collect();
    assert!(left.is_empty(), "{left:?}");
    assert!(at(&own(), "ready").truthy());
    let j = job(&web, "gpu_download", Json::Object(vec![("model".into(), Json::Str("sw".into()))]), false);
    assert!(store::pyjson::dumps(&j).contains("added already: nothing to download"), "{j:?}");
    assert!(!at(&job(&web, "own_remove", Json::Object(vec![]), false), "error").truthy());

    // the command line: the file is read where it is, and stays
    let file = lib.tmp.0.join("my own.ckpt");
    std::fs::write(&file, &ckpt).unwrap();
    let fail = std::cell::Cell::new("");
    let from = std::cell::RefCell::new(good.clone());
    let cli = |args: &[&str]| {
        let mut c = lib.command(&[&["gpu"][..], args].concat());
        c.env("TRACK_ANALYZER_OWN_GRAPH", &g).env("TRACK_ANALYZER_WEBGPU_PLUGIN", &nope).env("TRACK_ANALYZER_OWN_URL", &*from.borrow());
        if args.contains(&"--check-own") {
            c.env("TRACK_ANALYZER_ACCEL_FAIL", fail.get());
        }
        let r = c.output().unwrap();
        (r.status.success(), String::from_utf8_lossy(&r.stdout).into_owned() + &String::from_utf8_lossy(&r.stderr))
    };
    let (_, out) = cli(&[]);
    assert!(out.contains("BS-RoFormer SW: not added. Download it: gpu --download sw") && out.contains("gpu --own-model FILE"), "{out}");
    // a download that isn't the file: refused by its sha256, and deleted; a source that isn't there: said
    *from.borrow_mut() = url("bad.ckpt");
    let (ok, out) = cli(&["--download", "sw"]);
    assert!(!ok && out.contains("its sha256 differs") && !built.exists() && !lib.data.join("models").join("BS-Rofo-SW-Fixed.ckpt").exists(), "{out}");
    *from.borrow_mut() = url("gone.ckpt");
    let (ok, out) = cli(&["--download", "sw"]);
    assert!(!ok && out.contains("couldn't download BS-Rofo-SW-Fixed.ckpt from huggingface.co/enerjazzer/BS-ROFO-SW-Fixed"), "{out}");
    let (ok, out) = cli(&["--own-model", file.to_str().unwrap()]);
    assert!(ok && out.contains("BS-RoFormer SW: added in ") && out.contains("[100/100"), "{out}");
    assert!(std::fs::read(&built).unwrap() == model && std::fs::read(&file).unwrap() == ckpt);
    // --check-own: checked against the CPU again although the page's check is remembered (on a Mac: no GPU here
    // otherwise); then the GPU's stems wrong (faked): the CPU and why
    let compiled = lib.home.join("Library/Caches/track-analyzer/coreml/sw");
    let (ok, out) = cli(&["--check-own"]);
    assert!(ok && out.contains(if mac { "Checking BS-RoFormer SW on Auto. First, macOS compiles it for this Mac's GPU (about 4 minutes, up to 11 GB of memory, once)…" } else { "Checking BS-RoFormer SW on Auto…" })
        && out.contains("; opened in ") && out.contains("checked now") == mac, "{out}");
    assert!(out.contains(if mac { "Details: CoreML (" } else { "Details: CPU; WebGPU not used: the WebGPU plugin isn't at " }), "{out}");
    assert_eq!(compiled.is_dir(), mac);
    let _ = std::fs::remove_file(lib.data.join("devices.json"));
    fail.set("coreml:check");
    let (ok, out) = cli(&["--check-own"]);
    assert!(ok && out.contains("Details: CPU; ") && out.contains("CoreML not used: its stems didn't match the CPU's") == mac, "{out}");
    assert_eq!(out.contains("✗ BS-RoFormer SW doesn't use the GPU (CoreML): its stems didn't match the CPU's"), mac, "{out}");
    // a file that isn't a model any more (its size unchanged): an error, not a crash
    std::fs::write(&built, vec![7; model.len()]).unwrap();
    let (ok, out) = cli(&["--check-own"]);
    assert!(!ok && out.contains("separate: ") && !out.contains("panicked"), "{out}");
    let (_, out) = cli(&["--remove-own"]);
    assert!(out.contains("BS-RoFormer SW: removed, ") && !built.exists() && !compiled.exists() && file.is_file(), "{out}");
    let (ok, out) = cli(&["--check-own"]);
    assert!(!ok && out.contains("BS-RoFormer SW isn't added yet"), "{out}");
    let (_, out) = cli(&["--remove-own"]);
    assert!(out.contains("nothing to remove"), "{out}");
    let (ok, out) = cli(&["--own-model", g.join("sw.json").to_str().unwrap()]);
    assert!(!ok && out.contains("its size differs"), "{out}");
}

/// The header's Lexicon check, for the chosen DJ app: Traktor's tracks or Rekordbox's that Lexicon doesn't have yet.
#[test]
fn tracks_lexicon_is_missing_in_either_app() {
    let lib = library();
    let lx = if cfg!(windows) { lib.home.join("AppData").join("Roaming") } else { lib.home.join("Library").join("Application Support") }
        .join("lexicon").join("main.db");
    std::fs::create_dir_all(lx.parent().unwrap()).unwrap();
    let c = rusqlite::Connection::open(&lx).unwrap();
    c.execute("CREATE TABLE Track (location TEXT)", []).unwrap();
    c.execute("INSERT INTO Track VALUES (?1)", [lib.files[0].to_str().unwrap()]).unwrap();
    drop(c);
    let count = || int(at(&lib.web().get("/api/lexicon/missing"), "count"));
    let in_traktor = count();
    assert!(in_traktor > 0);
    // Rekordbox holding the first two tracks: Lexicon has the first, so one is missing
    let db = make_master_db(&lib.tmp.0.join("rekordbox"), &lib.files[..2], &[], None, &[]);
    lib.choose_rekordbox(&db);
    let d = lib.web().get("/api/lexicon/missing");
    assert_eq!(int(at(&d, "count")), 1, "{}", store::pyjson::dumps(&d));
    assert_eq!(str_of(&list(at(&d, "missing"))[0]), lib.files[1].file_name().unwrap().to_str().unwrap());
}
