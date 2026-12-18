//! SubRoformer's front end (MSST models/sub_roformer: SBRoformer.separate with dsp_backend dsp3, analysis_type stft,
//! mask_mode features), in f64. One chunk, per channel:
//! - analysis (dsp3 SubbandFilter.analysis): zeros up to a multiple of `factor`; the analytic signal (fft, bins
//!   1..L/2-1 doubled, L/2+1.. zeroed, ifft); per band, polyphase_fftconvolve with its 48000-tap filter and stride
//!   `factor` (the band decimated), then shift_frequency by minus its centre (fixed-point phase, below)
//! - a 32-point torch.stft on each complex band (periodic Hann, centred, reflect-padded, normalized, two-sided): the
//!   network's features, (channel, bin, re/im) x frames x bands
//! - per stem: the features times the network's complex mask, torch.istft back to each band, then synthesis
//!   (SubbandFilter.synthesis): each band times `factor` through polyphase_fftupsample with the upsample filter,
//!   shift_frequency by plus its centre at the full rate, summed over the bands, the real part, cut to the chunk
//!
//! shift_frequency (dsp3 utils): a band centre f becomes a 32-bit phase step per sample,
//! sign(f) * floor((round(|f| 2^32) + sr / 2) / sr), and sample n's phase is (step * n) mod 2^32 as a signed word,
//! times 2 pi / 2^32. Words add exactly, so the oscillator splits exactly: osc(a + b) = osc(a) osc(b).
//!
//! The same sums as PyTorch's, in another order, so a chunk costs far less:
//! - analysis: the filters' polyphase spectra (bands x factor of them) are computed once; PyTorch redoes them per call
//! - synthesis: PyTorch runs `factor` inverse FFTs per band. Here the upsampling filter's polyphase part t2 and the
//!   modulation are folded into one spectrum per band and phase, G[k][t2][j] = factor * up[j factor + t2] *
//!   osc_k(j factor + t2 - up_len / 2), and each band is first turned by osc_k(m factor): output sample
//!   n = t1 factor + t2 - up_len / 2 is then Re(sum over k of (band_k turned) conv G[k][t2])[t1], one inverse FFT per
//!   phase for all the bands (the oscillator split above, nothing approximated)
//! - FFT lengths are rustfft's fast sizes at or above the full convolution's length (PyTorch: exactly that length);
//!   the linear convolution is the same
//!
//! The two filter tables are kept as float32 complex (PyTorch's are complex64): about 257 MB for SubRoformer.

use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use realfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

type C = Complex<f64>;
type Tab = Complex<f32>;
const ZERO: C = C { re: 0.0, im: 0.0 };

/// The smallest 2^a 3^b 5^c at or above n (rustfft's fast lengths).
fn nice(n: usize) -> usize {
    (n.max(1)..)
        .find(|&m| {
            let mut m = m;
            for p in [2, 3, 5] {
                while m % p == 0 {
                    m /= p;
                }
            }
            m == 1
        })
        .unwrap()
}

/// `f(0), …, f(n - 1)` on up to all cores, in order.
pub(crate) fn par<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |c| c.get()).min(n);
    if threads <= 1 {
        return (0..n).map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let got: Vec<(usize, T)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut v = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= n {
                            return v;
                        }
                        v.push((i, f(i)));
                    }
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().expect("a front-end thread")).collect()
    });
    let mut out: Vec<Option<T>> = (0..n).map(|_| None).collect();
    for (i, v) in got {
        out[i] = Some(v);
    }
    out.into_iter().map(|v| v.expect("every job")).collect()
}

/// dsp3's _phase_steps for one band centre (float32, as the checkpoint holds it), as a 32-bit word.
pub fn phase_step(f: f32, sr: u32) -> u32 {
    // |f| * 2^32 is exact in float32; torch.round is half to even
    let scaled = (f.abs() as f64 * 4294967296.0).round_ties_even() as i64;
    let steps = (scaled + sr as i64 / 2).div_euclid(sr as i64) * (f.signum() as i64) * (f != 0.0) as i64;
    steps as u32 // two's complement: wrapped to 32 bits
}

/// exp(i 2 pi word / 2^32), word = step * n mod 2^32, signed.
fn osc(step: u32, n: i64) -> C {
    let word = step.wrapping_mul(n as u32) as i32;
    let (s, c) = (word as f64 * (2.0 * PI / 4294967296.0)).sin_cos();
    C::new(c, s)
}

pub struct Subband {
    pub factor: usize,
    pub bands: usize,
    /// Samples per chunk
    pub len: usize,
    /// Samples per band (len / factor, rounded up)
    pub t: usize,
    pub n_fft: usize,
    pub hop: usize,
    /// STFT frames per band
    pub frames: usize,
    /// Polyphase lengths: bandpass_len / factor, upsample_len / factor
    n1: usize,
    nu: usize,
    /// upsample_len / 2: where polyphase_fftupsample's output starts
    s_up: usize,
    m1: usize,
    m2: usize,
    /// [band][phase][m1]: the flipped polyphase filters' spectra
    h: Vec<Tab>,
    /// [band][phase][m2]: see the module's comment
    g: Vec<Tab>,
    /// [band][sample]: osc(-centre) at the band rate (analysis), osc(+centre) (synthesis's turn)
    demod: Vec<C>,
    turn: Vec<C>,
    win: Vec<f64>,
    /// The summed squared window over the padded band
    env: Vec<f64>,
    big_f: Arc<dyn Fft<f64>>,
    big_i: Arc<dyn Fft<f64>>,
    f1: Arc<dyn Fft<f64>>,
    i1: Arc<dyn Fft<f64>>,
    f2: Arc<dyn Fft<f64>>,
    i2: Arc<dyn Fft<f64>>,
    sf: Arc<dyn Fft<f64>>,
    si: Arc<dyn Fft<f64>>,
}

fn run_fft(f: &Arc<dyn Fft<f64>>, buf: &mut [C], scratch: &mut Vec<C>) {
    scratch.resize(f.get_inplace_scratch_len(), ZERO);
    f.process_with_scratch(buf, scratch);
}

pub struct Filters<'a> {
    /// [band][bandpass_len]
    pub bandpass: &'a [f32],
    pub upsample: &'a [f32],
    /// Hz
    pub centres: &'a [f32],
}

impl Subband {
    #[allow(clippy::too_many_arguments)]
    pub fn new(fl: &Filters, factor: usize, sr: u32, len: usize, n_fft: usize, hop: usize) -> Result<Subband, String> {
        let bands = fl.centres.len();
        let (blen, ulen) = (fl.bandpass.len() / bands.max(1), fl.upsample.len());
        let t = len.div_ceil(factor);
        if bands == 0 || fl.bandpass.len() != bands * blen || blen % factor != 0 || (blen / factor) % 2 != 0 || ulen % factor != 0 || ulen < 2 * factor {
            return Err(format!(
                "subband filters: {bands} bands of {blen} taps and an upsample filter of {ulen} don't fit a factor of {factor}"
            ));
        }
        if n_fft % 2 != 0 || t <= n_fft / 2 || hop == 0 {
            return Err(format!("subband STFT: n_fft {n_fft}, hop {hop} on bands of {t} samples"));
        }
        let (n1, nu) = (blen / factor, ulen / factor);
        let (m1, m2) = (nice(t + n1 - 1), nice(t + nu - 1));
        let mut planner = FftPlanner::<f64>::new();
        let (f1, i1) = (planner.plan_fft_forward(m1), planner.plan_fft_inverse(m1));
        let (f2, i2) = (planner.plan_fft_forward(m2), planner.plan_fft_inverse(m2));
        let steps: Vec<u32> = fl.centres.iter().map(|f| phase_step(*f, sr)).collect();
        let fk = factor as f64;
        // the tables, a band per job
        let h: Vec<Tab> = par(bands, |k| {
            let mut out = Vec::with_capacity(factor * m1);
            let (mut buf, mut scratch) = (vec![ZERO; m1], vec![]);
            let w = &fl.bandpass[k * blen..(k + 1) * blen];
            for i in 0..factor {
                buf.fill(ZERO);
                for (n, b) in buf.iter_mut().take(n1).enumerate() {
                    b.re = w[(n1 - 1 - n) * factor + i] as f64;
                }
                run_fft(&f1, &mut buf, &mut scratch);
                out.extend(buf.iter().map(|z| Tab::new(z.re as f32, z.im as f32)));
            }
            out
        })
        .concat();
        let s_up = ulen / 2;
        let g: Vec<Tab> = par(bands, |k| {
            let mut out = Vec::with_capacity(factor * m2);
            let (mut buf, mut scratch) = (vec![ZERO; m2], vec![]);
            for t2 in 0..factor {
                buf.fill(ZERO);
                for (j, b) in buf.iter_mut().take(nu).enumerate() {
                    let n = (j * factor + t2) as i64 - s_up as i64;
                    *b = osc(steps[k], n) * (fk * fl.upsample[j * factor + t2] as f64);
                }
                run_fft(&f2, &mut buf, &mut scratch);
                out.extend(buf.iter().map(|z| Tab::new(z.re as f32, z.im as f32)));
            }
            out
        })
        .concat();
        let mut demod = Vec::with_capacity(bands * t);
        let mut turn = Vec::with_capacity(bands * t);
        for &st in &steps {
            for m in 0..t as i64 {
                // shift_frequency(-f): the step of -f is minus f's
                demod.push(osc(st.wrapping_neg(), m * factor as i64));
                turn.push(osc(st, m * factor as i64));
            }
        }
        // torch.hann_window(n_fft) (periodic), float32
        let win: Vec<f64> = (0..n_fft).map(|n| (0.5 - 0.5 * (2.0 * PI * n as f64 / n_fft as f64).cos()) as f32 as f64).collect();
        let frames = t / hop + 1;
        let mut env = vec![0f64; (frames - 1) * hop + n_fft];
        for fr in 0..frames {
            for (n, w) in win.iter().enumerate() {
                env[fr * hop + n] += w * w;
            }
        }
        let lp = t * factor;
        Ok(Subband {
            factor,
            bands,
            len,
            t,
            n_fft,
            hop,
            frames,
            n1,
            nu,
            s_up,
            m1,
            m2,
            h,
            g,
            demod,
            turn,
            win,
            env,
            big_f: planner.plan_fft_forward(lp),
            big_i: planner.plan_fft_inverse(lp),
            f1,
            i1,
            f2,
            i2,
            sf: planner.plan_fft_forward(n_fft),
            si: planner.plan_fft_inverse(n_fft),
        })
    }

    /// The network's feature channels: 2 audio channels x n_fft bins x (re, im).
    pub fn features(&self) -> usize {
        2 * self.n_fft * 2
    }

    /// The analysis of both channels: [channel][band][sample at the band rate].
    pub fn analysis(&self, x: &[Vec<f32>; 2]) -> [Vec<C>; 2] {
        let (fac, t, m1) = (self.factor, self.t, self.m1);
        let lp = t * fac;
        // per channel: the analytic signal's polyphase spectra [phase][m1]
        let xs: Vec<Vec<C>> = par(2, |c| {
            let mut a: Vec<C> = (0..lp).map(|i| C::new(x[c].get(i).map_or(0.0, |v| *v as f64), 0.0)).collect();
            let mut scratch = vec![];
            run_fft(&self.big_f, &mut a, &mut scratch);
            let half = lp / 2;
            for v in &mut a[1..half] {
                *v *= 2.0;
            }
            for v in &mut a[half + 1..] {
                *v = ZERO;
            }
            run_fft(&self.big_i, &mut a, &mut scratch);
            let scale = 1.0 / lp as f64;
            let mut xs = vec![ZERO; fac * m1];
            for i in 0..fac {
                let row = &mut xs[i * m1..(i + 1) * m1];
                for (tt, r) in row.iter_mut().take(t).enumerate() {
                    *r = a[tt * fac + i] * scale;
                }
                run_fft(&self.f1, row, &mut scratch);
            }
            xs
        });
        // per channel and block of bands
        const BLOCK: usize = 8;
        let blocks = self.bands.div_ceil(BLOCK);
        let parts = par(2 * blocks, |j| {
            let (c, b) = (j / blocks, j % blocks);
            let (mut y, mut scratch) = (vec![ZERO; m1], vec![]);
            let mut out = Vec::with_capacity(BLOCK * t);
            let start = self.n1 / 2 - 1;
            let inv = 1.0 / m1 as f64;
            for k in b * BLOCK..((b + 1) * BLOCK).min(self.bands) {
                y.fill(ZERO);
                for i in 0..fac {
                    let hr = &self.h[(k * fac + i) * m1..(k * fac + i + 1) * m1];
                    let xr = &xs[c][i * m1..(i + 1) * m1];
                    for ((yv, xv), hv) in y.iter_mut().zip(xr).zip(hr) {
                        *yv += xv * C::new(hv.re as f64, hv.im as f64);
                    }
                }
                run_fft(&self.i1, &mut y, &mut scratch);
                let d = &self.demod[k * t..(k + 1) * t];
                out.extend(y[start..start + t].iter().zip(d).map(|(v, d)| v * inv * d));
            }
            out
        });
        let mut it = parts.into_iter();
        std::array::from_fn(|_| it.by_ref().take(blocks).flatten().collect())
    }

    /// torch.stft of one band: [frame][bin].
    pub fn stft(&self, z: &[C], scratch: &mut Vec<C>) -> Vec<C> {
        let (t, nf, pad) = (self.t, self.n_fft, self.n_fft / 2);
        let at = |p: usize| -> C {
            // reflect: x[-j] = x[j], x[t - 1 + j] = x[t - 1 - j]
            let i = p as i64 - pad as i64;
            let i = if i < 0 { -i } else if i >= t as i64 { 2 * (t as i64 - 1) - i } else { i };
            z[i as usize]
        };
        let norm = 1.0 / (nf as f64).sqrt();
        let mut out = vec![ZERO; self.frames * nf];
        for fr in 0..self.frames {
            let buf = &mut out[fr * nf..(fr + 1) * nf];
            for (n, b) in buf.iter_mut().enumerate() {
                *b = at(fr * self.hop + n) * self.win[n];
            }
            run_fft(&self.sf, buf, scratch);
            buf.iter_mut().for_each(|v| *v *= norm);
        }
        out
    }

    /// torch.istft of one band's [frame][bin] spectrum (normalized, centred, length = the band's): `t` samples.
    pub fn istft(&self, spec: &mut [C], scratch: &mut Vec<C>) -> Vec<C> {
        let (nf, pad) = (self.n_fft, self.n_fft / 2);
        // normalized: times sqrt(n_fft), and the inverse FFT's 1 / n_fft
        let scale = 1.0 / (nf as f64).sqrt();
        let mut y = vec![ZERO; self.env.len()];
        for fr in 0..self.frames {
            let buf = &mut spec[fr * nf..(fr + 1) * nf];
            run_fft(&self.si, buf, scratch);
            for (n, v) in buf.iter().enumerate() {
                y[fr * self.hop + n] += v * (scale * self.win[n]);
            }
        }
        (0..self.t).map(|i| y[pad + i] / self.env[pad + i]).collect()
    }

    /// Synthesis of one channel from its bands [band][sample at the band rate]: `len` samples.
    pub fn synthesis(&self, b: &[C]) -> Vec<f32> {
        let (fac, t, m2) = (self.factor, self.t, self.m2);
        assert_eq!(b.len(), self.bands * t);
        let mut scratch = vec![];
        let mut bt = vec![ZERO; self.bands * m2];
        for k in 0..self.bands {
            let row = &mut bt[k * m2..(k + 1) * m2];
            for ((r, v), o) in row.iter_mut().zip(&b[k * t..(k + 1) * t]).zip(&self.turn[k * t..(k + 1) * t]) {
                *r = v * o;
            }
            run_fft(&self.f2, row, &mut scratch);
        }
        let mut out = vec![0f32; self.len];
        let mut r = vec![ZERO; m2];
        let inv = 1.0 / m2 as f64;
        for t2 in 0..fac {
            r.fill(ZERO);
            for k in 0..self.bands {
                let gr = &self.g[(k * fac + t2) * m2..(k * fac + t2 + 1) * m2];
                for ((rv, bv), gv) in r.iter_mut().zip(&bt[k * m2..(k + 1) * m2]).zip(gr) {
                    *rv += bv * C::new(gv.re as f64, gv.im as f64);
                }
            }
            run_fft(&self.i2, &mut r, &mut scratch);
            for (t1, v) in r.iter().enumerate() {
                let n = t1 * fac + t2;
                if n < self.s_up {
                    continue;
                }
                match out.get_mut(n - self.s_up) {
                    Some(o) => *o = (v.re * inv) as f32,
                    None => break,
                }
            }
        }
        debug_assert!(self.nu >= 2);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PyTorch's way, step by step and slowly: polyphase_fftconvolve, polyphase_fftupsample and shift_frequency as
    /// plain sums, on a small bank.
    struct Slow<'a> {
        fl: &'a Filters<'a>,
        factor: usize,
        sr: u32,
    }

    impl Slow<'_> {
        fn shift(&self, x: &[C], f: f32, stride: i64) -> Vec<C> {
            let st = phase_step(f, self.sr);
            x.iter().enumerate().map(|(n, v)| v * osc(st, n as i64 * stride)).collect()
        }

        fn analysis(&self, x: &[f32]) -> Vec<Vec<C>> {
            let fac = self.factor;
            let l = x.len().div_ceil(fac) * fac;
            // analytic signal by a slow DFT
            let xs: Vec<C> = (0..l).map(|i| C::new(x.get(i).map_or(0.0, |v| *v as f64), 0.0)).collect();
            let dft = |v: &[C], sign: f64| -> Vec<C> {
                (0..l).map(|k| v.iter().enumerate().map(|(n, a)| a * C::from_polar(1.0, sign * 2.0 * PI * (k * n % l) as f64 / l as f64)).sum()).collect()
            };
            let mut sp = dft(&xs, -1.0);
            for (k, v) in sp.iter_mut().enumerate() {
                if k >= 1 && k < l / 2 {
                    *v *= 2.0;
                } else if k > l / 2 {
                    *v = ZERO;
                }
            }
            let a: Vec<C> = dft(&sp, 1.0).into_iter().map(|v| v / l as f64).collect();
            let blen = self.fl.bandpass.len() / self.fl.centres.len();
            let (t, n1) = (l / fac, blen / fac);
            (0..self.fl.centres.len())
                .map(|k| {
                    let w = &self.fl.bandpass[k * blen..(k + 1) * blen];
                    // full conv of each phase with its flipped filter phase, summed, cut from n1 / 2 - 1
                    let y: Vec<C> = (0..t)
                        .map(|tt| {
                            let o = tt + n1 / 2 - 1;
                            let mut s = ZERO;
                            for i in 0..fac {
                                for m in 0..t {
                                    if o >= m && o - m < n1 {
                                        s += a[m * fac + i] * w[(n1 - 1 - (o - m)) * fac + i] as f64;
                                    }
                                }
                            }
                            s
                        })
                        .collect();
                    self.shift(&y, -self.fl.centres[k], fac as i64)
                })
                .collect()
        }

        fn synthesis(&self, b: &[Vec<C>], len: usize) -> Vec<f32> {
            let fac = self.factor;
            let up = self.fl.upsample;
            let (t, nu) = (b[0].len(), up.len() / fac);
            let mut out = vec![ZERO; t * fac];
            for (k, bk) in b.iter().enumerate() {
                // conv of band * factor with each phase of up, interleaved, cut from up.len() / 2
                let full: Vec<C> = (0..(t + nu - 1) * fac)
                    .map(|n| {
                        let (t1, t2) = (n / fac, n % fac);
                        (0..t).filter(|m| t1 >= *m && t1 - m < nu).map(|m| bk[m] * fac as f64 * up[(t1 - m) * fac + t2] as f64).sum()
                    })
                    .collect();
                let y = self.shift(&full[up.len() / 2..up.len() / 2 + t * fac], self.fl.centres[k], 1);
                out.iter_mut().zip(y).for_each(|(o, v)| *o += v);
            }
            out[..len].iter().map(|v| v.re as f32).collect()
        }
    }

    fn noise(n: usize, seed: u64) -> Vec<f32> {
        let mut s = seed;
        (0..n)
            .map(|_| {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (s >> 40) as f32 / (1u64 << 24) as f32 - 0.5
            })
            .collect()
    }

    #[test]
    fn as_pytorch_does_it() {
        let (fac, sr, bands) = (4usize, 1000u32, 3usize);
        let mut bandpass = noise(bands * 24, 1);
        for k in 0..bands {
            bandpass[k * 24] = 0.0; // dsp3's filters start with a zero tap
        }
        let upsample = noise(16, 2);
        let centres = [60.0f32, -137.25, 333.3];
        let fl = Filters { bandpass: &bandpass, upsample: &upsample, centres: &centres };
        let slow = Slow { fl: &fl, factor: fac, sr };
        for len in [96usize, 101] {
            let s = Subband::new(&fl, fac, sr, len, 8, 2).unwrap();
            let x = [noise(len, 3), noise(len, 4)];
            let got = s.analysis(&x);
            for c in 0..2 {
                let want = slow.analysis(&x[c]);
                for k in 0..bands {
                    for i in 0..s.t {
                        let (a, b) = (got[c][k * s.t + i], want[k][i]);
                        // the filter tables are float32: ~1e-7 of the values
                        assert!((a - b).norm() < 1e-6, "analysis len {len} ch {c} band {k} at {i}: {a} vs {b}");
                    }
                }
            }
            let bandsig: Vec<Vec<C>> = (0..bands).map(|k| noise(2 * s.t, 10 + k as u64).chunks(2).map(|p| C::new(p[0] as f64, p[1] as f64)).collect()).collect();
            let got = s.synthesis(&bandsig.concat());
            let want = slow.synthesis(&bandsig, len);
            for (i, (a, b)) in got.iter().zip(&want).enumerate() {
                assert!((a - b).abs() < 1e-5, "synthesis len {len} at {i}: {a} vs {b}");
            }
        }
    }

    #[test]
    fn stft_round_trip_and_scale() {
        let fl = Filters { bandpass: &[0.0; 8], upsample: &[0.0; 8], centres: &[1.0] };
        let s = Subband::new(&fl, 4, 100, 400, 32, 8).unwrap();
        assert_eq!((s.t, s.frames), (100, 13));
        let z: Vec<C> = noise(200, 5).chunks(2).map(|p| C::new(p[0] as f64, p[1] as f64)).collect();
        let mut scratch = vec![];
        let mut sp = s.stft(&z, &mut scratch);
        // normalized: a frame of the middle has the energy of its windowed samples (Parseval with 1 / sqrt(n_fft))
        let e: f64 = sp[5 * 32..6 * 32].iter().map(|v| v.norm_sqr()).sum();
        let w: f64 = (0..32).map(|n| (z[5 * 8 + n - 16] * s.win[n]).norm_sqr()).sum();
        assert!((e - w).abs() < 1e-9 * w);
        let back = s.istft(&mut sp, &mut scratch);
        for (a, b) in z.iter().zip(&back) {
            assert!((a - b).norm() < 1e-12);
        }
    }

    #[test]
    fn phase_steps_as_dsp3() {
        // round(f 2^32) + sr / 2, floor-divided by sr, with f's sign
        assert_eq!(phase_step(1000.0, 48000), ((1000u64 << 32) + 24000).div_euclid(48000) as u32);
        assert_eq!(phase_step(-1000.0, 48000), phase_step(1000.0, 48000).wrapping_neg());
        assert_eq!(phase_step(0.0, 48000), 0);
        // past half the rate the step wraps to a negative word
        assert_eq!(phase_step(36000.0, 48000) as i32, -(1i32 << 30));
        assert_eq!(nice(2399), 2400);
        assert_eq!(nice(1799), 1800);
    }
}
