//! SC-Former's front end: SCFormer.stft and SCFormer.istft (MSST models/sc_former/sc_former.py), in f64.
//! - window: 0.5 * (1 - cos(2 pi (n + 1) / (n_fft + 1))), made in float64 and stored as float32 (a Hann of n_fft + 2
//!   points without its two zeros: not torch's periodic one)
//! - stft: zeros before (n_fft - hop) and after (to (frames - 1) * hop + n_fft), torch.stft(center=False), the top bin
//!   dropped; frames = ceil(L / hop) + n_fft / hop - 1, made even
//! - istft: the top bin put back as zero, irfft, the window, overlap-add, divided by the summed squared window, the
//!   (n_fft - hop) samples in front dropped

use std::f64::consts::PI;
use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};

pub struct ScStft {
    pub n_fft: usize,
    pub hop: usize,
    /// Samples per chunk
    pub len: usize,
    pub frames: usize,
    w: Vec<f64>,
    /// The summed squared window at each output sample (after the front pad)
    env: Vec<f64>,
    fwd: Arc<dyn RealToComplex<f64>>,
    inv: Arc<dyn ComplexToReal<f64>>,
}

/// SCFormer.forward's frame count for a chunk of `len` samples.
pub fn frames_for(len: usize, n_fft: usize, hop: usize) -> usize {
    let f = len.div_ceil(hop) + n_fft / hop - 1;
    f + f % 2
}

impl ScStft {
    pub fn new(n_fft: usize, hop: usize, len: usize) -> ScStft {
        let frames = frames_for(len, n_fft, hop);
        let w: Vec<f64> = (0..n_fft)
            .map(|i| (0.5 * (1.0 - (2.0 * PI * (i + 1) as f64 / (n_fft + 1) as f64).cos())) as f32 as f64)
            .collect();
        let pad = n_fft - hop;
        let env = (0..len)
            .map(|k| {
                let p = pad + k;
                // frames t with t * hop <= p < t * hop + n_fft
                let hi = (p / hop).min(frames - 1);
                let lo = (p + 1).saturating_sub(n_fft).div_ceil(hop);
                (lo..=hi).map(|t| w[p - t * hop] * w[p - t * hop]).sum()
            })
            .collect();
        let mut planner = RealFftPlanner::<f64>::new();
        ScStft { n_fft, hop, len, frames, w, env, fwd: planner.plan_fft_forward(n_fft), inv: planner.plan_fft_inverse(n_fft) }
    }

    /// Bins kept: n_fft / 2 (the top one dropped).
    pub fn bins(&self) -> usize {
        self.n_fft / 2
    }

    /// One channel's spectrum, [bin][frame] (flat).
    pub fn stft(&self, x: &[f32]) -> Vec<Complex<f64>> {
        assert_eq!(x.len(), self.len);
        let (bins, frames, pad) = (self.bins(), self.frames, self.n_fft - self.hop);
        let mut buf = self.fwd.make_input_vec();
        let mut z = self.fwd.make_output_vec();
        let mut out = vec![Complex::new(0.0, 0.0); bins * frames];
        for t in 0..frames {
            for (i, b) in buf.iter_mut().enumerate() {
                // position in the zero-padded signal t * hop + i, in x: that minus pad
                let j = (t * self.hop + i).wrapping_sub(pad);
                *b = if j < x.len() { x[j] as f64 * self.w[i] } else { 0.0 };
            }
            self.fwd.process(&mut buf, &mut z).expect("fft");
            for f in 0..bins {
                out[f * frames + t] = z[f];
            }
        }
        out
    }

    /// One channel back from its spectrum [bin][frame] (n_fft / 2 bins): `len` samples.
    pub fn istft(&self, spec: &[Complex<f64>]) -> Vec<f32> {
        let (bins, frames, pad) = (self.bins(), self.frames, self.n_fft - self.hop);
        assert_eq!(spec.len(), bins * frames);
        let mut z = self.inv.make_input_vec();
        let mut buf = self.inv.make_output_vec();
        let mut y = vec![0f64; self.len];
        let scale = 1.0 / self.n_fft as f64;
        for t in 0..frames {
            for f in 0..bins {
                z[f] = spec[f * frames + t];
            }
            z[bins] = Complex::new(0.0, 0.0);
            // irfft ignores the imaginary part of bin 0, as torch's does
            z[0].im = 0.0;
            self.inv.process(&mut z, &mut buf).expect("ifft");
            for (i, v) in buf.iter().enumerate() {
                let k = (t * self.hop + i).wrapping_sub(pad);
                if k < self.len {
                    y[k] += v * scale * self.w[i];
                }
            }
        }
        y.iter().zip(&self.env).map(|(v, e)| (v / e) as f32).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_as_scformer_counts_them() {
        // the shipped chunk: ceil(352800 / 1024) = 345, + 3 = 348 (even)
        assert_eq!(frames_for(352800, 4096, 1024), 348);
        assert_eq!(frames_for(1024 * 4, 4096, 1024), 8); // 4 + 3 = 7, made even
    }

    /// istft(stft(x)) = x for a signal with nothing at the top bin, which SCFormer.stft drops: so away from the ends,
    /// where the jump to the zero padding has energy at every frequency (PyTorch loses it the same way).
    #[test]
    fn round_trip() {
        for (n_fft, hop, len) in [(4096, 1024, 44100usize), (64, 16, 1000), (64, 16, 1024)] {
            let s = ScStft::new(n_fft, hop, len);
            let x: Vec<f32> = (0..len).map(|i| ((i as f32) * 0.37).sin() * 0.5 + ((i as f32) * 1.3).cos() * 0.1).collect();
            let y = s.istft(&s.stft(&x));
            let edge = n_fft;
            let (at, err) = x.iter().zip(&y).enumerate().skip(edge).take(len.saturating_sub(2 * edge))
                .map(|(i, (a, b))| (i, (a - b).abs())).fold((0, 0f32), |m, (i, e)| if e > m.1 { (i, e) } else { m });
            assert!(err < 1e-5, "n_fft {n_fft} len {len}: max error {err} at {at}");
        }
    }

    #[test]
    fn window_is_scformers() {
        let s = ScStft::new(8, 2, 16);
        // 0.5 * (1 - cos(2 pi k / 9)), k = 1..8: symmetric, no zeros
        assert!((s.w[0] - s.w[7]).abs() < 1e-7 && s.w[0] > 0.1);
        assert!((s.w[0] - (0.5 * (1.0 - (2.0 * PI / 9.0).cos()))).abs() < 1e-7);
    }
}
