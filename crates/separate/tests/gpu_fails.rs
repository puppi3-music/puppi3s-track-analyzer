//! Each family's stand-in (common/mod.rs) on the GPU: accel's check passes on the engine's own check chunk and the
//! stems are the CPU's; a GPU that fails during a run (TRACK_ANALYZER_ACCEL_FAIL) has its chunk done again on the CPU,
//! with the same stems on disk. CoreML, so macOS only (elsewhere the CI smoke check tries the WebGPU plugin on
//! Demucs's stand-in). One test, in its own process, since it sets environment variables.
#![cfg(target_os = "macos")]

mod common;
use common::*;
use separate::accel::snr_db;
use separate::{Config, Device, Options, Separator};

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
fn coreml_gives_the_cpus_stems_and_a_failing_chunk_is_done_again() {
    let dir = temp("gpu");
    for k in ["TRACK_ANALYZER_WEBGPU_PLUGIN", "TRACK_ANALYZER_ACCEL_FAIL"] {
        set(k, None);
    }
    // the CoreML cache goes under HOME
    set("HOME", Some(dir.join("home").to_str().unwrap()));
    let cfg = Config { devices_json: Some(dir.join("devices.json")), app_version: "1.0".into(), ..Default::default() };
    for family in FAMILIES {
        let model = write(&dir, family, &shares(stems(family)));
        let cpu = Separator::open(&model, Device::Cpu, &cfg).unwrap();
        let names: Vec<&str> = cpu.sidecar.stems.iter().map(|s| s.as_str()).collect();
        let x = track(cpu.sidecar.chunk + 999, 44100);
        let opt = Options::default();
        let want = cpu.stems(&x, 44100, &names, &opt, &|| false).unwrap();

        let gpu = Separator::open(&model, Device::Auto, &cfg).unwrap();
        let info = gpu.info();
        assert_eq!((info.device, info.checked_now), (Device::CoreMl, true), "{family}: {}", info.summary());
        let got = gpu.stems(&x, 44100, &names, &opt, &|| false).unwrap();
        for (g, w) in got.iter().flatten().zip(want.iter().flatten()) {
            let db = snr_db(w, g);
            assert!(db > 90.0, "{family}: {db:.1} dB against the CPU");
        }

        // it fails from the second chunk on: that chunk and the rest on the CPU
        let calls = std::cell::Cell::new(0);
        let fail_second = || {
            calls.set(calls.get() + 1);
            if calls.get() == 2 {
                set("TRACK_ANALYZER_ACCEL_FAIL", Some("coreml:run"));
            }
            false
        };
        let redo = gpu.stems(&x, 44100, &names, &opt, &fail_second).unwrap();
        set("TRACK_ANALYZER_ACCEL_FAIL", None);
        assert!(calls.get() > 2, "{family}: {} chunks", calls.get());
        let info = gpu.info();
        assert_eq!((info.device, &info.fallbacks[0]), (Device::Cpu, &(Device::CoreMl, "it failed during a run".to_string())), "{family}");
        for (g, w) in redo.iter().flatten().zip(want.iter().flatten()) {
            let db = snr_db(w, g);
            assert!(db > 90.0, "{family}: {db:.1} dB against the CPU, redone");
        }
        // all of it on the CPU now, so its stems exactly
        assert!(gpu.stems(&x, 44100, &names, &opt, &|| false).unwrap() == want, "{family}");
        let json = std::fs::read_to_string(dir.join("devices.json")).unwrap();
        assert!(json.contains("it failed during a run: separate: faked failure (TRACK_ANALYZER_ACCEL_FAIL)"), "{json}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
