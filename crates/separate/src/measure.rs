//! What a separation is judged by: the null test (the mix minus its stems' sum) and the SDR of one set of stems against
//! another. Both take the stems block by block, as `Separator::separate` hands them on, so nothing is held in memory.

/// The null test: what's left of the mix once the stems are taken away.
#[derive(Clone, Debug, Default)]
pub struct Null {
    at: usize,
    left: f64,
    peak: f64,
    mix: f64,
}

fn db(power: f64) -> f64 {
    10.0 * power.log10()
}

impl Null {
    /// The next samples of the stems ([stem][channel][sample]) of `mix`, the whole track.
    pub fn push(&mut self, mix: &[Vec<f32>; 2], block: &[[Vec<f32>; 2]]) {
        let n = block[0][0].len();
        for c in 0..2 {
            for i in 0..n {
                let m = mix[c][self.at + i] as f64;
                let d = m - block.iter().map(|s| s[c][i] as f64).sum::<f64>();
                self.left += d * d;
                self.mix += m * m;
                self.peak = self.peak.max(d.abs());
            }
        }
        self.at += n;
    }

    /// Samples (per channel) seen.
    pub fn samples(&self) -> usize {
        self.at
    }

    /// The residual's RMS in dBFS (a full-scale sine is -3); -inf when nothing is left.
    pub fn rms_db(&self) -> f64 {
        db(self.left / (2 * self.at.max(1)) as f64)
    }

    /// Its largest sample in dBFS.
    pub fn peak_db(&self) -> f64 {
        2.0 * db(self.peak)
    }

    /// Its level against the mix's, in dB.
    pub fn against_mix_db(&self) -> f64 {
        db(self.left / self.mix)
    }
}

/// SDR of an estimate against a reference (dsp/stems_ref.py's `sdr`: MSST's, over both channels).
#[derive(Clone, Debug, Default)]
pub struct Sdr {
    reference: f64,
    error: f64,
}

impl Sdr {
    pub fn push(&mut self, reference: &[f32], estimate: &[f32]) {
        assert_eq!(reference.len(), estimate.len());
        for (&r, &e) in reference.iter().zip(estimate) {
            self.reference += r as f64 * r as f64;
            self.error += (r as f64 - e as f64).powi(2);
        }
    }

    pub fn db(&self) -> f64 {
        db((self.reference + 1e-8) / (self.error + 1e-8))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_of_known_stems() {
        // a full-scale square wave; the stems hold 0.5 and 0.4 of it: a tenth (-20 dB) is left
        let x: Vec<f32> = (0..1000).map(|i| if i % 20 < 10 { 1.0 } else { -1.0 }).collect();
        let mix = [x.clone(), x];
        let part = |a: f32, lo: usize, hi: usize| -> [Vec<f32>; 2] { std::array::from_fn(|c| mix[c][lo..hi].iter().map(|v| v * a).collect()) };
        let mut n = Null::default();
        for (lo, hi) in [(0, 300), (300, 1000)] {
            n.push(&mix, &[part(0.5, lo, hi), part(0.4, lo, hi)]);
        }
        assert_eq!(n.samples(), 1000);
        for v in [n.rms_db(), n.peak_db(), n.against_mix_db()] {
            assert!((v + 20.0).abs() < 1e-5, "{v}");
        }
        let mut n = Null::default();
        n.push(&mix, &[part(0.5, 0, 1000), part(0.5, 0, 1000)]);
        assert_eq!(n.rms_db(), f64::NEG_INFINITY);
    }

    #[test]
    fn sdr_of_a_known_error() {
        let r: Vec<f32> = (0..44100).map(|i| (i as f32 * 0.1).sin()).collect();
        let e: Vec<f32> = r.iter().map(|v| v * 1.01).collect(); // 1% off: 40 dB
        let mut s = Sdr::default();
        s.push(&r[..20000], &e[..20000]);
        s.push(&r[20000..], &e[20000..]);
        assert!((s.db() - 40.0).abs() < 1e-3, "{}", s.db());
    }
}
