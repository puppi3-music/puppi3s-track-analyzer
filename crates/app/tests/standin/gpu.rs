//! The GPU layer as the app runs it, on Demucs's stand-in (demucs::stand_in_model, taken through
//! TRACK_ANALYZER_DEMUCS_MODEL in this build only): `gpu --check` on each device choice, failures faked with
//! TRACK_ANALYZER_ACCEL_FAIL and the reasons the command and the Setup tab then give, and what devices.json keeps.
//! CoreML is real on macOS; elsewhere WebGPU's plugin is named but not there (no download in the tests), so the
//! CPU is used with that reason (the CI smoke check runs the real plugin).

use crate::common;
use common::*;
use store::pyjson::Json;

#[test]
fn gpu_check_fallbacks_and_reasons() {
    let lib = library();
    std::fs::create_dir_all(&lib.data).unwrap();
    let model = lib.data.join("stand-in-htdemucs.onnx");
    std::fs::write(&model, demucs::stand_in_model()).unwrap();
    let nope = lib.data.join("no-plugin").join(demucs::PLUGIN_FILE);
    let gpu = |args: &[&str], env: &[(&str, &str)]| {
        let mut c = lib.command(&[&["gpu"][..], args].concat());
        c.env("TRACK_ANALYZER_DEMUCS_MODEL", &model).env("TRACK_ANALYZER_WEBGPU_PLUGIN", &nope);
        for (k, v) in env {
            c.env(k, v);
        }
        let r = c.output().unwrap();
        let out = String::from_utf8_lossy(&r.stdout).into_owned() + &String::from_utf8_lossy(&r.stderr);
        assert!(r.status.success(), "gpu {args:?} {env:?}: {out}");
        out
    };
    let devices = || std::fs::read_to_string(lib.data.join("devices.json")).unwrap_or_default();
    let no_plugin = format!("WebGPU not used: the WebGPU plugin isn't at {}", nope.display());

    // the CPU chosen: nothing else tried, nothing downloaded, nothing remembered
    let out = gpu(&["--check"], &[("TRACK_ANALYZER_DEVICE", "cpu")]);
    assert!(out.contains("Demucs runs on the CPU only, as TRACK_ANALYZER_DEVICE=cpu says.") && out.contains("  Details: CPU; opened in "), "{out}");
    assert!(!out.contains("Speed on this computer"), "Demucs isn't timed (only the stems cache's models are): {out}");
    assert!(!out.contains("  download  "), "nothing downloaded: {out}");
    assert!(!lib.data.join("models").join("htdemucs.onnx").exists());
    assert_eq!(devices(), "");

    if !cfg!(target_os = "macos") {
        // Auto: WebGPU passed over with its reason, the CPU used
        let out = gpu(&["--check"], &[]);
        assert!(out.contains(&format!("Details: CPU; {no_plugin}; opened in ")), "{out}");
        assert!(out.contains("✗ Demucs doesn't use the GPU (WebGPU): the WebGPU plugin isn't at ") && out.contains("It runs on the CPU, which is slower."), "{out}");
        let out = gpu(&["--check"], &[("TRACK_ANALYZER_ACCEL_FAIL", "webgpu:open")]);
        assert!(out.contains(&no_plugin), "a faked failure of a device that isn't there changes nothing: {out}");
        assert_eq!(devices(), "");
        return;
    }

    // macOS, Auto: CoreML, checked against the CPU the first time (Demucs's own check chunk), then remembered
    let out = gpu(&["--check"], &[]);
    assert!(out.starts_with("This check makes sure stems come out right on the GPU: "), "what it does, first: {out}");
    assert!(out.contains("Checking Demucs on Auto. First, macOS compiles it for this Mac's GPU (about 35-50 s, once)…"), "{out}");
    assert!(out.contains("  Comparing its stems on the GPU with the CPU's, on a short test sound…"), "{out}");
    assert!(out.contains("✓ Demucs runs on the GPU (CoreML, Apple ") && out.contains(": its stems match the CPU's."), "{out}");
    assert!(out.contains("  Details: CoreML (") && out.contains("(checked now); opened in "), "{out}");
    assert!(devices().contains(r#""ok": true"#), "{}", devices());
    // Check now again: compiled already (no compile said), but checked against the CPU again all the same
    let out = gpu(&["--check"], &[]);
    assert!(out.contains("Checking Demucs on Auto…") && out.contains("  Comparing its stems on the GPU with the CPU's"), "{out}");
    assert!(out.contains("✓ Demucs runs on the GPU (CoreML") && out.contains("(checked now)"), "checked again: {out}");
    // the device line, read from devices.json without opening anything (no dB: the stand-in's stems match the CPU's
    // bit for bit, an infinite SNR, which devices.json keeps as null)
    let out = gpu(&[], &[]);
    assert!(out.contains("Stems run on the GPU (CoreML, Apple ") && out.contains("its stems match the CPU's."), "{out}");

    // the check failing (faked; devices.json removed so it runs): the CPU, and why, on the command line and the page
    std::fs::remove_file(lib.data.join("devices.json")).unwrap();
    let out = gpu(&["--check"], &[("TRACK_ANALYZER_ACCEL_FAIL", "coreml:check")]);
    let bad = "CoreML not used: its stems didn't match the CPU's (20.0 dB, 60 needed), so they'd come out wrong";
    assert!(out.contains(&format!("Details: CPU; {bad}; {no_plugin}; opened in ")), "{out}");
    let verdict = "✗ Demucs doesn't use the GPU (CoreML): its stems didn't match the CPU's (20.0 dB, 60 needed), so they'd come out wrong. It runs on the CPU, which is slower.";
    assert!(out.contains(verdict), "the first device passed over, in words: {out}");
    let j = store::pyjson::loads(&devices()).unwrap();
    assert_eq!(get(at(at(&j, "htdemucs"), "coreml"), "ok"), Some(&Json::Bool(false)));
    // remembered: the line says so (nothing opened)
    let out = gpu(&[], &[]);
    assert!(out.contains("Stems run on the CPU (slower): the GPU isn't used.") && out.contains("CoreML (") && out.contains("isn't used: its stems didn't match"), "{out}");
    // the page's Check now checks again, still faked to fail
    let fake = std::ffi::OsStr::new("coreml:check");
    let web = lib.web_with(&[], &[("TRACK_ANALYZER_DEMUCS_MODEL", model.as_os_str()), ("TRACK_ANALYZER_ACCEL_FAIL", fake)]);
    let st = web.get("/api/setup");
    let g = at(&st, "gpu");
    assert_eq!(str_of(at(g, "line")), "on the CPU (slower): the GPU isn't used");
    assert!(list(at(g, "why")).iter().any(|w| str_of(w).contains("its stems didn't match the CPU's")), "{g:?}");
    // Check now on the page: the same words in its log, and the GPU passed over as the job's warning (its toast)
    let j = job(&web, "gpu_check", Json::Object(vec![]), false);
    let log = list(at(&j, "lines")).iter().map(|l| str_of(l)).collect::<Vec<_>>().join("\n");
    assert!(!at(&j, "error").truthy() && log.contains("✗ Demucs doesn't use the GPU (CoreML)"), "{j:?}");
    assert!(!log.contains("gpu --") && !log.contains("Stems run "), "no command line, and the status is the tab's own: {log}");
    assert_eq!(str_of(at(at(&j, "result"), "warning")), &verdict[4..]);
    drop(web);
    // a GPU remembered as failing is tried again by Check now: working now, it's used and remembered so
    let out = gpu(&["--check"], &[]);
    assert!(out.contains("✓ Demucs runs on the GPU (CoreML") && out.contains("(checked now)"), "tried again: {out}");
    let j = store::pyjson::loads(&devices()).unwrap();
    assert_eq!(get(at(at(&j, "htdemucs"), "coreml"), "ok"), Some(&Json::Bool(true)));
    assert!(gpu(&[], &[]).contains("Stems run on the GPU (CoreML"));

    // CoreML failing to open (faked): passed over, remembered with the error
    std::fs::remove_file(lib.data.join("devices.json")).unwrap();
    let out = gpu(&["--check"], &[("TRACK_ANALYZER_ACCEL_FAIL", "coreml:open")]);
    assert!(out.contains("Details: CPU; CoreML not used: it didn't open: faked failure (TRACK_ANALYZER_ACCEL_FAIL)"), "{out}");
    assert!(out.contains("✗ Demucs doesn't use the GPU (CoreML): it didn't open: faked failure"), "{out}");
    // asked for by name: the same, the choice named
    std::fs::remove_file(lib.data.join("devices.json")).unwrap();
    let out = gpu(&["--check"], &[("TRACK_ANALYZER_DEVICE", "gpu"), ("TRACK_ANALYZER_ACCEL_FAIL", "coreml:open")]);
    assert!(out.contains("Checking Demucs on CoreML") && out.contains("Details: CPU; CoreML not used: it didn't open"), "{out}");

    // its compile in the test's HOME, and --clear-cache removes it
    let cache = lib.home.join("Library/Caches/track-analyzer/coreml/htdemucs");
    assert!(cache.is_dir());
    let out = gpu(&["--clear-cache"], &[]);
    assert!(out.contains("Cleared the compiled models"), "{out}");
    assert!(!cache.exists());
}
