//! The add-up step (mixture consistency; dsp/stems_ref.py's add_up with power 2), streamed: what the stems miss of the
//! mix, bin by bin of an STFT (n_fft 4096, hop 1024, periodic Hann, centred, reflect-padded, as torch.stft), goes
//! back to the stems by their power in that bin (all equal where they have none); then what float rounding left is
//! shared out equally. The stems then add up to the mix. In f64, as add_up does it.
//!
//! The whole-track STFT is computed frame by frame as the stems arrive: frame t needs samples up to t * hop + n_fft / 2,
//! and sample k is final once every frame over it is done. Memory: a few frames, whatever the track's length.

use std::collections::VecDeque;
use std::f64::consts::PI;
use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};

pub const N_FFT: usize = 4096;
pub const HOP: usize = 1024;
const HALF: usize = N_FFT / 2;

pub struct AddUp<'a> {
    mix: &'a [Vec<f32>; 2],
    n: usize,
    stems: usize,
    /// Stems received and still needed: track samples from `s0`, [stem][channel]
    got: Vec<[VecDeque<f32>; 2]>,
    s0: usize,
    received: usize,
    /// The inverse STFT's overlap-add per stem, padded samples from `o0` (= emitted + HALF)
    ola: Vec<[VecDeque<f64>; 2]>,
    /// Frames done, of 1 + n / hop
    next: usize,
    frames: usize,
    /// Track samples handed on
    emitted: usize,
    w: Vec<f64>,
    fwd: Arc<dyn RealToComplex<f64>>,
    inv: Arc<dyn ComplexToReal<f64>>,
}

impl<'a> AddUp<'a> {
    /// For `stems` stems of `mix`. A track of HALF samples or fewer can't be reflect-padded (torch.stft refuses it):
    /// its stems pass through unchanged.
    pub fn new(mix: &'a [Vec<f32>; 2], stems: usize) -> AddUp<'a> {
        let n = mix[0].len();
        let w: Vec<f64> = (0..N_FFT).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / N_FFT as f64).cos()).collect();
        let mut planner = RealFftPlanner::<f64>::new();
        AddUp {
            mix,
            n,
            stems,
            got: (0..stems).map(|_| Default::default()).collect(),
            s0: 0,
            received: 0,
            ola: (0..stems).map(|_| Default::default()).collect(),
            next: 0,
            frames: 1 + n / HOP,
            emitted: 0,
            w,
            fwd: planner.plan_fft_forward(N_FFT),
            inv: planner.plan_fft_inverse(N_FFT),
        }
    }

    fn passes_through(&self) -> bool {
        self.n <= HALF
    }

    fn stem(&self, s: usize, c: usize, j: usize) -> f32 {
        self.got[s][c][j - self.s0]
    }

    /// The track sample under padded position p (reflection at both ends).
    fn src(&self, p: usize) -> usize {
        let j = p as isize - HALF as isize;
        let n = self.n as isize;
        (if j < 0 { -j } else if j >= n { 2 * (n - 1) - j } else { j }) as usize
    }

    /// The summed squared window at padded position p.
    fn env(&self, p: usize) -> f64 {
        let hi = (p / HOP).min(self.frames - 1);
        let lo = (p + 1).saturating_sub(N_FFT).div_ceil(HOP);
        (lo..=hi).map(|t| self.w[p - t * HOP] * self.w[p - t * HOP]).sum()
    }

    /// Frame t: its share of each stem, overlap-added.
    fn frame(&mut self, t: usize) {
        let ns = self.stems;
        let mut buf = self.fwd.make_input_vec();
        let mut spec: Vec<Vec<Complex<f64>>> = vec![Vec::new(); ns];
        let mut z = self.inv.make_input_vec();
        let mut y = self.inv.make_output_vec();
        let o0 = self.emitted + HALF;
        for c in 0..2 {
            for (s, sp) in spec.iter_mut().enumerate() {
                for i in 0..N_FFT {
                    buf[i] = self.stem(s, c, self.src(t * HOP + i)) as f64 * self.w[i];
                }
                let mut out = self.fwd.make_output_vec();
                self.fwd.process(&mut buf, &mut out).expect("fft");
                *sp = out;
            }
            // mix - src.sum(0) in float32 (numpy), then float64
            for i in 0..N_FFT {
                let j = self.src(t * HOP + i);
                let mut sum = 0f32;
                for s in 0..ns {
                    sum += self.stem(s, c, j);
                }
                buf[i] = (self.mix[c][j] - sum) as f64 * self.w[i];
            }
            let mut left = self.fwd.make_output_vec();
            self.fwd.process(&mut buf, &mut left).expect("fft");
            for s in 0..ns {
                for f in 0..=HALF {
                    let tot: f64 = spec.iter().map(|x| x[f].norm_sqr()).sum();
                    let g = if tot > 1e-20 { spec[s][f].norm_sqr() / tot } else { 1.0 / ns as f64 };
                    z[f] = left[f] * g;
                }
                z[0].im = 0.0;
                z[HALF].im = 0.0;
                self.inv.process(&mut z, &mut y).expect("ifft");
                let ola = &mut self.ola[s][c];
                // the deque starts at padded o0: what is before it was handed on, or is the centring pad (frames 0
                // and 1 start there), which istft drops
                while ola.len() < (t * HOP + N_FFT).saturating_sub(o0) {
                    ola.push_back(0.0);
                }
                for i in 0..N_FFT {
                    if let Some(at) = (t * HOP + i).checked_sub(o0) {
                        ola[at] += y[i] / N_FFT as f64 * self.w[i];
                    }
                }
            }
        }
    }

    /// Frames that can be done with the samples received.
    fn ready(&self, t: usize) -> bool {
        t < self.frames && (self.received == self.n || self.received > (t * HOP + HALF).max(HALF))
    }

    /// Takes the next finished stems (in order) and gives back the added-up samples that are final now.
    pub fn push(&mut self, block: Vec<[Vec<f32>; 2]>) -> Vec<[Vec<f32>; 2]> {
        if self.passes_through() {
            return block;
        }
        assert_eq!(block.len(), self.stems);
        let k = block[0][0].len();
        for (g, b) in self.got.iter_mut().zip(block) {
            for c in 0..2 {
                g[c].extend(b[c].iter());
            }
        }
        self.received += k;
        assert!(self.received <= self.n);
        self.drain()
    }

    fn drain(&mut self) -> Vec<[Vec<f32>; 2]> {
        while self.ready(self.next) {
            self.frame(self.next);
            self.next += 1;
        }
        // track sample k is final once every frame over padded k + HALF is done
        let upto = if self.next == self.frames { self.n } else { (self.next * HOP).saturating_sub(HALF).min(self.n) };
        let from = self.emitted;
        let ns = self.stems;
        let mut out: Vec<[Vec<f32>; 2]> = (0..ns).map(|_| [Vec::new(), Vec::new()]).collect();
        let mut v = vec![0f64; ns];
        for k in from..upto {
            let e = self.env(k + HALF);
            for c in 0..2 {
                let mut sum = 0f64;
                for s in 0..ns {
                    let x = self.stem(s, c, k) as f64 + self.ola[s][c][k - from] / e;
                    v[s] = x;
                    sum += x;
                }
                let rest = (self.mix[c][k] as f64 - sum) / ns as f64;
                for s in 0..ns {
                    out[s][c].push((v[s] + rest) as f32);
                }
            }
        }
        let gone = upto - from;
        for o in self.ola.iter_mut() {
            for ch in o.iter_mut() {
                ch.drain(..gone.min(ch.len()));
            }
        }
        self.emitted = upto;
        // stems no frame still to come reads, and already handed on
        let keep_from = self.emitted.min((self.next * HOP).saturating_sub(N_FFT)).min(self.received);
        if keep_from > self.s0 {
            let d = keep_from - self.s0;
            for g in self.got.iter_mut() {
                for ch in g.iter_mut() {
                    ch.drain(..d);
                }
            }
            self.s0 = keep_from;
        }
        out
    }
}

/// add_up on whole arrays (tests; the streamed one must give the same).
pub fn whole(mix: &[Vec<f32>; 2], stems: &[[Vec<f32>; 2]]) -> Vec<[Vec<f32>; 2]> {
    let mut a = AddUp::new(mix, stems.len());
    let mut out = a.push(stems.to_vec());
    let rest = a.drain();
    for (o, r) in out.iter_mut().zip(rest) {
        for c in 0..2 {
            o[c].extend(r[c].iter());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(n: usize, seed: u64) -> Vec<f32> {
        let mut s = seed;
        (0..n)
            .map(|_| {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (s >> 40) as f32 / (1u64 << 24) as f32 - 0.5
            })
            .collect()
    }

    fn case(n: usize) -> ([Vec<f32>; 2], Vec<[Vec<f32>; 2]>) {
        let mix = [noise(n, 1), noise(n, 2)];
        // three stems that miss the mix: two shares of it and some noise of their own
        let stems = (0..3u64)
            .map(|s| std::array::from_fn(|c| {
                let e = noise(n, 10 + s * 2 + c as u64);
                mix[c].iter().zip(e).map(|(m, e)| m * (0.2 + 0.1 * s as f32) + e * 0.05).collect()
            }))
            .collect();
        (mix, stems)
    }

    #[test]
    fn stems_add_up_to_the_mix() {
        for n in [2049usize, 5000, 44100] {
            let (mix, stems) = case(n);
            let out = whole(&mix, &stems);
            for c in 0..2 {
                assert_eq!(out[0][c].len(), n);
                let err = (0..n).map(|k| (mix[c][k] - out.iter().map(|s| s[c][k]).sum::<f32>()).abs()).fold(0f32, f32::max);
                assert!(err < 1e-6, "n {n}: {err}");
            }
        }
    }

    /// Streamed in uneven blocks (one sample, a few, more than a frame) = all at once.
    #[test]
    fn streamed_as_whole() {
        for n in [2049usize, 9000, 30001] {
            let (mix, stems) = case(n);
            let want = whole(&mix, &stems);
            let mut a = AddUp::new(&mix, 3);
            let mut got: Vec<[Vec<f32>; 2]> = vec![Default::default(); 3];
            let mut at = 0;
            for size in [1usize, 7, 5000, 3, 1024].iter().cycle() {
                if at == n {
                    break;
                }
                let e = (at + size).min(n);
                let block = stems.iter().map(|s| std::array::from_fn(|c| s[c][at..e].to_vec())).collect();
                for (g, o) in got.iter_mut().zip(a.push(block)) {
                    for c in 0..2 {
                        g[c].extend(o[c].iter());
                    }
                }
                at = e;
            }
            assert!(got == want, "n {n}");
            assert!(a.got[0][0].len() <= 2 * N_FFT + 5000, "kept {}", a.got[0][0].len());
        }
    }

    #[test]
    fn short_tracks_pass_through() {
        let (mix, stems) = case(HALF);
        assert!(whole(&mix, &stems) == stems);
    }
}
