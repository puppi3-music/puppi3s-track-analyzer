//! The stem separation engine (2.1 stems, Phase 2; docs/notes/stems.md). One network per model as ONNX
//! (dsp/scformer_export.py, dsp/roformer_export.py), with a JSON sidecar beside it (`sidecar`); around it, what
//! ZFTurbo's MSST does in PyTorch:
//! - `scformer`: SC-Former's STFT before the network and its iSTFT after the masks
//! - `subband`: SubRoformer's subband filterbank and 32-point STFT, and their inverses
//! - `stft`: BS-RoFormer's (SW's) plain STFT and iSTFT
//! - `demix`: the chunks, their overlap and the overlap-add (utils/model_utils.demix), streamed
//! - `addup`: the add-up step, so the stems sum to the mix (on or off)
//! - `measure`: the null test and the SDR against another set of stems (roformer-probe)
//! - `StemFiles`: each stem written to disk as it is finished, so memory stays flat on an hour-long mix
//! - `stand_in`: the tests' small networks of each family, whose stems are known
//!
//! A track at another rate than the model's (SubRoformer: 48 kHz) is resampled with julius's resample_frac (crates/
//! resample) on the way in, and its stems on the way back; the add-up step then runs at the track's rate against the
//! track itself, which hands the stems back the top band the resampling cut.

pub mod addup;
pub mod demix;
pub mod measure;
pub mod scformer;
pub mod sidecar;
pub mod stand_in;
pub mod stft;
pub mod subband;

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use accel::ort::session::Session;
use accel::ort::value::Tensor;
pub use accel::{self, Config, Device, DeviceInfo};
use realfft::num_complex::Complex;

type C64 = Complex<f64>;

pub use sidecar::{FrontEnd, Sidecar};

fn err<E: std::fmt::Display>(e: E) -> String {
    format!("separate: {e}")
}

/// What a model needs around its network, ready for one chunk.
enum Front {
    ScFormer(scformer::ScStft),
    Subband(Box<subband::Subband>),
    /// The STFT, and whether bin 0 is zeroed after masking
    Stft(stft::Stft, bool),
}

/// float32 little-endian values from `bytes` at byte offset `at`.
fn floats(bytes: &[u8], at: usize, n: usize, what: &str) -> Result<Vec<f32>, String> {
    let b = bytes.get(at..at + 4 * n).ok_or_else(|| err(format!("the front end's file is too short for {what}")))?;
    Ok(b.as_chunks::<4>().0.iter().map(|v| f32::from_le_bytes(*v)).collect())
}

impl Front {
    fn new(sc: &Sidecar, model: &Path) -> Result<Front, String> {
        match &sc.front_end {
            FrontEnd::ScFormer { n_fft, hop } => {
                let f = scformer::ScStft::new(*n_fft, *hop, sc.chunk);
                let want_in = [1, 4, f.bins(), f.frames];
                let want_out = [1, sc.stems.len(), 4, f.bins(), f.frames];
                if sc.input.1 != want_in || sc.output.1 != want_out {
                    return Err(err(format!(
                        "{}: the sidecar's shapes {:?} -> {:?} aren't SC-Former's for a chunk of {} ({want_in:?} -> {want_out:?})",
                        sc.model, sc.input.1, sc.output.1, sc.chunk
                    )));
                }
                Ok(Front::ScFormer(f))
            }
            FrontEnd::Subband(b) => {
                let p = model.with_file_name(&b.file);
                let bytes = std::fs::read(&p).map_err(|e| err(format!("{}: {e}", p.display())))?;
                let bandpass = floats(&bytes, b.filters_at, b.bands * b.bandpass_len, "the band filters")?;
                let upsample = floats(&bytes, b.upsample_at, b.upsample_len, "the upsample filter")?;
                let centres = floats(&bytes, b.centres_at, b.bands, "the band centres")?;
                let fl = subband::Filters { bandpass: &bandpass, upsample: &upsample, centres: &centres };
                let f = subband::Subband::new(&fl, b.factor, sc.sample_rate, sc.chunk, b.n_fft, b.hop).map_err(err)?;
                let want_in = [1, f.features(), f.frames, f.bands];
                let want_out = [1, sc.stems.len(), f.features(), f.frames, f.bands];
                if sc.input.1 != want_in || sc.output.1 != want_out {
                    return Err(err(format!(
                        "{}: the sidecar's shapes {:?} -> {:?} aren't SubRoformer's for a chunk of {} ({want_in:?} -> {want_out:?})",
                        sc.model, sc.input.1, sc.output.1, sc.chunk
                    )));
                }
                Ok(Front::Subband(Box::new(f)))
            }
            FrontEnd::Stft { n_fft, hop, zero_dc } => {
                let f = stft::Stft::new(*n_fft, *hop, sc.chunk).map_err(|e| err(format!("{}: {e}", sc.model)))?;
                let want_in = [1, f.frames, f.bins() * 4];
                let want_out = [1, sc.stems.len(), f.frames, f.bins() * 4];
                if sc.input.1 != want_in || sc.output.1 != want_out {
                    return Err(err(format!(
                        "{}: the sidecar's shapes {:?} -> {:?} aren't BS-RoFormer's for a chunk of {} ({want_in:?} -> {want_out:?})",
                        sc.model, sc.input.1, sc.output.1, sc.chunk
                    )));
                }
                Ok(Front::Stft(f, *zero_dc))
            }
            FrontEnd::Other(name) => Err(err(format!("{}: front end \"{name}\" isn't supported yet", sc.model))),
        }
    }
}

/// One chunk [channel][sample] through the front end, the network and back: its stems [stem][channel][sample].
fn run(s: &mut Session, sc: &Sidecar, front: &Front, chunk: &[Vec<f32>; 2]) -> Result<Vec<[Vec<f32>; 2]>, String> {
    match front {
        Front::ScFormer(f) => {
            let (bins, frames) = (f.bins(), f.frames);
            let per = bins * frames;
            let spec: [Vec<Complex<f64>>; 2] = std::array::from_fn(|c| f.stft(&chunk[c]));
            // (left re, left im, right re, right im) x bins x frames, float32
            let mut packed = Vec::with_capacity(4 * per);
            for sp in &spec {
                packed.extend(sp.iter().map(|z| z.re as f32));
                packed.extend(sp.iter().map(|z| z.im as f32));
            }
            let input = Tensor::from_array(([1usize, 4, bins, frames], packed.into_boxed_slice())).map_err(err)?;
            let out = s.run(accel::ort::inputs![sc.input.0.as_str() => input]).map_err(err)?;
            let (shape, mask) = out[sc.output.0.as_str()].try_extract_tensor::<f32>().map_err(err)?;
            let ns = sc.stems.len();
            assert_eq!(&shape[..], &[1, ns as i64, 4, bins as i64, frames as i64]);
            Ok((0..ns)
                .map(|k| {
                    std::array::from_fn(|c| {
                        let m = &mask[(k * 4 + 2 * c) * per..];
                        let masked: Vec<Complex<f64>> = (0..per)
                            .map(|i| spec[c][i] * Complex::new(m[i] as f64, m[per + i] as f64))
                            .collect();
                        f.istft(&masked)
                    })
                })
                .collect())
        }
        Front::Subband(f) => {
            let (nf, fr, kb, t) = (f.n_fft, f.frames, f.bands, f.t);
            let z = f.analysis(chunk);
            // [channel][band] -> [frame][bin]
            let spec: Vec<Vec<C64>> = subband::par(2 * kb, |j| {
                let (c, k) = (j / kb, j % kb);
                f.stft(&z[c][k * t..(k + 1) * t], &mut vec![])
            });
            drop(z);
            // features [(c * n_fft + f) * 2 + ri][frame][band], float32
            let per = fr * kb;
            let mut packed = vec![0f32; f.features() * per];
            for (j, sp) in spec.iter().enumerate() {
                let (c, k) = (j / kb, j % kb);
                for tt in 0..fr {
                    for b in 0..nf {
                        let v = sp[tt * nf + b];
                        let d = (c * nf + b) * 2;
                        packed[d * per + tt * kb + k] = v.re as f32;
                        packed[(d + 1) * per + tt * kb + k] = v.im as f32;
                    }
                }
            }
            let shape = [1usize, f.features(), fr, kb];
            let input = Tensor::from_array((shape, packed.into_boxed_slice())).map_err(err)?;
            let out = s.run(accel::ort::inputs![sc.input.0.as_str() => input]).map_err(err)?;
            let (shape, mask) = out[sc.output.0.as_str()].try_extract_tensor::<f32>().map_err(err)?;
            let ns = sc.stems.len();
            assert_eq!(&shape[..], &[1, ns as i64, f.features() as i64, fr as i64, kb as i64]);
            // each stem and channel: the features times the mask, istft per band, synthesis
            let mut done = subband::par(2 * ns, |j| {
                let (st, c) = (j / 2, j % 2);
                let m = &mask[st * f.features() * per..];
                let mut scratch = vec![];
                let mut bands = Vec::with_capacity(kb * t);
                for k in 0..kb {
                    let sp = &spec[c * kb + k];
                    let mut masked: Vec<C64> = (0..fr * nf)
                        .map(|i| {
                            let (tt, b) = (i / nf, i % nf);
                            let d = (c * nf + b) * 2;
                            let at = tt * kb + k;
                            sp[i] * C64::new(m[d * per + at] as f64, m[(d + 1) * per + at] as f64)
                        })
                        .collect();
                    bands.extend(f.istft(&mut masked, &mut scratch));
                }
                f.synthesis(&bands)
            })
            .into_iter();
            Ok((0..ns).map(|_| std::array::from_fn(|_| done.next().expect("a stem's channel"))).collect())
        }
        Front::Stft(f, zero_dc) => {
            let (bins, frames) = (f.bins(), f.frames);
            let spec: [Vec<C64>; 2] = std::array::from_fn(|c| f.stft(&chunk[c]));
            // [frame][(bin, channel, re/im)], float32
            let width = bins * 4;
            let mut packed = Vec::with_capacity(frames * width);
            for t in 0..frames {
                for b in 0..bins {
                    for sp in &spec {
                        let z = sp[t * bins + b];
                        packed.push(z.re as f32);
                        packed.push(z.im as f32);
                    }
                }
            }
            let input = Tensor::from_array(([1usize, frames, width], packed.into_boxed_slice())).map_err(err)?;
            let out = s.run(accel::ort::inputs![sc.input.0.as_str() => input]).map_err(err)?;
            let (shape, mask) = out[sc.output.0.as_str()].try_extract_tensor::<f32>().map_err(err)?;
            let ns = sc.stems.len();
            assert_eq!(&shape[..], &[1, ns as i64, frames as i64, width as i64]);
            let mut done = subband::par(2 * ns, |j| {
                let (st, c) = (j / 2, j % 2);
                let m = &mask[st * frames * width..(st + 1) * frames * width];
                let mut masked: Vec<C64> = (0..frames * bins)
                    .map(|i| {
                        let (t, b) = (i / bins, i % bins);
                        if b == 0 && *zero_dc {
                            return C64::new(0.0, 0.0);
                        }
                        let at = t * width + (b * 2 + c) * 2;
                        spec[c][i] * C64::new(m[at] as f64, m[at + 1] as f64)
                    })
                    .collect();
                f.istft(&mut masked)
            })
            .into_iter();
            Ok((0..ns).map(|_| std::array::from_fn(|_| done.next().expect("a stem's channel"))).collect())
        }
    }
}

/// The GPU check's input: one chunk of something like a track (a kick every 0.47 s, a bass line, a chord and noise,
/// from a fixed seed), at `sr`.
fn check_chunk(len: usize, sr: u32) -> [Vec<f32>; 2] {
    use std::f32::consts::TAU;
    let sr = sr as f32;
    let mut seed = 1u64;
    let mut noise = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5
    };
    std::array::from_fn(|c| {
        (0..len)
            .map(|i| {
                let t = i as f32 / sr;
                let beat = t % 0.47;
                let kick = (TAU * 55.0 * beat).sin() * (-beat * 30.0).exp() * 0.6;
                let bass = (TAU * 110.0 * t).sin() * 0.15;
                let chord: f32 = [261.6, 329.6, 392.0].iter().map(|f| (TAU * f * t + c as f32).sin() * 0.05).sum();
                kick + bass + chord + noise() * 0.02
            })
            .collect()
    })
}

/// A model, loaded: its sidecar and its session on the device accel picked. One chunk at a time (the session is behind
/// a lock). A GPU that fails during a run is given up for the next device (accel::failed) and the chunk done again there.
pub struct Separator {
    pub sidecar: Sidecar,
    front: Front,
    session: Mutex<(Session, DeviceInfo)>,
    model: PathBuf,
    want: Device,
    cfg: Config,
}

/// How to run a track.
#[derive(Clone, Debug)]
pub struct Options {
    /// The add-up step (the stems sum to the mix)
    pub add_up: bool,
    /// MSST's num_overlap; None: the sidecar's
    pub overlap: Option<usize>,
}

impl Default for Options {
    fn default() -> Options {
        Options { add_up: true, overlap: None }
    }
}

fn open_on(model: &Path, sc: &Sidecar, front: &Front, device: Device, cfg: &Config) -> Result<(Session, DeviceInfo), String> {
    let bytes = std::fs::read(model).map_err(|e| err(format!("{}: {e}", model.display())))?;
    let chunk = check_chunk(sc.chunk, sc.sample_rate);
    let check = |s: &mut Session| -> Result<Vec<f32>, String> {
        Ok(run(s, sc, front, &chunk)?.into_iter().flatten().flatten().collect())
    };
    accel::open(&accel::Model { id: &sc.model, bytes: &bytes, check: &check }, device, cfg).map_err(err)
}

impl Separator {
    /// The ONNX file `model` (its sidecar beside it, .json) on `device`, or the next device that works.
    pub fn open(model: &Path, device: Device, cfg: &Config) -> Result<Separator, String> {
        let sidecar = Sidecar::beside(model).map_err(err)?;
        let front = Front::new(&sidecar, model)?;
        let s = open_on(model, &sidecar, &front, device, cfg)?;
        Ok(Separator { sidecar, front, session: Mutex::new(s), model: model.into(), want: device, cfg: cfg.clone() })
    }

    /// The device in use, and why the ones before it weren't.
    pub fn info(&self) -> DeviceInfo {
        self.session.lock().unwrap_or_else(|e| e.into_inner()).1.clone()
    }

    /// One chunk on the session's device; on a GPU that fails, again on the next device.
    fn core(&self, chunk: &[Vec<f32>; 2]) -> Result<Vec<[Vec<f32>; 2]>, String> {
        let mut g = self.session.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let r = if accel::fake_failure(g.1.device, "run") {
                Err(err("faked failure (TRACK_ANALYZER_ACCEL_FAIL)"))
            } else {
                run(&mut g.0, &self.sidecar, &self.front, chunk)
            };
            match r {
                Err(e) if g.1.device != Device::Cpu => {
                    accel::failed(&g.1, &e, &self.cfg);
                    *g = open_on(&self.model, &self.sidecar, &self.front, self.want, &self.cfg)?;
                }
                r => return r,
            }
        }
    }

    /// Separates `mix` (two channels at `rate`; resampled to the model's rate and back when they differ) and hands
    /// the stems to `out` as they are finished, in order: [stem][channel][sample], stems in the sidecar's order, `mix`'s
    /// length in all. `cancel` is asked before each chunk; `progress(chunks done, chunks)` after it.
    pub fn separate(
        &self,
        mix: &[Vec<f32>; 2],
        rate: u32,
        opt: &Options,
        out: &mut demix::Out,
        cancel: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<(), String> {
        let n = mix[0].len();
        if n == 0 || mix[1].len() != n {
            return Err(err("no audio"));
        }
        let sc = &self.sidecar;
        let ns = sc.stems.len();
        let sr = sc.sample_rate;
        // the whole track at the model's rate (in memory, as the track is)
        let resampled = (rate != sr).then(|| {
            let r = resample::ResampleFrac::new(rate, sr);
            [r.apply(&mix[0]), r.apply(&mix[1])]
        });
        let m = resampled.as_ref().unwrap_or(mix);
        if m[0].is_empty() {
            return Err(err("no audio"));
        }
        let plan = demix::Plan::new(m[0].len(), sc.chunk, opt.overlap.unwrap_or(sc.overlap));
        let mut model = |x: &[Vec<f32>; 2]| self.core(x);
        // the add-up step at the track's rate, against the track itself
        let mut add = opt.add_up.then(|| addup::AddUp::new(mix, ns));
        let mut hand = |b: Vec<[Vec<f32>; 2]>| -> Result<(), String> {
            let b = match add.as_mut() {
                Some(a) => a.push(b),
                None => b,
            };
            if b[0][0].is_empty() { Ok(()) } else { out(b) }
        };
        if resampled.is_none() {
            return demix::demix(m, &plan, &mut model, &mut hand, cancel, progress);
        }
        let back = resample::ResampleFrac::new(sr, rate);
        let mut streams: Vec<[resample::Stream; 2]> = (0..ns).map(|_| [back.stream(), back.stream()]).collect();
        let mut sent = 0usize;
        {
            let mut through = |b: Vec<[Vec<f32>; 2]>| -> Result<(), String> {
                let y: Vec<[Vec<f32>; 2]> = streams.iter_mut().zip(b).map(|(s, b)| [s[0].push(&b[0]), s[1].push(&b[1])]).collect();
                sent += y[0][0].len();
                hand(y)
            };
            demix::demix(m, &plan, &mut model, &mut through, cancel, progress)?;
        }
        let mut last: Vec<[Vec<f32>; 2]> = streams.into_iter().map(|[a, b]| [a.finish(), b.finish()]).collect();
        // resample_frac's floor(new * n / old), there and back, can end a sample or two short of the track: zeros
        // there, as dsp/stems_ref.py's fit (the add-up hands them the mix's share)
        let k = last[0][0].len();
        let want = n.checked_sub(sent).ok_or_else(|| err("resampled stems longer than the track"))?;
        for s in &mut last {
            for ch in s.iter_mut() {
                ch.resize(want, 0.0);
            }
        }
        debug_assert!(k <= want);
        hand(last)
    }

    /// A short piece's stems in memory, at `rate`, in the order of `names`: [stem][channel][sample].
    pub fn stems(&self, x: &[Vec<f32>; 2], rate: u32, names: &[&str], opt: &Options, cancel: &dyn Fn() -> bool) -> Result<Vec<[Vec<f32>; 2]>, String> {
        let at = |n: &&str| self.sidecar.stems.iter().position(|s| s == n).ok_or_else(|| err(format!("{} has no stem \"{n}\"", self.sidecar.model)));
        let order = names.iter().map(at).collect::<Result<Vec<usize>, String>>()?;
        let mut all: Vec<[Vec<f32>; 2]> = vec![Default::default(); names.len()];
        let mut out = |b: Vec<[Vec<f32>; 2]>| {
            for (s, &k) in all.iter_mut().zip(&order) {
                (0..2).for_each(|c| s[c].extend_from_slice(&b[k][c]));
            }
            Ok(())
        };
        self.separate(x, rate, opt, &mut out, cancel, &mut |_, _| {})?;
        Ok(all)
    }
}

/// The stems on disk as they come: `<dir>/<stem>.f32`, float32 little-endian, left and right interleaved.
pub struct StemFiles {
    pub paths: Vec<PathBuf>,
    files: Vec<BufWriter<File>>,
    pub samples: usize,
}

impl StemFiles {
    pub fn create(dir: &Path, stems: &[String]) -> Result<StemFiles, String> {
        std::fs::create_dir_all(dir).map_err(|e| err(format!("{}: {e}", dir.display())))?;
        let paths: Vec<PathBuf> = stems.iter().map(|s| dir.join(format!("{s}.f32"))).collect();
        let files = paths
            .iter()
            .map(|p| File::create(p).map(|f| BufWriter::with_capacity(1 << 20, f)).map_err(|e| err(format!("{}: {e}", p.display()))))
            .collect::<Result<_, _>>()?;
        Ok(StemFiles { paths, files, samples: 0 })
    }

    pub fn put(&mut self, block: Vec<[Vec<f32>; 2]>) -> Result<(), String> {
        assert_eq!(block.len(), self.files.len());
        let k = block[0][0].len();
        let mut bytes = Vec::with_capacity(8 * k);
        for (f, (s, p)) in self.files.iter_mut().zip(block.iter().zip(&self.paths)) {
            bytes.clear();
            for i in 0..k {
                bytes.extend_from_slice(&s[0][i].to_le_bytes());
                bytes.extend_from_slice(&s[1][i].to_le_bytes());
            }
            f.write_all(&bytes).map_err(|e| err(format!("{}: {e}", p.display())))?;
        }
        self.samples += k;
        Ok(())
    }

    pub fn finish(mut self) -> Result<Vec<PathBuf>, String> {
        for (f, p) in self.files.iter_mut().zip(&self.paths) {
            f.flush().map_err(|e| err(format!("{}: {e}", p.display())))?;
        }
        Ok(self.paths)
    }
}
