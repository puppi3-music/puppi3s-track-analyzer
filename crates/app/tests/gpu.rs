//! The GPU layer as the app runs it, on Demucs's stand-in (demucs::stand_in_model, taken through
//! TRACK_ANALYZER_DEMUCS_MODEL in this build only): `gpu --check` on each device choice, failures faked with
//! TRACK_ANALYZER_ACCEL_FAIL and the reasons the command and the Setup tab then give, and what devices.json keeps.
//! CoreML is real on macOS; elsewhere WebGPU's plugin is named but not there (no download in the tests), so the
//! CPU is used with that reason (the CI smoke check runs the real plugin).

mod common;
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
    assert!(out.contains("Stems: CPU (opened in "), "{out}");
    assert!(!out.contains("  download  "), "nothing downloaded: {out}");
    assert!(!lib.data.join("models").join("htdemucs.onnx").exists());
    assert_eq!(devices(), "");

    if !cfg!(target_os = "macos") {
        // Auto: WebGPU passed over with its reason, the CPU used
        let out = gpu(&["--check"], &[]);
        assert!(out.contains(&format!("Stems: CPU; {no_plugin} (opened in ")), "{out}");
        let out = gpu(&["--check"], &[("TRACK_ANALYZER_ACCEL_FAIL", "webgpu:open")]);
        assert!(out.contains(&no_plugin), "a faked failure of a device that isn't there changes nothing: {out}");
        assert_eq!(devices(), "");
        return;
    }

    // macOS, Auto: CoreML, checked against the CPU the first time (Demucs's own check chunk), then remembered
    let out = gpu(&["--check"], &[]);
    assert!(out.contains("Stems: CoreML (") && out.contains("(checked now) (opened in "), "{out}");
    assert!(devices().contains(r#""ok": true"#), "{}", devices());
    let out = gpu(&["--check"], &[]);
    assert!(out.contains("Stems: CoreML (") && !out.contains("checked now"), "{out}");
    // the device line, read from devices.json without opening anything (no dB: the stand-in's stems match the CPU's
    // bit for bit, an infinite SNR, which devices.json keeps as null)
    let out = gpu(&[], &[]);
    assert!(out.contains("Stems: CoreML (Apple "), "{out}");

    // the check failing (faked; devices.json removed so it runs): the CPU, and why, on the command line and the page
    std::fs::remove_file(lib.data.join("devices.json")).unwrap();
    let out = gpu(&["--check"], &[("TRACK_ANALYZER_ACCEL_FAIL", "coreml:check")]);
    let bad = "CoreML not used: its stems didn't match the CPU's (20.0 dB, 60 needed), so they'd come out wrong";
    assert!(out.contains(&format!("Stems: CPU; {bad}; {no_plugin}")), "{out}");
    let j = store::pyjson::loads(&devices()).unwrap();
    assert_eq!(get(at(at(&j, "htdemucs"), "coreml"), "ok"), Some(&Json::Bool(false)));
    // remembered: the next run passes CoreML over without the fake, and the line says so
    let out = gpu(&["--check"], &[]);
    assert!(out.contains(&format!("Stems: CPU; {bad}")), "{out}");
    let out = gpu(&[], &[]);
    assert!(out.contains("Stems: CPU") && out.contains("CoreML (") && out.contains("isn't used: its stems didn't match"), "{out}");
    let web = lib.web_with(&[], &[("TRACK_ANALYZER_DEMUCS_MODEL", model.as_os_str())]);
    let st = web.get("/api/setup");
    let g = at(&st, "gpu");
    assert_eq!(str_of(at(g, "line")), "CPU");
    assert!(list(at(g, "why")).iter().any(|w| str_of(w).contains("its stems didn't match the CPU's")), "{g:?}");
    drop(web);

    // CoreML failing to open (faked): passed over, remembered with the error
    std::fs::remove_file(lib.data.join("devices.json")).unwrap();
    let out = gpu(&["--check"], &[("TRACK_ANALYZER_ACCEL_FAIL", "coreml:open")]);
    assert!(out.contains("Stems: CPU; CoreML not used: it didn't open: faked failure (TRACK_ANALYZER_ACCEL_FAIL)"), "{out}");
    // asked for by name: the same, the choice named
    std::fs::remove_file(lib.data.join("devices.json")).unwrap();
    let out = gpu(&["--check"], &[("TRACK_ANALYZER_DEVICE", "gpu"), ("TRACK_ANALYZER_ACCEL_FAIL", "coreml:open")]);
    assert!(out.contains("Opening Demucs on CoreML") && out.contains("Stems: CPU; CoreML not used: it didn't open"), "{out}");

    // its compile in the test's HOME, and --clear-cache removes it
    let cache = lib.home.join("Library/Caches/track-analyzer/coreml/htdemucs");
    assert!(cache.is_dir());
    let out = gpu(&["--clear-cache"], &[]);
    assert!(out.contains("Cleared the compiled models"), "{out}");
    assert!(!cache.exists());
}
