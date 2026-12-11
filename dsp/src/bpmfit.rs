//! Our own step after Essentia's BPM (not a port): the tempo that fits the whole track best, near the one Essentia found.
//! Essentia's beat tracker is often 1-2 BPM off on tracks whose beat is steady throughout. This one doesn't use its
//! beats (docs/notes/bugs.md, `refine_bpm`: off-grid beats in breakdowns pulled a fit through them up to 5 BPM high),
//! but how strongly the track's onsets repeat at each tempo.

const RATE: f64 = 11025.0;
const HOP: usize = 64;
/// How far from the given BPM to look, and how finely.
const REACH: f64 = 2.6;
const STEP: f64 = 0.02;
const STEPS: usize = 260;
/// The beat and its halves and quarters.
const MULTIPLES: [f64; 3] = [1.0, 2.0, 4.0];
/// The best tempo's score has to be this many times the median one, or nothing stands out.
const CLEAR: f64 = 2.0;

/// A mono 44.1 kHz signal at 11025 Hz: a windowed-sinc low-pass at 5 kHz, every fourth sample. Not resample.rs's
/// sinc_medium: with that, fitting 509 tracks took 3:16 instead of 0:52, for the same BPMs (2026-12-10).
fn quarter(x: &[f32]) -> Vec<f32> {
    const HALF: usize = 48;
    const TAPS: usize = 2 * HALF;
    let pi = std::f64::consts::PI;
    let fir: Vec<f64> = (0..TAPS).map(|i| {
        let t = i as f64 - HALF as f64; // the first tap is 0 under the window: the rest is symmetric
        let sinc = if t == 0.0 { 1.0 } else { (2.0 * pi * 5000.0 / 44100.0 * t).sin() / (2.0 * pi * 5000.0 / 44100.0 * t) };
        sinc * (0.42 + 0.5 * (pi * t / HALF as f64).cos() + 0.08 * (2.0 * pi * t / HALF as f64).cos())
    }).collect();
    let gain: f64 = fir.iter().sum();
    let fir: Vec<f32> = fir.iter().map(|v| (v / gain) as f32).collect();
    let fir = fir.as_chunks::<8>().0;
    let mut padded = vec![0f32; HALF];
    padded.extend_from_slice(x);
    padded.resize(x.len() + TAPS, 0.0);
    (0..x.len().div_ceil(4)).map(|i| {
        let mut sum = [0f32; 8];
        for (a, b) in padded[4 * i..4 * i + TAPS].as_chunks::<8>().0.iter().zip(fir) {
            for k in 0..8 {
                sum[k] += a[k] * b[k];
            }
        }
        sum.iter().sum()
    }).collect()
}

/// The rises in loudness of a mono 44.1 kHz signal, one value per 64 samples at 11025 Hz, around their mean.
fn onsets(mono44: &[f32]) -> Option<Vec<f64>> {
    let level: Vec<f64> = quarter(mono44).as_chunks::<HOP>().0.iter()
        .map(|b| (100.0 * (b.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / HOP as f64).sqrt()).ln_1p()).collect();
    let mut rise: Vec<f64> = level.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect();
    if rise.is_empty() {
        return None;
    }
    let mean = rise.iter().sum::<f64>() / rise.len() as f64;
    rise.iter_mut().for_each(|v| *v -= mean);
    Some(rise)
}

/// |the sum of x[n] e^(-i w n)|, eight values at a time with a phasor each.
fn strength(x: &[f64], w: f64) -> f64 {
    const N: usize = 8;
    let mut c: [f64; N] = std::array::from_fn(|i| (w * i as f64).cos());
    let mut s: [f64; N] = std::array::from_fn(|i| (w * i as f64).sin());
    let (tc, ts) = ((w * N as f64).cos(), (w * N as f64).sin());
    let (mut re, mut im) = ([0f64; N], [0f64; N]);
    let (blocks, rest) = x.as_chunks::<N>();
    for b in blocks {
        for i in 0..N {
            re[i] += b[i] * c[i];
            im[i] += b[i] * s[i];
            (c[i], s[i]) = (c[i] * tc - s[i] * ts, s[i] * tc + c[i] * ts);
        }
    }
    for (i, v) in rest.iter().enumerate() {
        re[i] += v * c[i];
        im[i] += v * s[i];
    }
    re.iter().sum::<f64>().hypot(im.iter().sum())
}

/// The BPM within 2.6 of `bpm` at which the onsets of a whole track (mono, 44.1 kHz) repeat most strongly; None when none
/// stands out (a score under twice the median), as in a track without a steady beat, or a very short one.
pub fn refine(mono44: &[f32], bpm: f64) -> Option<f64> {
    if !(bpm.is_finite() && bpm > REACH) {
        return None;
    }
    let x = onsets(mono44)?;
    let at = |i: usize| bpm - REACH + STEP * i as f64;
    let turn = 2.0 * std::f64::consts::PI * HOP as f64 / RATE / 60.0;
    let score: Vec<f64> = (0..=STEPS).map(|i| MULTIPLES.iter().map(|k| strength(&x, turn * k * at(i))).sum()).collect();
    let best = (0..=STEPS).fold(0, |b, i| if score[i] > score[b] { i } else { b });
    let mut sorted = score.clone();
    sorted.sort_by(f64::total_cmp);
    (score[best] > 0.0 && score[best] >= CLEAR * sorted[STEPS / 2]).then(|| at(best))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `seconds` of short noise bursts at `bpm`, silent between beats `from` and `to` (a breakdown).
    fn clicks(bpm: f64, seconds: f64, from: usize, to: usize) -> Vec<f32> {
        let mut x = vec![0f32; (seconds * 44100.0) as usize];
        let mut seed = 1u32;
        for beat in (0..).take_while(|b| *b as f64 * 60.0 / bpm < seconds).filter(|b| *b < from || *b >= to) {
            let at = (beat as f64 * 60.0 / bpm * 44100.0) as usize;
            for (i, v) in x.iter_mut().skip(at).take(2000).enumerate() {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *v = (seed as f32 / u32::MAX as f32 - 0.5) * (-(i as f32) / 500.0).exp();
            }
        }
        x
    }

    #[test]
    fn a_quarter_of_the_rate() {
        let tone = |hz: f64, rate: f64, n: usize| (0..n).map(|i| (2.0 * std::f64::consts::PI * hz * i as f64 / rate).sin() as f32).collect::<Vec<_>>();
        let (low, high) = (quarter(&tone(1000.0, 44100.0, 44100)), quarter(&tone(9000.0, 44100.0, 44100)));
        let same = tone(1000.0, RATE, low.len());
        assert_eq!(low.len(), 11025);
        // away from the ends: a low tone as it was, one past the new rate's half gone
        assert!((20..11000).all(|i| (low[i] - same[i]).abs() < 1e-3 && high[i].abs() < 1e-3));
    }

    #[test]
    fn finds_the_tempo_near_the_one_given() {
        for (bpm, given) in [(126.0, 125.0), (126.0, 128.0), (126.0, 126.0), (143.5, 142.0), (90.0, 92.0)] {
            let got = refine(&clicks(bpm, 120.0, 0, 0), given).unwrap();
            assert!((got - bpm).abs() <= 0.06, "{bpm} from {given}: {got}");
        }
    }

    #[test]
    fn a_breakdown_doesnt_move_it() {
        let got = refine(&clicks(128.0, 180.0, 100, 200), 127.0).unwrap();
        assert!((got - 128.0).abs() <= 0.06, "{got}");
    }

    #[test]
    fn nothing_without_a_steady_beat() {
        assert_eq!(refine(&[], 126.0), None);
        assert_eq!(refine(&vec![0.0; 44100 * 30], 126.0), None);
        assert_eq!(refine(&clicks(126.0, 120.0, 0, 0), 0.0), None);
        // a few seconds can't tell one tempo from the next
        assert_eq!(refine(&clicks(126.0, 3.0, 0, 0), 125.0), None);
        // a beat too far from the one given isn't reached for
        let far = refine(&clicks(133.0, 120.0, 0, 0), 126.0);
        assert!(far.is_none_or(|b| (b - 126.0).abs() <= 2.6 + 1e-9), "{far:?}");
    }
}
