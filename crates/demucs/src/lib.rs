//! Demucs htdemucs (docs/RUST.md stage 8b, 14-3c-3b): cues.demucs_stems in Rust. The network's core runs as ONNX
//! (dsp/demucs_export.py) on ONNX Runtime; around it, what Python's demucs 4.0.1 does:
//! - `spec`: HTDemucs._spec / _ispec (torch.stft / istft, n_fft 4096, hop 1024, periodic Hann, normalized, reflect)
//! - `apply`: apply_model(split=True, overlap=0.25, shifts=0): 7.8 s chunks (TensorChunk.padded, center_trim),
//!   triangle weights
//! - `resample`: julius.resample_frac, for files not at 44.1 kHz
//!
//! Stems come in model.sources order: drums, bass, other, vocals.

pub use ::resample;
pub mod spec;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub use accel::{self, Config, Device, DeviceInfo, PLUGIN_FILE};
use accel::ort::session::Session;
use accel::ort::value::Tensor;

pub const SAMPLERATE: u32 = 44100;
/// int(model.segment * samplerate): Fraction(39, 5) s
pub const SEGMENT: usize = 343980;
pub const SOURCES: [&str; 4] = ["drums", "bass", "other", "vocals"];
pub const N_STEMS: usize = 4;
/// The model's name in accel (its CoreML cache folder and devices.json entry)
pub const MODEL_ID: &str = "htdemucs";

/// The stand-in's share of the mix in each stem (drums, bass, other, vocals): (through the spectrogram branch, through
/// the time branch). They add up to 1, so the stand-in's stems add up to the mix.
pub const STAND_IN_SHARES: [(f32, f32); 4] = [(0.0, 0.4), (0.3, 0.0), (0.1, 0.1), (0.05, 0.05)];

/// A stand-in for htdemucs.onnx (tests, the CI smoke check, the app's `stand-in` build): its inputs and outputs, a few
/// hundred bytes, and each stem a fixed share of the mix (STAND_IN_SHARES), so `spec`, `ispec`, the chunks and the
/// devices are all used and the result is known.
pub fn stand_in_model() -> Vec<u8> {
    let frames = SEGMENT.div_ceil(spec::HOP);
    let (freq, time): (Vec<f32>, Vec<f32>) = STAND_IN_SHARES.iter().copied().unzip();
    let mut g = accel::onnx::Graph::default();
    g.input("mix", &[1, 2, SEGMENT])
        .input("spec", &[1, 4, spec::BINS, frames])
        .constant_i64("axis1", &[1])
        .constant("time_share", &[1, N_STEMS, 1, 1], &time)
        .constant("freq_share", &[1, N_STEMS, 1, 1, 1], &freq)
        .node("Unsqueeze", &["mix", "axis1"], &["mix1"])
        .node("Mul", &["mix1", "time_share"], &["time"])
        .node("Unsqueeze", &["spec", "axis1"], &["spec1"])
        .node("Mul", &["spec1", "freq_share"], &["freq"])
        .output("freq", &[1, N_STEMS, 4, spec::BINS, frames])
        .output("time", &[1, N_STEMS, 2, SEGMENT]);
    g.model()
}

/// The loaded core; one chunk at a time (the session is behind a lock, as Python's model is). A GPU that fails during
/// a run is given up for the next device (accel::failed) and the chunk is done again there.
pub struct Separator {
    session: Mutex<(Session, DeviceInfo)>,
    model: PathBuf,
    want: Device,
    cfg: Config,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    format!("demucs: {e}")
}

/// The GPU check's input: one chunk (normalized, as `apply` hands the core) of something like a track: a kick every
/// 0.47 s, a bass line, a chord and noise, from a fixed seed.
fn check_chunk() -> [Vec<f32>; 2] {
    use std::f32::consts::TAU;
    let sr = SAMPLERATE as f32;
    let mut seed = 1u64;
    let mut noise = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5
    };
    let ch: [Vec<f32>; 2] = std::array::from_fn(|c| {
        (0..SEGMENT)
            .map(|i| {
                let t = i as f32 / sr;
                let beat = t % 0.47;
                let kick = (TAU * 55.0 * beat).sin() * (-beat * 12.0).exp();
                let bass = (TAU * [55.0, 65.4, 49.0, 73.4][(t / 1.88) as usize % 4] * t).sin() * 0.4;
                let chord: f32 = [220.0, 277.2, 329.6].iter().map(|f| (TAU * f * (t + 0.001 * c as f32)).sin()).sum::<f32>() * 0.15;
                kick + bass + chord + noise() * 0.2
            })
            .collect()
    });
    let n = (2 * SEGMENT) as f64;
    let mean = ch.iter().flatten().map(|&v| v as f64).sum::<f64>() / n;
    let sd = (ch.iter().flatten().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / n).sqrt();
    ch.map(|v| v.into_iter().map(|x| ((x as f64 - mean) / sd) as f32).collect())
}

/// accel's check: the core on `check_chunk`, every stem's samples in a row.
fn check(s: &mut Session) -> Result<Vec<f32>, String> {
    Ok(run(s, &check_chunk())?.into_iter().flatten().flatten().collect())
}

/// The model's session on `device` or the next one that works (accel::open).
fn open_on(model: &Path, device: Device, cfg: &Config) -> Result<(Session, DeviceInfo), String> {
    let bytes = std::fs::read(model).map_err(|e| err(format!("{}: {e}", model.display())))?;
    accel::open(&accel::Model { id: MODEL_ID, bytes: &bytes, check: &check }, device, cfg).map_err(err)
}

/// HTDemucs.forward on one chunk of SEGMENT samples (already normalized): the stems, [stem][channel][sample].
fn run(s: &mut Session, chunk: &[Vec<f32>; 2]) -> Result<Vec<[Vec<f32>; 2]>, String> {
    let (packed, frames) = spec::spec(chunk);
    let mut mix = Vec::with_capacity(2 * SEGMENT);
    mix.extend_from_slice(&chunk[0]);
    mix.extend_from_slice(&chunk[1]);
    let mix = Tensor::from_array(([1usize, 2, SEGMENT], mix.into_boxed_slice())).map_err(err)?;
    let sp = Tensor::from_array(([1usize, 4, spec::BINS, frames], packed.into_boxed_slice())).map_err(err)?;
    let out = s.run(accel::ort::inputs!["mix" => mix, "spec" => sp]).map_err(err)?;
    let (fs, freq) = out["freq"].try_extract_tensor::<f32>().map_err(err)?;
    let (ts, time) = out["time"].try_extract_tensor::<f32>().map_err(err)?;
    assert_eq!(&fs[..], &[1, N_STEMS as i64, 4, spec::BINS as i64, frames as i64]);
    assert_eq!(&ts[..], &[1, N_STEMS as i64, 2, SEGMENT as i64]);
    let per = 4 * spec::BINS * frames;
    let mut stems = Vec::with_capacity(N_STEMS);
    for k in 0..N_STEMS {
        let f = spec::ispec(&freq[k * per..(k + 1) * per], frames, SEGMENT);
        let st: [Vec<f32>; 2] = std::array::from_fn(|c| {
            let t = &time[(k * 2 + c) * SEGMENT..(k * 2 + c + 1) * SEGMENT];
            t.iter().zip(&f[c]).map(|(a, b)| a + b).collect()
        });
        stems.push(st);
    }
    Ok(stems)
}

impl Separator {
    /// The model on `device`, or the next device that works (CoreML, WebGPU, the CPU; accel::Device::order).
    pub fn open(model: &Path, device: Device, cfg: &Config) -> Result<Separator, String> {
        let s = open_on(model, device, cfg)?;
        Ok(Separator { session: Mutex::new(s), model: model.into(), want: device, cfg: cfg.clone() })
    }

    /// The device in use, and why the ones before it weren't.
    pub fn info(&self) -> DeviceInfo {
        self.session.lock().unwrap_or_else(|e| e.into_inner()).1.clone()
    }

    /// `run` on the session's device; on a GPU that fails, again on the next device.
    fn core(&self, chunk: &[Vec<f32>; 2]) -> Result<Vec<[Vec<f32>; 2]>, String> {
        let mut g = self.session.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let r = if accel::fake_failure(g.1.device, "run") {
                Err(err("faked failure (TRACK_ANALYZER_ACCEL_FAIL)"))
            } else {
                run(&mut g.0, chunk)
            };
            match r {
                Err(e) if g.1.device != Device::Cpu => {
                    accel::failed(&g.1, &e, &self.cfg);
                    *g = open_on(&self.model, self.want, &self.cfg)?;
                }
                r => return r,
            }
        }
    }

    /// apply_model(model, mix[None], shifts=0, split=True, overlap=0.25)[0] on a normalized mix at 44.1 kHz.
    pub fn apply(&self, mix: &[Vec<f32>; 2], cancel: &dyn Fn() -> bool) -> Result<Vec<[Vec<f32>; 2]>, String> {
        let n = mix[0].len();
        let stride = (0.75 * SEGMENT as f64) as usize;
        let half = SEGMENT / 2;
        // th.cat([arange(1, seg//2 + 1), arange(seg - seg//2, 0, -1)]) / max, in float32
        let wmax = half.max(SEGMENT - half) as f32;
        let weight: Vec<f32> = (1..=half).chain((1..=SEGMENT - half).rev()).map(|i| i as f32 / wmax).collect();
        let mut out: Vec<[Vec<f32>; 2]> = (0..N_STEMS).map(|_| [vec![0f32; n], vec![0f32; n]]).collect();
        let mut sum_w = vec![0f32; n];
        let mut offset = 0;
        while offset < n {
            if cancel() {
                return Err("cancelled".into());
            }
            // TensorChunk(mix, offset, SEGMENT).padded(SEGMENT)
            let length = (n - offset).min(SEGMENT);
            let delta = SEGMENT - length;
            let start = offset as i64 - (delta / 2) as i64;
            let (cs, ce) = (start.max(0) as usize, ((start + SEGMENT as i64) as usize).min(n));
            let chunk: [Vec<f32>; 2] = std::array::from_fn(|c| {
                let mut v = vec![0f32; SEGMENT];
                let at = (cs as i64 - start) as usize;
                v[at..at + ce - cs].copy_from_slice(&mix[c][cs..ce]);
                v
            });
            let st = self.core(&chunk)?;
            // center_trim(out, length), then the weighted sum
            let lo = delta / 2;
            for (k, s) in st.iter().enumerate() {
                for c in 0..2 {
                    let o = &mut out[k][c][offset..offset + length];
                    for (i, v) in o.iter_mut().enumerate() {
                        *v += weight[i] * s[c][lo + i];
                    }
                }
            }
            for (i, v) in sum_w[offset..offset + length].iter_mut().enumerate() {
                *v += weight[i];
            }
            offset += stride;
        }
        for s in out.iter_mut() {
            for ch in s.iter_mut() {
                for (v, w) in ch.iter_mut().zip(&sum_w) {
                    *v /= w;
                }
            }
        }
        Ok(out)
    }

    /// cues.demucs_stems(x, sr): resampled to 44.1 kHz, normalized by the mono mix's mean and std, separated, the
    /// normalization undone. x is [channel][sample] (two channels).
    pub fn stems(&self, x: &[Vec<f32>; 2], sr: u32, cancel: &dyn Fn() -> bool) -> Result<Vec<[Vec<f32>; 2]>, String> {
        let seg: [Vec<f32>; 2] = if sr != SAMPLERATE {
            let r = resample::ResampleFrac::new(sr, SAMPLERATE);
            [r.apply(&x[0]), r.apply(&x[1])]
        } else {
            [x[0].clone(), x[1].clone()]
        };
        let n = seg[0].len();
        if n == 0 {
            return Err("demucs: no audio".into());
        }
        let r: Vec<f64> = seg[0].iter().zip(&seg[1]).map(|(a, b)| ((a + b) / 2.0) as f64).collect();
        let mean = r.iter().sum::<f64>() / n as f64;
        let var = if n > 1 { r.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / (n - 1) as f64 } else { f64::NAN };
        let (mu, sd) = (mean as f32, var.sqrt() as f32 + 1e-8);
        let norm: [Vec<f32>; 2] = std::array::from_fn(|c| seg[c].iter().map(|v| (v - mu) / sd).collect());
        let mut st = self.apply(&norm, cancel)?;
        for s in st.iter_mut() {
            for ch in s.iter_mut() {
                for v in ch.iter_mut() {
                    *v = *v * sd + mu;
                }
            }
        }
        Ok(st)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// tests/test_demucs.py's same_stems_every_run: the same audio gives the same stems on every run (Python's
    /// shifts=1 moved the input by a random 0-0.5 s each time, docs/notes/bugs.md). On the CPU, where a run is
    /// deterministic; the model isn't in the repo.
    #[test]
    #[ignore = "needs the model: TRACK_ANALYZER_DEMUCS_MODEL=<htdemucs.onnx> cargo test -p demucs -- --ignored"]
    fn same_stems_every_run() {
        let model = std::env::var("TRACK_ANALYZER_DEMUCS_MODEL").expect("TRACK_ANALYZER_DEMUCS_MODEL");
        let sep = Separator::open(Path::new(&model), Device::Cpu, &Config::default()).unwrap();
        let n = 3 * 44100;
        let mut seed = 1u64;
        let ch: Vec<f32> = (0..n)
            .map(|i| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let noise = ((seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.1;
                (2.0 * std::f32::consts::PI * 110.0 * i as f32 / 44100.0).sin() * 0.3 + noise
            })
            .collect();
        let x = [ch.clone(), ch];
        let a = sep.stems(&x, 44100, &|| false).unwrap();
        let b = sep.stems(&x, 44100, &|| false).unwrap();
        assert_eq!(a.len(), 4);
        assert!(a.iter().all(|s| s[0].len() == n && s[1].len() == n));
        assert!(a == b);
    }
}
