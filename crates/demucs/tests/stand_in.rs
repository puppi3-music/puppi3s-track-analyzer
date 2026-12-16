//! The Separator on the stand-in model (demucs::stand_in_model: Demucs's inputs and outputs, each stem a fixed share
//! of the mix): the chunks, spec/ispec and the normalization give each stem its share; and a GPU that fails during a
//! run (TRACK_ANALYZER_ACCEL_FAIL=coreml:run, macOS) has its chunk done again on the CPU with the same stems. One
//! test, in its own process, since it sets environment variables.

use demucs::{Config, Device, STAND_IN_SHARES, Separator};

fn set(k: &str, v: Option<&str>) {
    // SAFETY: this is the process's only test, and nothing else runs while it changes the environment
    unsafe {
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
}

/// 20 s (three chunks) of a tone, a slower one on the right, and noise.
fn mix() -> [Vec<f32>; 2] {
    let n = 20 * 44100;
    let mut seed = 7u64;
    std::array::from_fn(|c| {
        (0..n)
            .map(|i| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let noise = ((seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.2;
                (std::f32::consts::TAU * [220.0, 147.0][c] * i as f32 / 44100.0).sin() * 0.4 + noise
            })
            .collect()
    })
}

fn shares_ok(x: &[Vec<f32>; 2], stems: &[[Vec<f32>; 2]]) {
    assert_eq!(stems.len(), 4);
    for (k, (f, t)) in STAND_IN_SHARES.iter().enumerate() {
        for c in 0..2 {
            let want: Vec<f32> = x[c].iter().map(|v| v * (f + t)).collect();
            let db = demucs::accel::snr_db(&want, &stems[k][c]);
            // measured on the M1 Pro: 75.4 dB through the time branch alone (float32 through the normalization),
            // 41-47 dB with the spectrogram's share (spec drops the top bin, as Demucs does)
            let floor = if *f == 0.0 { 70.0 } else { 35.0 };
            assert!(db > floor, "stem {k} channel {c}: {db:.1} dB against its share of the mix ({floor} needed)");
        }
    }
}

#[test]
fn stand_in_stems_and_a_gpu_failing_mid_run() {
    let tmp = std::env::temp_dir().join(format!("demucs-stand-in-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    for k in ["TRACK_ANALYZER_WEBGPU_PLUGIN", "TRACK_ANALYZER_ACCEL_FAIL"] {
        set(k, None);
    }
    set("HOME", Some(tmp.join("home").to_str().unwrap()));
    let model = tmp.join("htdemucs.onnx");
    std::fs::write(&model, demucs::stand_in_model()).unwrap();
    let x = mix();
    let cfg = Config { devices_json: Some(tmp.join("devices.json")), app_version: "1.0".into(), ..Default::default() };

    let cpu = Separator::open(&model, Device::Cpu, &cfg).unwrap();
    let on_cpu = cpu.stems(&x, 44100, &|| false).unwrap();
    shares_ok(&x, &on_cpu);
    // the same every run
    assert!(on_cpu == cpu.stems(&x, 44100, &|| false).unwrap());
    // cancelled between chunks
    assert_eq!(cpu.stems(&x, 44100, &|| true).unwrap_err(), "cancelled");

    if !cfg!(target_os = "macos") {
        return;
    }
    // CoreML: Demucs's own check passes (it runs check_chunk through the model), and the stems are the CPU's
    let gpu = Separator::open(&model, Device::Auto, &cfg).unwrap();
    let info = gpu.info();
    assert_eq!((info.device, info.checked_now), (Device::CoreMl, true), "{}", info.summary());
    let on_gpu = gpu.stems(&x, 44100, &|| false).unwrap();
    shares_ok(&x, &on_gpu);
    // CoreML failing on the first chunk: given up, that chunk and the rest done on the CPU, the stems unchanged
    set("TRACK_ANALYZER_ACCEL_FAIL", Some("coreml:run"));
    let redo = gpu.stems(&x, 44100, &|| false).unwrap();
    set("TRACK_ANALYZER_ACCEL_FAIL", None);
    let info = gpu.info();
    assert_eq!(info.device, Device::Cpu);
    assert_eq!(info.fallbacks[0], (Device::CoreMl, "it failed during a run".to_string()));
    assert!(redo == on_cpu, "the redone stems are the CPU's");
    let json = std::fs::read_to_string(tmp.join("devices.json")).unwrap();
    assert!(json.contains("it failed during a run: demucs: faked failure (TRACK_ANALYZER_ACCEL_FAIL)"), "{json}");
    let _ = std::fs::remove_dir_all(&tmp);
}
