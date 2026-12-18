//! The gate's way into the crate (dsp/check_demucs.py), raw little-endian float32, channel after channel:
//!   demucs-probe stems MODEL IN SR OUT [auto|cpu|coreml|webgpu]   IN: 2 channels at SR; OUT: 4 stems x 2 channels at
//!                                                                  44.1k
//!   demucs-probe resample IN OLD_SR NEW_SR OUT             IN/OUT: one channel
//!   demucs-probe stand-in OUT                              writes demucs::stand_in_model (scripts/gpu-smoke.sh)
//! Prints the device (and why any before it wasn't used) and the seconds taken on stderr. Nothing is remembered, so
//! every GPU is checked against the CPU; the WebGPU plugin is TRACK_ANALYZER_WEBGPU_PLUGIN's.

use std::path::Path;
use std::time::Instant;

fn read(p: &str) -> Vec<f32> {
    std::fs::read(p).expect("read").as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

fn write(p: &str, v: impl IntoIterator<Item = f32>) {
    let bytes: Vec<u8> = v.into_iter().flat_map(f32::to_le_bytes).collect();
    std::fs::write(p, bytes).expect("write");
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let t0 = Instant::now();
    match a[0].as_str() {
        "stand-in" => std::fs::write(&a[1], demucs::stand_in_model()).expect("write"),
        "resample" => {
            let r = demucs::resample::ResampleFrac::new(a[2].parse().unwrap(), a[3].parse().unwrap());
            write(&a[4], r.apply(&read(&a[1])));
        }
        "stems" => {
            let dev = a.get(5).and_then(|d| demucs::Device::parse(d)).unwrap_or(demucs::Device::Auto);
            let cfg = demucs::Config { app_version: env!("CARGO_PKG_VERSION").into(), say: Some(|m| eprintln!("{m}")), ..Default::default() };
            let sep = demucs::Separator::open(Path::new(&a[1]), dev, &cfg).unwrap_or_else(|e| panic!("{e}"));
            let t1 = Instant::now();
            let x = read(&a[2]);
            let n = x.len() / 2;
            let x = [x[..n].to_vec(), x[n..].to_vec()];
            let st = sep.stems(&x, a[3].parse().unwrap(), &|| false).unwrap_or_else(|e| panic!("{e}"));
            write(&a[4], st.into_iter().flat_map(|s| s.into_iter().flatten()));
            let info = sep.info();
            eprintln!("device {} load {:.1}s", info.device.name(), (t1 - t0).as_secs_f64());
            eprintln!("{}", info.summary());
        }
        c => panic!("unknown {c}"),
    }
    eprintln!("took {:.2}s", t0.elapsed().as_secs_f64());
}
