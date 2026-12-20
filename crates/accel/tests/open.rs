//! accel::open end to end on a stand-in model (accel::onnx): the device order, each reason a device is passed over,
//! faked failures (TRACK_ANALYZER_ACCEL_FAIL), and what devices.json and the CoreML cache keep, keyed by the model's
//! bytes and the app's version. One test, in its own process, since it sets environment variables. CoreML is real
//! (macOS only); WebGPU has no plugin here (the CI smoke check tries it with one).

use std::path::{Path, PathBuf};

use accel::ort::session::Session;
use accel::ort::value::Tensor;
use accel::{Config, Device, Model, open};

const N: usize = 4096;

/// y = x * scale
fn model(scale: f32) -> Vec<u8> {
    let mut g = accel::onnx::Graph::default();
    g.input("x", &[1, N]).constant("scale", &[1], &[scale]).node("Mul", &["x", "scale"], &["y"]).output("y", &[1, N]);
    g.model()
}

fn input() -> Vec<f32> {
    (0..N).map(|i| (i as f32 * 0.05).sin() * 0.5 + (i % 7) as f32 * 0.01).collect()
}

fn check(s: &mut Session) -> Result<Vec<f32>, String> {
    let x = Tensor::from_array(([1usize, N], input().into_boxed_slice())).map_err(|e| e.to_string())?;
    let out = s.run(accel::ort::inputs!["x" => x]).map_err(|e| e.to_string())?;
    Ok(out["y"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?.1.to_vec())
}

fn reasons(info: &accel::DeviceInfo) -> Vec<(Device, &str)> {
    info.fallbacks.iter().map(|(d, r)| (*d, r.as_str())).collect()
}

fn entry(p: &Path, dev: &str) -> String {
    let j = store::pyjson::loads(&std::fs::read_to_string(p).unwrap()).unwrap();
    let store::pyjson::Json::Object(models) = j else { panic!() };
    let (_, m) = models.iter().find(|(k, _)| k == "accel-test").unwrap();
    let store::pyjson::Json::Object(devs) = m else { panic!() };
    store::pyjson::dumps(&devs.iter().find(|(k, _)| k == dev).unwrap().1)
}

fn set(k: &str, v: Option<&str>) {
    // SAFETY: this is the process's only test, and nothing else runs while it changes the environment
    unsafe {
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
}

#[test]
fn devices_fallbacks_and_memory() {
    let tmp: PathBuf = std::env::temp_dir().join(format!("accel-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("plugins")).unwrap();
    for k in ["TRACK_ANALYZER_WEBGPU_PLUGIN", "TRACK_ANALYZER_ACCEL_FAIL", "TRACK_ANALYZER_DEVICE", "TRACK_ANALYZER_DEMUCS_DEVICE"] {
        set(k, None);
    }
    // the CoreML cache (coreml_root) goes under HOME
    set("HOME", Some(tmp.join("home").to_str().unwrap()));
    let json = tmp.join("devices.json");
    let cfg = |app: &str| Config {
        devices_json: Some(json.clone()),
        plugin_dir: Some(tmp.join("plugins")),
        plugin_missing: None,
        app_version: app.into(),
        say: None,
        recheck: false,
    };
    let half = model(0.5);
    let m = Model { id: "accel-test", bytes: &half, check: &check };
    let want: Vec<f32> = input().iter().map(|v| v * 0.5).collect();
    let no_plugin = (Device::WebGpu, "the WebGPU plugin isn't installed");

    // the CPU asked for: nothing tried before it, nothing remembered, the model's own output
    let (mut s, info) = open(&m, Device::Cpu, &cfg("1.0")).unwrap();
    assert_eq!((info.device, info.snr_db, info.checked_now), (Device::Cpu, None, false));
    assert!(info.fallbacks.is_empty() && info.summary() == "CPU");
    assert_eq!(check(&mut s).unwrap(), want);
    assert!(!json.exists());

    // WebGPU asked for, without its plugin: the next device (CoreML on macOS, else the CPU), and why. Nothing is
    // remembered here (devices_json None), so CoreML is checked each time.
    let next = if cfg!(target_os = "macos") { Device::CoreMl } else { Device::Cpu };
    let quiet = Config { devices_json: None, ..cfg("1.0") };
    let (_, info) = open(&m, Device::WebGpu, &quiet).unwrap();
    assert_eq!((info.device, reasons(&info)[0]), (next, no_plugin));
    assert!(info.summary().ends_with("; WebGPU not used: the WebGPU plugin isn't installed"), "{}", info.summary());
    // the app's failed download, said instead
    let c = Config { plugin_missing: Some("couldn't download it (no network)".into()), ..quiet.clone() };
    assert_eq!(reasons(&open(&m, Device::WebGpu, &c).unwrap().1)[0], (Device::WebGpu, "couldn't download it (no network)"));
    // a plugin named by the variable that isn't there
    let nope = tmp.join("nope").join(accel::PLUGIN_FILE);
    set("TRACK_ANALYZER_WEBGPU_PLUGIN", Some(nope.to_str().unwrap()));
    let (_, info) = open(&m, Device::WebGpu, &quiet).unwrap();
    assert_eq!(reasons(&info)[0].1, format!("the WebGPU plugin isn't at {}", nope.display()));
    set("TRACK_ANALYZER_WEBGPU_PLUGIN", None);
    // faked failures of a device that isn't there change nothing
    set("TRACK_ANALYZER_ACCEL_FAIL", Some("webgpu:open,webgpu:check"));
    assert_eq!(reasons(&open(&m, Device::WebGpu, &quiet).unwrap().1)[0], no_plugin);
    set("TRACK_ANALYZER_ACCEL_FAIL", None);
    // with devices.json: a device that isn't there is never remembered (it may be installed later)
    let (_, info) = open(&m, Device::WebGpu, &Config { devices_json: Some(json.clone()), ..quiet.clone() }).unwrap();
    assert_eq!(reasons(&info)[0], no_plugin);
    assert!(!json.exists() || !std::fs::read_to_string(&json).unwrap().contains("webgpu"));
    let _ = std::fs::remove_file(&json);

    if !cfg!(target_os = "macos") {
        let (_, info) = open(&m, Device::Auto, &cfg("1.0")).unwrap();
        assert_eq!((info.device, reasons(&info)), (Device::Cpu, vec![no_plugin]));
        let _ = std::fs::remove_dir_all(&tmp);
        return;
    }

    // macOS: CoreML, checked against the CPU the first time
    let (mut s, info) = open(&m, Device::Auto, &cfg("1.0")).unwrap();
    assert_eq!((info.device, info.checked_now), (Device::CoreMl, true), "{}", info.summary());
    assert!(info.snr_db.unwrap() >= accel::MIN_SNR_DB && info.fallbacks.is_empty());
    assert!(info.summary().starts_with("CoreML (") && info.summary().contains(" (checked now)"), "{}", info.summary());
    let out = check(&mut s).unwrap();
    assert!(accel::snr_db(&want, &out) >= accel::MIN_SNR_DB);
    // its compile, in a folder named by the model's bytes
    let sha = accel::model_sha(&half);
    let cache = accel::coreml_root().join("accel-test");
    assert!(cache.starts_with(&tmp), "{}", cache.display());
    assert!(cache.join(&sha[..16]).is_dir());
    let e = entry(&json, "coreml");
    assert!(e.contains(r#""ok": true"#) && e.contains(&sha) && e.contains(r#""app": "1.0""#), "{e}");
    // remembered: not checked again
    let (_, info) = open(&m, Device::Auto, &cfg("1.0")).unwrap();
    assert_eq!((info.device, info.checked_now), (Device::CoreMl, false));
    // a check failing then doesn't matter: the remembered outcome stands until something changes
    set("TRACK_ANALYZER_ACCEL_FAIL", Some("coreml:check"));
    assert_eq!(open(&m, Device::Auto, &cfg("1.0")).unwrap().1.device, Device::CoreMl);

    // a new app version checks again: here it fails, and the CPU is used with the reason
    let (_, info) = open(&m, Device::Auto, &cfg("1.1")).unwrap();
    assert_eq!(info.device, Device::Cpu);
    let r = reasons(&info);
    assert_eq!(r[0].0, Device::CoreMl);
    assert_eq!(r[0].1, "its stems didn't match the CPU's (20.0 dB, 60 needed), so they'd come out wrong");
    assert_eq!(r[1], no_plugin);
    assert!(entry(&json, "coreml").contains(r#""ok": false"#));
    // remembered as bad: passed over without a check, even with the fake gone
    set("TRACK_ANALYZER_ACCEL_FAIL", None);
    let (_, info) = open(&m, Device::Auto, &cfg("1.1")).unwrap();
    assert_eq!((info.device, reasons(&info)[0].1), (Device::Cpu, r[0].1));
    // the page's reading of it
    let rem = accel::remembered(&cfg("1.1"), "accel-test", Device::CoreMl).unwrap();
    assert!(!rem.ok && !rem.stale && rem.reason == r[0].1);
    assert!(accel::remembered(&cfg("1.2"), "accel-test", Device::CoreMl).unwrap().stale);

    // CoreML failing to open, asked for by name: the next devices in order
    set("TRACK_ANALYZER_ACCEL_FAIL", Some("coreml:open"));
    let (_, info) = open(&m, Device::CoreMl, &cfg("1.2")).unwrap();
    assert_eq!(info.device, Device::Cpu);
    assert_eq!(reasons(&info), vec![(Device::CoreMl, "it didn't open: faked failure (TRACK_ANALYZER_ACCEL_FAIL)"), no_plugin]);
    set("TRACK_ANALYZER_ACCEL_FAIL", None);

    // a new model under the same id (other bytes): its own compile, the old one's removed, checked again
    let quarter = model(0.25);
    let m2 = Model { id: "accel-test", bytes: &quarter, check: &check };
    let (mut s, info) = open(&m2, Device::Auto, &cfg("1.3")).unwrap();
    assert_eq!((info.device, info.checked_now), (Device::CoreMl, true));
    let sha2 = accel::model_sha(&quarter);
    assert!(cache.join(&sha2[..16]).is_dir() && !cache.join(&sha[..16]).exists());
    let want2: Vec<f32> = input().iter().map(|v| v * 0.25).collect();
    assert!(accel::snr_db(&want2, &check(&mut s).unwrap()) >= accel::MIN_SNR_DB);
    // and the old bytes' entry no longer counts: they're checked again too
    assert!(open(&m, Device::Auto, &cfg("1.3")).unwrap().1.checked_now);

    // CoreML failing during a run: skipped in this process, and remembered with the error
    let (_, info) = open(&m2, Device::Auto, &cfg("1.3")).unwrap();
    assert_eq!(info.device, Device::CoreMl);
    accel::failed(&info, "boom", &cfg("1.3"));
    let (_, again) = open(&m2, Device::Auto, &cfg("1.3")).unwrap();
    assert_eq!((again.device, reasons(&again)[0]), (Device::Cpu, (Device::CoreMl, "it failed during a run")));
    assert!(entry(&json, "coreml").contains("it failed during a run: boom"));
    // the CPU failing during a run is nothing to remember
    accel::failed(&again, "cpu boom", &cfg("1.3"));
    assert!(!std::fs::read_to_string(&json).unwrap().contains("cpu boom"));
    let _ = std::fs::remove_dir_all(&tmp);
}
