//! julius.resample_frac (julius 0.2.7, zeros 24, rolloff 0.945): a windowed-sinc filter bank, one kernel per output
//! phase, applied with stride old_sr on the replicate-padded signal. The kernels are made in float32 as julius makes
//! them; the sums run in f64.
//!
//! One difference on purpose: julius takes floor(new_sr * length / old_sr) through a float32 tensor, which rounds a
//! fraction just under a whole number up (one extra sample at the end); here it is the exact floor.
//!
//! Used by Demucs (files not at 44.1 kHz) and crates/separate (SubRoformer's 48 kHz). `Stream` gives the same samples
//! block by block, so a long track's stems can be resampled as they come.

pub struct ResampleFrac {
    old: usize,
    new: usize,
    width: usize,
    /// [new][2 * width + old]
    kernel: Vec<Vec<f32>>,
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

impl ResampleFrac {
    pub fn new(old_sr: u32, new_sr: u32) -> ResampleFrac {
        let (zeros, rolloff) = (24usize, 0.945f64);
        let g = gcd(old_sr as usize, new_sr as usize);
        let (old, new) = (old_sr as usize / g, new_sr as usize / g);
        let sr = old.min(new) as f64 * rolloff;
        let width = (zeros as f64 * old as f64 / sr).ceil() as usize;
        let (srf, z, pi) = (sr as f32, zeros as f32, std::f64::consts::PI as f32);
        let kernel = (0..new)
            .map(|i| {
                let a = (-(i as f64) / new as f64) as f32;
                let mut k: Vec<f32> = (-(width as i64)..(width + old) as i64)
                    .map(|j| {
                        let t = ((a + j as f32 / old as f32) * srf).clamp(-z, z) * pi;
                        let win = (t / z / 2.0).cos().powi(2);
                        let s = if t == 0.0 { 1.0 } else { t.sin() / t };
                        s * win
                    })
                    .collect();
                let sum: f32 = k.iter().sum();
                k.iter_mut().for_each(|v| *v /= sum);
                k
            })
            .collect();
        ResampleFrac { old, new, width, kernel }
    }

    /// The output length: floor(new * n / old).
    pub fn out_len(&self, n: usize) -> usize {
        n * self.new / self.old
    }

    pub fn apply(&self, x: &[f32]) -> Vec<f32> {
        if self.old == self.new {
            return x.to_vec();
        }
        let n = x.len();
        if n == 0 {
            return vec![];
        }
        let (w, old) = (self.width, self.old);
        // F.pad(x, (width, width + old), mode="replicate")
        let mut p = Vec::with_capacity(n + 2 * w + old);
        p.extend(std::iter::repeat_n(x[0], w));
        p.extend_from_slice(x);
        p.extend(std::iter::repeat_n(x[n - 1], w + old));
        let klen = 2 * w + old;
        let frames = (p.len() - klen) / old + 1;
        let want = self.out_len(n);
        let mut y = Vec::with_capacity(want);
        'outer: for f in 0..frames {
            let s = &p[f * old..f * old + klen];
            for k in &self.kernel {
                if y.len() == want {
                    break 'outer;
                }
                y.push(k.iter().zip(s).map(|(a, b)| *a as f64 * *b as f64).sum::<f64>() as f32);
            }
        }
        debug_assert_eq!(y.len(), want);
        y
    }
}

/// ResampleFrac::apply fed block by block: `push` returns what is final so far, `finish` the rest (the end's replicate
/// padding). The samples are apply's on the whole signal, bit for bit. Holds one frame's worth of input.
pub struct Stream<'a> {
    r: &'a ResampleFrac,
    /// The padded signal from the next frame's first sample on
    p: Vec<f32>,
    /// Input samples so far
    n: usize,
    /// Output samples so far
    done: usize,
}

impl ResampleFrac {
    pub fn stream(&self) -> Stream<'_> {
        Stream { r: self, p: Vec::new(), n: 0, done: 0 }
    }
}

impl Stream<'_> {
    fn frames(&mut self, y: &mut Vec<f32>, cap: usize) {
        let (old, klen) = (self.r.old, 2 * self.r.width + self.r.old);
        let mut at = 0;
        while at + klen <= self.p.len() {
            let s = &self.p[at..at + klen];
            for k in &self.r.kernel {
                if self.done == cap {
                    break;
                }
                y.push(k.iter().zip(s).map(|(a, b)| *a as f64 * *b as f64).sum::<f64>() as f32);
                self.done += 1;
            }
            at += old;
        }
        self.p.drain(..at);
    }

    pub fn push(&mut self, x: &[f32]) -> Vec<f32> {
        if self.r.old == self.r.new {
            self.n += x.len();
            return x.to_vec();
        }
        if x.is_empty() {
            return vec![];
        }
        if self.n == 0 {
            self.p.extend(std::iter::repeat_n(x[0], self.r.width));
        }
        self.n += x.len();
        self.p.extend_from_slice(x);
        let mut y = Vec::new();
        // a frame inside the signal never reaches apply's cap (floor(new * n / old)), whatever comes after
        self.frames(&mut y, usize::MAX);
        y
    }

    pub fn finish(mut self) -> Vec<f32> {
        if self.r.old == self.r.new || self.n == 0 {
            return vec![];
        }
        let last = *self.p.last().expect("a sample");
        self.p.extend(std::iter::repeat_n(last, self.r.width + self.r.old));
        let mut y = Vec::new();
        let cap = self.r.out_len(self.n);
        self.frames(&mut y, cap);
        debug_assert_eq!(self.done, cap);
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_and_dc() {
        let r = ResampleFrac::new(48000, 44100);
        assert_eq!((r.old, r.new, r.width), (160, 147, 28));
        for n in [1usize, 159, 160, 48000 * 2 + 13] {
            let y = r.apply(&vec![0.25; n]);
            assert_eq!(y.len(), n * 147 / 160);
            assert!(y.iter().all(|v| (v - 0.25).abs() < 1e-6), "a constant stays constant");
        }
        assert_eq!(ResampleFrac::new(44100, 44100).apply(&[1.0, 2.0]), vec![1.0, 2.0]);
    }

    #[test]
    fn streamed_as_whole() {
        let x: Vec<f32> = (0..20000).map(|i| ((i as f32) * 0.013).sin() * 0.7 + ((i * 7919 % 101) as f32 / 101.0 - 0.5) * 0.1).collect();
        for (a, b) in [(44100, 48000), (48000, 44100), (44100, 44100), (32000, 44100)] {
            let r = ResampleFrac::new(a, b);
            for n in [1usize, 7, 300, 20000] {
                let whole = r.apply(&x[..n]);
                for block in [1usize, 13, 160, 4096] {
                    let mut s = r.stream();
                    let mut y = Vec::new();
                    for c in x[..n].chunks(block) {
                        y.extend(s.push(c));
                    }
                    y.extend(s.finish());
                    assert_eq!(y, whole, "{a} -> {b}, {n} samples in blocks of {block}");
                }
            }
        }
    }
}
