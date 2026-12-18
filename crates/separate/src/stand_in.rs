//! Stand-ins for the three families' networks (accel::onnx), for this crate's tests, the stems cache's and the app's;
//! each with a sidecar and the real front end's layout:
//! SC-Former with its real sizes, SubRoformer with a small filterbank of its kind (16 bands, the real one's 24 MB of
//! filters aren't in the repository), SW with the sidecar the app ships. The network gives every stem a fixed complex
//! share of each channel plus a gain times its own input: mask = share + gain * input. So what must come out is known.

use std::f64::consts::PI;
use std::path::{Path, PathBuf};

pub const FAMILIES: [&str; 3] = ["scformer", "subroformer", "sw"];

/// What the stand-in network gives: per stem and channel, the mask's real and imaginary part, and per stem the gain of
/// the input in it.
pub struct Net {
    pub re: Vec<[f32; 2]>,
    pub im: Vec<[f32; 2]>,
    pub gain: Vec<f32>,
}

/// Plain shares of the mix, another one per stem and channel, 0.9 of it in all (the add-up step has 0.1 to share out).
pub fn shares(stems: usize) -> Net {
    let all = (stems * (stems + 1) / 2) as f32;
    let re = (0..stems).map(|s| [0.9 * (s + 1) as f32 / all, 0.9 * (stems - s) as f32 / all]).collect();
    Net { re, im: vec![[0.0; 2]; stems], gain: vec![0.0; stems] }
}

/// Every place of the mask another value, and the input in it: a wrong layout on either side of the network shows.
pub fn mixed(stems: usize) -> Net {
    let v = |s: usize, c: usize, k: f32| 0.1 + k * (2 * s + c) as f32;
    Net {
        re: (0..stems).map(|s| [v(s, 0, 0.07), v(s, 1, 0.07)]).collect(),
        im: (0..stems).map(|s| [-v(s, 0, 0.05), v(s, 1, 0.05)]).collect(),
        gain: (0..stems).map(|s| 0.01 * (s + 1) as f32).collect(),
    }
}

pub fn stems(family: &str) -> usize {
    if family == "sw" { 6 } else { 4 }
}

/// The family's stand-in written into `dir`: its ONNX file, with the sidecar (and the filters) beside it.
pub fn write(dir: &Path, family: &str, net: &Net) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let onnx = dir.join(format!("{family}.onnx"));
    std::fs::write(&onnx, model(family, net)).unwrap();
    std::fs::write(onnx.with_extension("json"), sidecar(family)).unwrap();
    if family == "subroformer" {
        std::fs::write(dir.join("subroformer.frontend.bin"), filters()).unwrap();
    }
    onnx
}

pub fn sidecar(family: &str) -> String {
    match family {
        "scformer" => r#"{"model": "scformer", "sample_rate": 44100, "chunk": 352800, "overlap": 2,
            "stems": ["vocals", "bass", "drums", "other"], "front_end": "scformer", "stft": {"n_fft": 4096, "hop": 1024},
            "input": {"name": "spec", "shape": [1, 4, 2048, 348]},
            "output": {"name": "mask", "shape": [1, 4, 4, 2048, 348]}}"#
            .into(),
        "subroformer" => {
            let (up, centres) = (BANDS * BANDPASS * 4, (BANDS * BANDPASS + UPSAMPLE) * 4);
            format!(
                r#"{{"model": "subroformer", "sample_rate": 48000, "chunk": 96000, "overlap": 2,
                "stems": ["vocals", "bass", "drums", "other"], "front_end": "subband",
                "subband": {{"factor": {FACTOR}, "bands": {BANDS}, "bandpass_len": {BANDPASS}, "upsample_len": {UPSAMPLE},
                    "file": "subroformer.frontend.bin", "filters": {{"offset": 0, "shape": [{BANDS}, {BANDPASS}]}},
                    "upsample": {{"offset": {up}, "shape": [{UPSAMPLE}]}}, "centres_hz": {{"offset": {centres}, "shape": [{BANDS}]}}}},
                "stft": {{"n_fft": 32, "hop": 8, "window": "hann, periodic", "center": true, "pad_mode": "reflect",
                    "normalized": true, "onesided": false, "input": "complex"}},
                "input": {{"name": "features", "shape": [1, 128, 1501, {BANDS}]}},
                "output": {{"name": "mask", "shape": [1, 4, 128, 1501, {BANDS}]}}}}"#
            )
        }
        _ => std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/stems/sw-own-1/sw.json")).unwrap(),
    }
}

/// mask = share + gain * input, the shares laid out as the family's network has them.
fn model(family: &str, net: &Net) -> Vec<u8> {
    let ns = net.re.len();
    // the mask's value at stem s, channel c, real (0) or imaginary (1)
    let at = |s: usize, c: usize, ri: usize| if ri == 0 { net.re[s][c] } else { net.im[s][c] };
    let (input, shape, share, vals): (_, Vec<usize>, Vec<usize>, Vec<f32>) = match family {
        // (left re, left im, right re, right im) x bins x frames
        "scformer" => ("spec", vec![1, 4, 2048, 348], vec![1, ns, 4, 1, 1], (0..ns * 4).map(|i| at(i / 4, i % 4 / 2, i % 2)).collect()),
        // (channel, bin, re/im) x frames x bands
        "subroformer" => ("features", vec![1, 128, 1501, BANDS], vec![1, ns, 128, 1, 1],
            (0..ns * 128).map(|i| at(i / 128, i % 128 / 64, i % 2)).collect()),
        // frames x (bin, channel, re/im)
        _ => ("spec", vec![1, 1151, 4100], vec![1, ns, 1, 4100], (0..ns * 4100).map(|i| at(i / 4100, i % 4 / 2, i % 2)).collect()),
    };
    let out: Vec<usize> = [&[1, ns][..], &shape[1..]].concat();
    let mut gain = vec![1; out.len()];
    gain[1] = ns;
    let mut g = accel::onnx::Graph::default();
    g.input(input, &shape)
        .constant_i64("axis1", &[1])
        .constant("gain", &gain, &net.gain)
        .constant("share", &share, &vals)
        .node("Unsqueeze", &[input, "axis1"], &["x"])
        .node("Mul", &["x", "gain"], &["own"])
        .node("Add", &["own", "share"], &["mask"])
        .output("mask", &out);
    g.model()
}

const FACTOR: usize = 8;
const BANDS: usize = 16;
const BANDPASS: usize = 1024;
const UPSAMPLE: usize = 128;

/// A bank that gives the signal back: 1500 Hz between the bands, each a raised cosine over its neighbours' centres
/// (they sum to 1), decimated to 6 kHz, and an upsampling filter flat to 1.5 kHz and out by 4.5 kHz, where the copies
/// start. Filters centred on their middle tap, as dsp3's.
fn filters() -> Vec<u8> {
    let (sr, d) = (48000.0, 1500.0);
    let sinc = |x: f64| if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) };
    let centre = |k: usize| (k as f64 + 0.5) * d;
    let mut v: Vec<f32> = vec![];
    for k in 0..BANDS {
        v.extend((0..BANDPASS).map(|i| {
            let n = i as f64 - (BANDPASS / 2) as f64;
            let x = 2.0 * d * n / sr;
            let g = d / sr * (sinc(x) + 0.5 * sinc(x + 1.0) + 0.5 * sinc(x - 1.0));
            if i == 0 { 0.0 } else { (2.0 * g * (2.0 * PI * centre(k) * n / sr).cos()) as f32 }
        }));
    }
    v.extend((0..UPSAMPLE).map(|i| {
        let n = i as f64 - (UPSAMPLE / 2) as f64;
        let w = 2.0 * PI * n / UPSAMPLE as f64;
        (0.125 * sinc(0.125 * n) * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())) as f32
    }));
    v.extend((0..BANDS).map(|k| centre(k) as f32));
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// `n` samples at `rate` of a few tones, others on the right, with a slow swell (so no two chunks are alike).
pub fn track(n: usize, rate: u32) -> [Vec<f32>; 2] {
    let tones = [[110.0, 1234.5, 9001.0], [147.0, 3100.0, 12345.0]];
    std::array::from_fn(|c| {
        (0..n)
            .map(|i| {
                let t = i as f64 / rate as f64;
                let s: f64 = tones[c].iter().enumerate().map(|(k, f)| (2.0 * PI * f * t + k as f64).sin() * 0.2).sum();
                (s * (0.7 + 0.3 * (2.0 * PI * 0.23 * t).sin())) as f32
            })
            .collect()
    })
}

pub fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("separate-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
