//! A recording's highest peak, and where it clips (distorts): the signal cut off flat at full level.

/// Full level: 16-bit's highest value is 32767/32768. A float file can go over it, and clips when it's played.
const RAIL: f32 = 0.99995;
/// Samples in a row at full level, at 44.1 kHz, that count as clipping.
const IN_A_ROW: f64 = 4.0;
/// ... when it got there, or left, by at least this much from one sample to the next: a clean deep bass note that just
/// touches full level curves over it (40 Hz: 4 samples there, its neighbours 3 steps of 16 bits below), a cut-off one
/// has an edge.
const EDGE: f32 = 8.0 / 32768.0;
/// Clipping less than this many seconds apart is one place.
const APART: f64 = 30.0;

/// One place it clips: from and to (seconds), and how long the signal was cut off there in all.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub start: f64,
    pub end: f64,
    pub cut_ms: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Peaks {
    /// dB below full level (over 0 in a float file); None for silence.
    pub db: Option<f64>,
    /// The true peak (ITU-R BS.1770: the wave between the samples too, at 4 times the rate), in dB; at least `db`.
    pub true_db: Option<f64>,
    /// Where `db` is, in seconds.
    pub at: f64,
    pub clipping: Vec<Place>,
    /// The share of its seconds (0-1) that reach full level. A limiter holds a loud set's peaks there without cutting them off, so
    /// this tells sets apart that all peak at 0 dB.
    pub at_limit: f64,
}

/// `stereo`: interleaved left, right, as the file has them.
pub fn peaks(stereo: &[f32], sr: f64) -> Peaks {
    let need = (IN_A_ROW * sr / 44100.0).round().max(IN_A_ROW) as usize;
    let (mut top, mut at, mut run) = (0f32, 0usize, 0usize);
    let (mut last, mut before) = (0f32, 0f32); // the sample before this one, and before the run
    let (second, mut hot, mut seconds) = (sr as usize, None, 0usize); // hot: the last second that reached it
    let mut clipping: Vec<Place> = vec![];
    let mut ended = |i: usize, run: usize, before: f32, after: f32| {
        if run < need || 1.0 - before.min(after) < EDGE {
            return;
        }
        let (start, end, cut_ms) = ((i - run) as f64 / sr, i as f64 / sr, run as f64 / sr * 1000.0);
        match clipping.last_mut() {
            Some(p) if start - p.end < APART => {
                p.end = end;
                p.cut_ms += cut_ms;
            }
            _ => clipping.push(Place { start, end, cut_ms }),
        }
    };
    let n = stereo.len() / 2;
    for (i, lr) in stereo.chunks_exact(2).enumerate() {
        let a = lr[0].abs().max(lr[1].abs()); // max() passes a NaN by
        if a > top && a.is_finite() {
            (top, at) = (a, i);
        }
        if a >= RAIL {
            if hot != Some(i / second) {
                hot = Some(i / second);
                seconds += 1;
            }
            if run == 0 {
                before = last;
            }
            run += 1;
        } else if run > 0 {
            ended(i, run, before, a);
            run = 0;
        }
        last = a;
    }
    ended(n, run, before, 0.0);
    let db = |x: f32| (x > 0.0).then(|| 20.0 * (x as f64).log10());
    Peaks { db: db(top), true_db: db(true_peak(stereo, top)), at: at as f64 / sr, clipping,
            at_limit: if n == 0 { 0.0 } else { seconds as f64 / n.div_ceil(second) as f64 } }
}

/// The integrated loudness (ITU-R BS.1770-4), in LUFS; None for silence. In doubles: the analysis' own (dsp::loudness, Essentia's, in
/// floats) came out 0.1 too loud on a transcoded set that FFmpeg's ebur128 and this read as -14.0.
pub fn lufs(stereo: &[f32], sr: f64) -> Option<f64> {
    use std::f64::consts::PI;
    // the K-weighting: a shelf that lifts the highs, then a high-pass; [b0, b1, b2, a1, a2]
    let shelf = {
        let (k, q, vh) = ((PI * 1681.974450955533 / sr).tan(), 0.7071752369554196, 10f64.powf(3.999843853973347 / 20.0));
        let (vb, a0) = (vh.powf(0.4996667741545416), 1.0 + k / q + k * k);
        [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]
    };
    let high = {
        let (k, q) = ((PI * 38.13547087602444 / sr).tan(), 0.5003270373238773);
        let a0 = 1.0 + k / q + k * k;
        [1.0, -2.0, 1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]
    };
    let run = |c: &[f64; 5], z: &mut [f64; 2], x: f64| {
        let y = c[0] * x + z[0];
        *z = [c[1] * x - c[3] * y + z[1], c[2] * x - c[4] * y];
        y
    };
    // the power of each tenth of a second, then of each 0.4 s, one every tenth
    let hop = (sr / 10.0).round() as usize;
    if hop == 0 {
        return None;
    }
    let (mut s, mut h) = ([[0f64; 2]; 2], [[0f64; 2]; 2]);
    let mut tenths = vec![];
    for part in stereo.chunks_exact(2 * hop) {
        let mut sum = 0.0;
        for lr in part.chunks_exact(2) {
            for c in 0..2 {
                let x = if lr[c].is_finite() { lr[c] as f64 } else { 0.0 };
                let y = run(&high, &mut h[c], run(&shelf, &mut s[c], x));
                sum += y * y;
            }
        }
        tenths.push(sum / hop as f64);
    }
    let blocks: Vec<f64> = tenths.windows(4).map(|w| w.iter().sum::<f64>() / 4.0).collect();
    let mean = |over: f64| {
        let l: Vec<f64> = blocks.iter().copied().filter(|p| *p > over).collect();
        (!l.is_empty()).then(|| l.iter().sum::<f64>() / l.len() as f64)
    };
    let quiet = 10f64.powf((-70.0 + 0.691) / 10.0);
    Some(10.0 * mean((mean(quiet)? / 10.0).max(quiet))?.log10() - 0.691)
}

/// Samples on each side that make a value between two of them.
const SIDE: usize = 16;

/// The weights of the samples around i (i - SIDE + 1 ..= i + SIDE) for the wave at i + 1/4, i + 2/4 and i + 3/4: a sinc under a
/// Kaiser window.
fn weights() -> [[f32; 2 * SIDE]; 3] {
    const BETA: f64 = 8.0;
    let bessel = |x: f64| {
        let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
        while term > 1e-12 * sum {
            term *= (x / 2.0 / k).powi(2);
            sum += term;
            k += 1.0;
        }
        sum
    };
    std::array::from_fn(|p| {
        let f = (p + 1) as f64 / 4.0;
        let w: [f64; 2 * SIDE] = std::array::from_fn(|k| {
            let d = f - (k as f64 - (SIDE as f64 - 1.0));
            let a = std::f64::consts::PI * d;
            a.sin() / a * bessel(BETA * (1.0 - (d / SIDE as f64).powi(2)).max(0.0).sqrt())
        });
        let sum: f64 = w.iter().sum();
        w.map(|x| (x / sum) as f32)
    })
}

/// The highest value between the samples, or `top`, the highest sample. Only looked for beside samples of half that or more: more
/// than 6 dB between two samples isn't music.
fn true_peak(stereo: &[f32], top: f32) -> f32 {
    let (w, n) = (weights(), stereo.len() / 2);
    let mut best = top;
    for c in 0..2 {
        for i in 0..n.saturating_sub(1) {
            if stereo[2 * i + c].abs().max(stereo[2 * i + 2 + c].abs()) < top * 0.5 {
                continue;
            }
            let mut x = [0f32; 2 * SIDE];
            for (k, v) in x.iter_mut().enumerate() {
                if let Some(j) = (i + k + 1).checked_sub(SIDE).filter(|j| *j < n) {
                    *v = stereo[2 * j + c];
                }
            }
            for h in &w {
                let y = h.iter().zip(&x).map(|(a, b)| a * b).sum::<f32>().abs();
                if y > best && y.is_finite() {
                    best = y;
                }
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 44100.0;

    fn tone(seconds: f64, hz: f64, gain: f64) -> Vec<f32> {
        (0..(seconds * SR) as usize).flat_map(|i| {
            let x = (gain * (i as f64 / SR * hz * std::f64::consts::TAU).sin()).clamp(-1.0, 32767.0 / 32768.0);
            let x = ((x * 32768.0).round().min(32767.0) / 32768.0) as f32; // 16-bit
            [x, x * 0.5]
        }).collect()
    }

    #[test]
    fn a_clean_tone_at_full_level_does_not_clip() {
        for hz in [25.0, 30.0, 40.0, 50.0, 60.0, 1000.0] {
            let p = peaks(&tone(2.0, hz, 1.0), SR);
            assert!(p.db.unwrap().abs() < 0.01 && p.clipping.is_empty(), "{hz} Hz: {p:?}");
        }
        assert!((peaks(&tone(1.0, 1000.0, 0.5), SR).db.unwrap() + 6.02).abs() < 0.02);
    }

    #[test]
    fn a_tone_turned_up_too_far_clips() {
        assert_eq!(peaks(&tone(2.0, 40.0, 1.01), SR).clipping.len(), 1, "0.1 dB too far");
        let p = peaks(&tone(2.0, 50.0, 1.2), SR);
        assert_eq!(p.clipping.len(), 1, "{p:?}");
        let c = &p.clipping[0];
        assert!(c.start < 0.02 && c.end > 1.97 && c.cut_ms > 500.0, "{c:?}");
    }

    #[test]
    fn places_far_apart_are_listed_apart_and_one_at_the_very_end_counts() {
        let mut x = vec![0.1f32; 2 * (100.0 * SR) as usize];
        for at in [10.0, 20.0, 80.0] {
            let i = (at * SR) as usize;
            x[2 * i..2 * i + 20].fill(1.0);
        }
        let n = x.len();
        x[n - 10..].fill(-1.0); // the last 5 samples of both channels
        let p = peaks(&x, SR);
        assert_eq!(p.clipping.iter().map(|c| (c.start.round(), c.end.round())).collect::<Vec<_>>(), [(10.0, 20.0), (80.0, 100.0)]);
        assert_eq!((p.db, p.at), (Some(0.0), 10.0));
    }

    #[test]
    fn a_few_samples_in_a_row_or_one_channel_alone() {
        let mut x = vec![0.1f32; 88200];
        x[1000..1006].fill(1.0); // 3 samples: not clipping
        assert!(peaks(&x, SR).clipping.is_empty());
        for i in 0..4 {
            x[20001 + 2 * i] = 1.3; // 4, on the right, in a float file
        }
        let p = peaks(&x, SR);
        assert!(p.clipping.len() == 1 && p.db.unwrap() > 2.2, "{p:?}");
        assert!(peaks(&x, 2.0 * SR).clipping.is_empty(), "at 88.2 kHz 4 samples are half as long");
    }

    #[test]
    fn the_wave_between_the_samples() {
        // a tone at a quarter of the rate, its samples 45 degrees off its tops: 3 dB lower than it really is
        let t = |hz: f64, gain: f64, off: f64| (0..44100).flat_map(|i| {
            let x = (gain * (i as f64 / SR * hz * std::f64::consts::TAU + off).sin()) as f32;
            [x * 0.2, x]
        }).collect::<Vec<f32>>();
        // (its abrupt start and end ring a little over it: faded in and out here)
        let faded = |mut x: Vec<f32>| {
            let n = x.len() / 2;
            for i in 0..n {
                let g = (i.min(n - 1 - i) as f32 / 4410.0).min(1.0);
                x[2 * i] *= g;
                x[2 * i + 1] *= g;
            }
            x
        };
        let p = peaks(&faded(t(SR / 4.0, 1.0, std::f64::consts::FRAC_PI_4)), SR);
        assert!((p.db.unwrap() + 3.01).abs() < 0.01 && p.true_db.unwrap().abs() < 0.02, "{p:?}");
        for hz in [50.0, 997.0, 5000.0, 15000.0] {
            let p = peaks(&faded(t(hz, 0.5, 0.3)), SR);
            assert!((p.true_db.unwrap() + 6.02).abs() < 0.15 && p.true_db >= p.db, "{hz} Hz: {p:?}");
        }
    }

    #[test]
    fn the_loudness() {
        // EBU Tech 3341: a 1 kHz tone at -23 dBFS in both channels is -23 LUFS; its case 3's quieter start and end don't count
        for sr in [44100.0, 48000.0, 96000.0] {
            let t = |db: f64, seconds: f64| (0..(seconds * sr) as usize).flat_map(move |i| {
                let x = (10f64.powf(db / 20.0) * (i as f64 / sr * 1000.0 * std::f64::consts::TAU).sin()) as f32;
                [x, x]
            }).collect::<Vec<f32>>();
            assert!((lufs(&t(-23.0, 20.0), sr).unwrap() + 23.0).abs() < 0.05, "{sr}: {:?}", lufs(&t(-23.0, 20.0), sr));
            let x = [t(-36.0, 10.0), t(-23.0, 60.0), t(-36.0, 10.0)].concat();
            assert!((lufs(&x, sr).unwrap() + 23.0).abs() < 0.1);
        }
        assert_eq!((lufs(&[0.0; 200000], SR), lufs(&[], SR)), (None, None));
    }

    #[test]
    fn the_share_of_seconds_at_the_limit() {
        let mut x = vec![0.1f32; 2 * (10.0 * SR) as usize];
        for at in [0.5, 0.6, 3.1] {
            x[2 * (at * SR) as usize] = 32767.0 / 32768.0; // single samples, as a limiter leaves them
        }
        let p = peaks(&x, SR);
        assert_eq!((p.at_limit, p.clipping.len()), (0.2, 0));
        assert_eq!(peaks(&tone(2.0, 50.0, 0.9), SR).at_limit, 0.0);
    }

    #[test]
    fn silence_nothing_and_broken_samples() {
        assert_eq!(peaks(&[0.0; 100], SR).db, None);
        assert_eq!(peaks(&[], SR), Peaks { db: None, true_db: None, at: 0.0, clipping: vec![], at_limit: 0.0 });
        assert_eq!(peaks(&[f32::NAN, 0.5, 0.25, f32::NAN], SR).db.map(|x| x.round()), Some(-6.0));
    }
}
