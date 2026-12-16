//! What the GPU layer finds on a machine (stage 1-4), to run on each one before the app relies on it:
//!   accel-probe devices [--plugin FILE]
//!       the OS, ONNX Runtime's build, the WebGPU plugin (loaded, or why not), every device ONNX Runtime sees, and
//!       each GPU's adapter and the fingerprint devices.json would key it by
//!   accel-probe check MODEL.onnx [--id ID] [--device auto|cpu|coreml|webgpu]… [--runs N] [--dim NAME=N]… [--plugin FILE]
//!       each device in turn (default: every one this OS has, CPU last): opened as the app opens it (accel::open,
//!       the GPU checked against the CPU on MODEL's own input), then timed: the first run and the median of N more
//!       (default 3). The input is fixed seeded noise, 0.1 RMS, in each input's shape; a dynamic dimension takes
//!       --dim's value, else 1. ID names the CoreML cache folder (default: the file's name), so a probe of htdemucs
//!       reuses the app's compile.
//! Nothing is remembered (no devices.json). The plugin: --plugin, else TRACK_ANALYZER_WEBGPU_PLUGIN, else
//! $TRACK_ANALYZER_HOME/plugins/webgpu-0.6.0/ (where the app unpacks it). Results go to stdout, one fact a line, to paste back.

use std::path::{Path, PathBuf};
use std::time::Instant;

use accel::ort::session::Session;
use accel::ort::value::{Tensor, ValueType};
use accel::{Config, Device};

fn usage() -> ! {
    eprintln!("usage: accel-probe devices [--plugin FILE]");
    eprintln!("       accel-probe check MODEL.onnx [--id ID] [--device D]… [--runs N] [--dim NAME=N]… [--plugin FILE]");
    std::process::exit(2)
}

/// Fixed noise: a 64-bit LCG, uniform in ±0.173 (0.1 RMS), the same on every machine.
fn noise(n: usize, seed: u64) -> Vec<f32> {
    let mut x = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (0..n)
        .map(|_| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((x >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.3464
        })
        .collect()
}

/// Every input as seeded noise in its shape (float32 only), run once: every float32 output, flattened, in order.
fn run(s: &mut Session, dims: &[(String, i64)]) -> Result<Vec<f32>, String> {
    let mut inputs = vec![];
    for (i, inp) in s.inputs().iter().enumerate() {
        let ValueType::Tensor { shape, dimension_symbols, .. } = inp.dtype() else {
            return Err(format!("input {} isn't a tensor", inp.name()));
        };
        let shape: Vec<usize> = shape
            .iter()
            .zip(dimension_symbols.iter())
            .map(|(&d, sym)| if d >= 0 { d as usize } else { dims.iter().find(|(k, _)| k == sym).map_or(1, |x| x.1 as usize) })
            .collect();
        let n = shape.iter().product();
        let t = Tensor::from_array((shape, noise(n, i as u64 + 1).into_boxed_slice())).map_err(|e| e.to_string())?;
        inputs.push((inp.name().to_string(), t.into_dyn()));
    }
    let out = s.run(inputs).map_err(|e| e.to_string())?;
    let mut all = vec![];
    for (_, v) in out.iter() {
        if let Ok((_, x)) = v.try_extract_tensor::<f32>() {
            all.extend_from_slice(x);
        }
    }
    if all.is_empty() {
        return Err("the model has no float32 output".into());
    }
    Ok(all)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut plugin = None;
    let (mut id, mut runs, mut devices, mut dims, mut model) = (None, 3usize, vec![], vec![], None);
    let mut i = 1;
    while i < a.len() {
        let next = |i: usize| a.get(i + 1).cloned().unwrap_or_else(|| usage());
        match a[i].as_str() {
            "--plugin" => plugin = Some(next(i)),
            "--id" => id = Some(next(i)),
            "--runs" => runs = next(i).parse().unwrap_or_else(|_| usage()),
            "--device" => devices.push(Device::parse(&next(i)).unwrap_or_else(|| usage())),
            "--dim" => {
                let v = next(i);
                let (k, n) = v.split_once('=').unwrap_or_else(|| usage());
                dims.push((k.to_string(), n.parse().unwrap_or_else(|_| usage())));
            }
            s if !s.starts_with("--") && model.is_none() => {
                model = Some(s.to_string());
                i += 1;
                continue;
            }
            _ => usage(),
        }
        i += 2;
    }
    if let Some(p) = plugin {
        // SAFETY: still one thread; nothing has read the environment yet
        unsafe { std::env::set_var("TRACK_ANALYZER_WEBGPU_PLUGIN", p) };
    }
    let cfg = Config {
        devices_json: None,
        // where the app unpacks it (library::model_files::WEBGPU_FOLDER)
        plugin_dir: std::env::var_os("TRACK_ANALYZER_HOME").map(|h| PathBuf::from(h).join("plugins").join("webgpu-0.6.0")),
        app_version: env!("CARGO_PKG_VERSION").into(),
        ..Default::default()
    };
    match a.first().map(String::as_str) {
        Some("devices") => {
            for line in accel::machine_report(&cfg) {
                println!("{line}");
            }
        }
        Some("check") => check(&model.unwrap_or_else(|| usage()), id, devices, runs, &dims, &cfg),
        _ => usage(),
    }
}

fn check(path: &str, id: Option<String>, mut devices: Vec<Device>, runs: usize, dims: &[(String, i64)], cfg: &Config) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let id = id.unwrap_or_else(|| Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    println!("model: {id} ({path}, {:.1} MB, sha1 {})", bytes.len() as f64 / 1e6, accel::model_sha(&bytes));
    if devices.is_empty() || devices == [Device::Auto] {
        devices = Device::Auto.order();
    }
    let check = |s: &mut Session| run(s, dims);
    for dev in devices {
        let t0 = Instant::now();
        let opened = accel::open(&accel::Model { id: &id, bytes: &bytes, check: &check }, dev, cfg);
        let open_s = t0.elapsed().as_secs_f64();
        let (mut session, info) = match opened {
            Ok(x) => x,
            Err(e) => {
                println!("{}: failed: {e}", dev.name());
                continue;
            }
        };
        if dev != Device::Auto && info.device != dev {
            let why = info.fallbacks.iter().find(|(d, _)| *d == dev).map_or("?", |(_, w)| w.as_str());
            println!("{}: not used: {why}", dev.name());
            continue;
        }
        let snr = info.snr_db.map_or("-".to_string(), |x| format!("{x:.1} dB"));
        let mut times = vec![];
        let mut err = None;
        for _ in 0..=runs {
            let t = Instant::now();
            if let Err(e) = run(&mut session, dims) {
                err = Some(e);
                break;
            }
            times.push(t.elapsed().as_secs_f64());
        }
        let first = times.first().copied().unwrap_or(f64::NAN);
        let mut warm = times.get(1..).unwrap_or(&[]).to_vec();
        warm.sort_by(f64::total_cmp);
        let median = warm.get(warm.len() / 2).copied().unwrap_or(f64::NAN);
        println!(
            "{}: on {} | open+check {open_s:.2}s | first run {first:.2}s | warm {median:.2}s (median of {}) | vs CPU {snr}{}",
            dev.name(),
            info.adapter,
            warm.len(),
            err.map_or(String::new(), |e| format!(" | RUN FAILED: {e}")),
        );
    }
}
