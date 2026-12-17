//! BS-RoFormer's front end (MSST models/bs_roformer/bs_roformer.py, BSRoformer.forward around the network), in f64:
//! - torch.stft: periodic Hann of n_fft (float32, as torch.hann_window makes it), centred (n_fft / 2 reflected samples
//!   on each side: x[-j] = x[j]), one-sided, not normalized; frames = chunk / hop + 1
//! - the network's input: [frame][(bin, channel, re/im)] (einops `t (f s c)`), float32
//! - its output, one complex mask per stem in the same layout, times the STFT; bin 0 zeroed (zero_dc)
//! - torch.istft: irfft (the imaginary parts of bin 0 and the top bin ignored), the window, overlap-add, divided by
//!   the summed squared window, the n_fft / 2 samples in front dropped, `length` = the chunk

use std::f64::consts::PI;
use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};

type C64 = Complex<f64>;

pub struct Stft {
    pub n_fft: usize,
    pub hop: usize,
    /// Samples per chunk
    pub len: usize,
    pub frames: usize,
    w: Vec<f64>,
    /// The summed squared window at each sample of the centred signal (frames - 1) * hop + n_fft long
    env: Vec<f64>,
    fwd: Arc<dyn RealToComplex<f64>>,
    inv: Arc<dyn ComplexToReal<f64>>,
}

impl Stft {
    pub fn new(n_fft: usize, hop: usize, len: usize) -> Result<Stft, String> {
        if n_fft < 2 || !n_fft.is_multiple_of(2) || hop == 0 || hop > n_fft {
            return Err(format!("STFT {n_fft} / hop {hop}: not one this front end runs"));
        }
        // torch.stft's reflect padding needs more samples than it pads
        if len <= n_fft / 2 {
            return Err(format!("a chunk of {len} samples is too short for an STFT of {n_fft}"));
        }
        let frames = len / hop + 1;
        // torch.hann_window(n_fft) (periodic), float32
        let w: Vec<f64> = (0..n_fft).map(|n| (0.5 - 0.5 * (2.0 * PI * n as f64 / n_fft as f64).cos()) as f32 as f64).collect();
        let mut env = vec![0f64; (frames - 1) * hop + n_fft];
        for t in 0..frames {
            for (n, v) in w.iter().enumerate() {
                env[t * hop + n] += v * v;
            }
        }
        // torch.istft refuses a window that leaves a gap (its envelope under 1e-11) in the part it keeps
        let pad = n_fft / 2;
        if env[pad..pad + len].iter().any(|e| *e < 1e-11) {
            return Err(format!("STFT {n_fft} / hop {hop}: the window doesn't cover every sample"));
        }
        let mut planner = RealFftPlanner::<f64>::new();
        Ok(Stft { n_fft, hop, len, frames, w, env, fwd: planner.plan_fft_forward(n_fft), inv: planner.plan_fft_inverse(n_fft) })
    }

    /// One-sided: n_fft / 2 + 1.
    pub fn bins(&self) -> usize {
        self.n_fft / 2 + 1
    }

    /// One channel's spectrum, [frame][bin] (flat).
    pub fn stft(&self, x: &[f32]) -> Vec<C64> {
        assert_eq!(x.len(), self.len);
        let (n, pad, bins) = (self.len as i64, (self.n_fft / 2) as i64, self.bins());
        let mut buf = self.fwd.make_input_vec();
        let mut z = self.fwd.make_output_vec();
        let mut out = Vec::with_capacity(self.frames * bins);
        for t in 0..self.frames {
            for (i, b) in buf.iter_mut().enumerate() {
                let j = (t * self.hop + i) as i64 - pad;
                let j = if j < 0 { -j } else if j >= n { 2 * (n - 1) - j } else { j };
                *b = x[j as usize] as f64 * self.w[i];
            }
            self.fwd.process(&mut buf, &mut z).expect("fft");
            out.extend_from_slice(&z);
        }
        out
    }

    /// One channel back from its spectrum [frame][bin]: `len` samples. The spectrum is used as scratch.
    pub fn istft(&self, spec: &mut [C64]) -> Vec<f32> {
        let bins = self.bins();
        assert_eq!(spec.len(), self.frames * bins);
        let mut buf = self.inv.make_output_vec();
        let mut y = vec![0f64; self.env.len()];
        let scale = 1.0 / self.n_fft as f64;
        for (t, z) in spec.chunks_exact_mut(bins).enumerate() {
            // irfft ignores the imaginary parts of the first and last bins, as torch's does
            z[0].im = 0.0;
            z[bins - 1].im = 0.0;
            self.inv.process(z, &mut buf).expect("ifft");
            for (i, v) in buf.iter().enumerate() {
                y[t * self.hop + i] += v * scale * self.w[i];
            }
        }
        let pad = self.n_fft / 2;
        (pad..pad + self.len).map(|i| (y[i] / self.env[i]) as f32).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(len: usize) -> Vec<f32> {
        (0..len).map(|i| ((i as f32) * 0.37).sin() * 0.5 + ((i as f32) * 1.3).cos() * 0.1 + if i % 97 == 0 { 0.3 } else { 0.0 }).collect()
    }

    #[test]
    fn frames_as_torch_counts_them() {
        // SW's chunk: 588800 / 512 + 1
        assert_eq!(Stft::new(2048, 512, 588800).unwrap().frames, 1151);
        assert_eq!(Stft::new(64, 16, 1000).unwrap().frames, 63);
        assert!(Stft::new(64, 16, 32).is_err());
        assert!(Stft::new(64, 65, 1000).is_err());
    }

    /// istft(stft(x)) = x everywhere, ends included: centring with reflection keeps every sample (unlike SC-Former's
    /// zero padding), and the one-sided spectrum is the whole of a real signal.
    #[test]
    fn round_trip() {
        for (n_fft, hop, len) in [(2048, 512, 44100usize), (64, 16, 1000), (64, 16, 1024), (16, 4, 9)] {
            let s = Stft::new(n_fft, hop, len).unwrap();
            let x = signal(len);
            let y = s.istft(&mut s.stft(&x));
            let err = x.iter().zip(&y).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
            assert!(err < 1e-6, "n_fft {n_fft} len {len}: max error {err}");
        }
    }

    /// One frame against a DFT written out from torch.stft's definition.
    #[test]
    fn as_the_definition() {
        let (n_fft, hop, len) = (16usize, 4usize, 40usize);
        let s = Stft::new(n_fft, hop, len).unwrap();
        let x = signal(len);
        let spec = s.stft(&x);
        let padded: Vec<f64> = (0..len + n_fft)
            .map(|p| {
                let j = p as i64 - (n_fft / 2) as i64;
                let j = if j < 0 { -j } else if j >= len as i64 { 2 * (len as i64 - 1) - j } else { j };
                x[j as usize] as f64
            })
            .collect();
        for t in [0, 3, s.frames - 1] {
            for k in 0..s.bins() {
                let want: C64 = (0..n_fft)
                    .map(|n| {
                        let w = 0.5 - 0.5 * (2.0 * PI * n as f64 / n_fft as f64).cos();
                        C64::from_polar(padded[t * hop + n] * w, -2.0 * PI * (k * n) as f64 / n_fft as f64)
                    })
                    .sum();
                assert!((spec[t * s.bins() + k] - want).norm() < 1e-5, "frame {t} bin {k}");
            }
        }
    }
}
