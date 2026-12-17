//! A way in for checks (dsp/stems_ref.py ref / cmp) and timings:
//!   separate-probe run MODEL.onnx IN OUTDIR [auto|cpu|coreml|webgpu] [--raw | --both] [--overlap N] [--rate R]
//!   separate-probe resample IN OUT OLD_SR NEW_SR
//! IN: raw float32 little-endian, the left channel then the right, at the model's rate or R (resampled to the model's
//! and the stems back, as the app does: the add-up at R). resample: IN to OUT (same layout) with crates/resample. OUTDIR gets <stem>.f32 per
//! stem (left and right interleaved). --raw: without the add-up step; --both: OUTDIR/raw and OUTDIR/sum, from one run. Prints the device (and why any before it wasn't
//! used), each chunk as it finishes, the seconds taken and the memory in use on stderr. Nothing is remembered, so every
//! GPU is checked against the CPU; the WebGPU plugin is TRACK_ANALYZER_WEBGPU_PLUGIN's.

use std::path::Path;
use std::time::Instant;

fn read(p: &str) -> Vec<f32> {
    std::fs::read(p).expect("read").as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

/// The process's resident memory now, in MB (ps).
fn rss_mb() -> f64 {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output();
    out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok()).map_or(0.0, |kb| kb / 1024.0)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().map(String::as_str) == Some("resample") && a.len() == 5 {
        let x = read(&a[1]);
        let n = x.len() / 2;
        let r = resample::ResampleFrac::new(a[3].parse().expect("OLD_SR"), a[4].parse().expect("NEW_SR"));
        let y = [r.apply(&x[..n]), r.apply(&x[n..])].concat();
        std::fs::write(&a[2], y.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).expect("write");
        eprintln!("{n} -> {} samples per channel", y.len() / 2);
        return;
    }
    if a.first().map(String::as_str) != Some("run") || a.len() < 4 {
        eprintln!("usage: separate-probe run MODEL.onnx IN OUTDIR [auto|cpu|coreml|webgpu] [--raw | --both] [--overlap N] [--rate R]");
        eprintln!("       separate-probe resample IN OUT OLD_SR NEW_SR");
        std::process::exit(2);
    }
    let dev = a.get(4).and_then(|d| separate::Device::parse(d)).unwrap_or(separate::Device::Auto);
    let raw = a.iter().any(|x| x == "--raw");
    let both = a.iter().any(|x| x == "--both");
    let overlap = a.iter().position(|x| x == "--overlap").map(|i| a[i + 1].parse().expect("--overlap N"));
    let rate: Option<u32> = a.iter().position(|x| x == "--rate").map(|i| a[i + 1].parse().expect("--rate R"));
    let t0 = Instant::now();
    let cfg = separate::Config { app_version: env!("CARGO_PKG_VERSION").into(), say: Some(|m| eprintln!("{m}")), ..Default::default() };
    let sep = separate::Separator::open(Path::new(&a[1]), dev, &cfg).unwrap_or_else(|e| panic!("{e}"));
    eprintln!("device: {} (open {:.1} s, {:.0} MB)", sep.info().summary(), t0.elapsed().as_secs_f64(), rss_mb());
    let x = read(&a[2]);
    let n = x.len() / 2;
    let mix = [x[..n].to_vec(), x[n..].to_vec()];
    drop(x);
    let rate = rate.unwrap_or(sep.sidecar.sample_rate);
    let sr = rate as f64;
    let stems = &sep.sidecar.stems;
    let dir = Path::new(&a[3]);
    let create = |d: &Path| separate::StemFiles::create(d, stems).unwrap_or_else(|e| panic!("{e}"));
    let (mut files, mut sums) = if both { (create(&dir.join("raw")), Some(create(&dir.join("sum")))) } else { (create(dir), None) };
    let t1 = Instant::now();
    let opt = separate::Options { add_up: !raw && !both, overlap };
    let mut add = both.then(|| separate::addup::AddUp::new(&mix, stems.len()));
    let mut put = |b: Vec<[Vec<f32>; 2]>| {
        if let (Some(a), Some(f)) = (add.as_mut(), sums.as_mut()) {
            let s = a.push(b.clone());
            if !s[0][0].is_empty() {
                f.put(s)?;
            }
        }
        files.put(b)
    };
    let mut last = Instant::now();
    let mut progress = |d: usize, all: usize| {
        if d == all || last.elapsed().as_secs() >= 10 {
            last = Instant::now();
            eprintln!("chunk {d}/{all}, {:.0} s, {:.0} MB", t1.elapsed().as_secs_f64(), rss_mb());
        }
    };
    sep.separate(&mix, rate, &opt, &mut put, &|| false, &mut progress).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(files.samples, n);
    files.finish().unwrap_or_else(|e| panic!("{e}"));
    if let Some(f) = sums {
        assert_eq!(f.samples, n);
        f.finish().unwrap_or_else(|e| panic!("{e}"));
    }
    let secs = t1.elapsed().as_secs_f64();
    eprintln!(
        "{n} samples ({:.1} min) in {secs:.1} s: {:.2} s per minute of audio, {:.0} MB now; device: {}",
        n as f64 / sr / 60.0,
        secs / (n as f64 / sr / 60.0),
        rss_mb(),
        sep.info().summary()
    );
}
