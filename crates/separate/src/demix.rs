//! MSST's utils/model_utils.demix, generic mode (every model but htdemucs), batch 1, streamed: the samples no later
//! chunk can change are handed on after each chunk, so only one chunk of stems is held.
//! - fade = chunk / 10, step = chunk / overlap, border = chunk - step
//! - a track longer than 2 * border is reflect-padded by border on both sides (and trimmed back at the end)
//! - chunks start every step; one shorter than a chunk is padded to a chunk: by reflection if it is over half a
//!   chunk, else with zeros
//! - each chunk's output is weighed by a window with linear fades of `fade` samples (none at the first chunk's start
//!   or the last one's end), summed, and divided by the summed windows (0 / 0 gives 0: nan_to_num)
//! - not as MSST: without overlap (1) there are no fades. Its window is 0 on a chunk's first and last sample, so there
//!   both samples at every seam came out 0 / 0, a click; elsewhere the window divides out, so nothing else changes

/// One chunk [channel][sample] (chunk samples) -> its stems [stem][channel][sample] (chunk samples each).
pub type Model<'a> = dyn FnMut(&[Vec<f32>; 2]) -> Result<Vec<[Vec<f32>; 2]>, String> + 'a;
/// The finished samples, in order: [stem][channel][sample].
pub type Out<'a> = dyn FnMut(Vec<[Vec<f32>; 2]>) -> Result<(), String> + 'a;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub chunk: usize,
    pub step: usize,
    pub fade: usize,
    /// The reflection padding on each side (0 for a track not over 2 * (chunk - step))
    pub border: usize,
    /// The track's length
    pub n: usize,
}

impl Plan {
    pub fn new(n: usize, chunk: usize, overlap: usize) -> Plan {
        let step = chunk / overlap.max(1);
        let border = chunk - step;
        let border = if n > 2 * border && border > 0 { border } else { 0 };
        Plan { chunk, step, fade: if step == chunk { 0 } else { chunk / 10 }, border, n }
    }

    /// The padded track's length.
    pub fn padded(&self) -> usize {
        self.n + 2 * self.border
    }

    pub fn chunks(&self) -> usize {
        self.padded().div_ceil(self.step)
    }

    /// The padded track's sample at `j`: F.pad(mode="reflect") by border.
    fn at(&self, x: &[f32], j: usize) -> f32 {
        let t = j as isize - self.border as isize;
        let n = self.n as isize;
        let t = if t < 0 { -t } else if t >= n { 2 * (n - 1) - t } else { t };
        x[t as usize]
    }

    /// Chunk `i` (starting at i * step in the padded track), padded to a chunk, and how many of its samples are the
    /// track's.
    pub fn take(&self, mix: &[Vec<f32>; 2], i: usize) -> ([Vec<f32>; 2], usize) {
        let start = i * self.step;
        let len = self.chunk.min(self.padded() - start);
        let reflect = len > self.chunk / 2;
        let part = std::array::from_fn(|c| {
            let mut v: Vec<f32> = (start..start + len).map(|j| self.at(&mix[c], j)).collect();
            // F.pad(part, (0, chunk - len), mode=reflect or constant): reflect pads from the part itself
            for k in 0..self.chunk - len {
                v.push(if reflect { v[len - 2 - k] } else { 0.0 });
            }
            v
        });
        (part, len)
    }
}

/// torch.linspace(a, b, steps) in float32, as its CPU kernel computes it (from both ends).
fn linspace(a: f32, b: f32, steps: usize) -> Vec<f32> {
    if steps == 1 {
        return vec![a];
    }
    let step = (b - a) / (steps - 1) as f32;
    let half = steps / 2;
    (0..steps).map(|i| if i < half { a + step * i as f32 } else { b - step * (steps - i - 1) as f32 }).collect()
}

/// _getWindowingArray(chunk, fade).
pub fn window(chunk: usize, fade: usize) -> Vec<f32> {
    let mut w = vec![1f32; chunk];
    if fade > 0 {
        w[chunk - fade..].copy_from_slice(&linspace(1.0, 0.0, fade));
        w[..fade].copy_from_slice(&linspace(0.0, 1.0, fade));
    }
    w
}

/// Runs `model` on every chunk of `mix` (both channels `plan.n` samples) and hands the finished stems to `out`, in
/// order, `plan.n` samples in all. `cancel` is asked before each chunk; `progress(chunks done, chunks)` after it.
pub fn demix(
    mix: &[Vec<f32>; 2],
    plan: &Plan,
    model: &mut Model,
    out: &mut Out,
    cancel: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(), String> {
    assert!(mix[0].len() == plan.n && mix[1].len() == plan.n);
    let (chunk, step, fade, total) = (plan.chunk, plan.step, plan.fade, plan.padded());
    let win = window(chunk, fade);
    let chunks = plan.chunks();
    // the sums for padded samples [base, base + chunk)
    let mut acc: Vec<[Vec<f32>; 2]> = Vec::new();
    let mut cnt = vec![0f32; chunk];
    // padded samples handed on so far (those before border are dropped)
    let mut done = 0usize;
    for i in 0..chunks {
        if cancel() {
            return Err("cancelled".into());
        }
        let base = i * step;
        let (part, len) = plan.take(mix, i);
        let x = model(&part)?;
        if acc.is_empty() {
            acc = (0..x.len()).map(|_| [vec![0f32; chunk], vec![0f32; chunk]]).collect();
        }
        assert_eq!(x.len(), acc.len(), "stems per chunk");
        let first = i == 0;
        let last = base + step >= total;
        let mut w = win.clone();
        if fade > 0 && first {
            w[..fade].fill(1.0);
        }
        if fade > 0 && last {
            w[chunk - fade..].fill(1.0);
        }
        for (a, s) in acc.iter_mut().zip(&x) {
            for c in 0..2 {
                assert_eq!(s[c].len(), chunk, "samples per chunk");
                for k in 0..len {
                    a[c][k] += s[c][k] * w[k];
                }
            }
        }
        for k in 0..len {
            cnt[k] += w[k];
        }
        // finished: up to the next chunk's start (all of it after the last)
        let end = if last { total - base } else { step };
        let keep = |p: usize| p >= plan.border && p < plan.border + plan.n;
        let (lo, hi) = ((base..base + end).find(|&p| keep(p)), (base..base + end).rev().find(|&p| keep(p)));
        if let (Some(lo), Some(hi)) = (lo, hi) {
            let block = acc
                .iter()
                .map(|a| {
                    std::array::from_fn(|c| {
                        (lo - base..=hi - base)
                            .map(|k| {
                                let v = a[c][k] / cnt[k];
                                if v.is_nan() { 0.0 } else { v.clamp(f32::MIN, f32::MAX) }
                            })
                            .collect()
                    })
                })
                .collect();
            done += hi - lo + 1;
            out(block)?;
        }
        if !last {
            for a in acc.iter_mut() {
                for ch in a.iter_mut() {
                    ch.copy_within(step.., 0);
                    ch[chunk - step..].fill(0.0);
                }
            }
            cnt.copy_within(step.., 0);
            cnt[chunk - step..].fill(0.0);
        }
        progress(i + 1, chunks);
        if last {
            break;
        }
    }
    assert_eq!(done, plan.n, "every sample handed on once");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MSST's demix written as it is (whole arrays), with an echo for a model: what `demix` must give.
    fn whole(mix: &[Vec<f32>; 2], plan: &Plan, model: &mut Model) -> Vec<[Vec<f32>; 2]> {
        let total = plan.padded();
        let win = window(plan.chunk, plan.fade);
        let mut res: Vec<[Vec<f32>; 2]> = Vec::new();
        let mut cnt = vec![0f32; total];
        let mut i = 0;
        while i < total {
            let (part, len) = plan.take(mix, i / plan.step);
            let x = model(&part).unwrap();
            if res.is_empty() {
                res = (0..x.len()).map(|_| [vec![0f32; total], vec![0f32; total]]).collect();
            }
            let mut w = win.clone();
            if plan.fade > 0 && i == 0 {
                w[..plan.fade].fill(1.0);
            }
            if plan.fade > 0 && i + plan.step >= total {
                w[plan.chunk - plan.fade..].fill(1.0);
            }
            for (r, s) in res.iter_mut().zip(&x) {
                for c in 0..2 {
                    for k in 0..len {
                        r[c][i + k] += s[c][k] * w[k];
                    }
                }
            }
            for k in 0..len {
                cnt[i + k] += w[k];
            }
            i += plan.step;
        }
        res.iter()
            .map(|r| std::array::from_fn(|c| (plan.border..plan.border + plan.n).map(|p| {
                let v = r[c][p] / cnt[p];
                if v.is_nan() { 0.0 } else { v }
            }).collect()))
            .collect()
    }

    fn track(n: usize) -> [Vec<f32>; 2] {
        std::array::from_fn(|c| (0..n).map(|i| ((i * (c + 2)) as f32 * 0.011).sin() + (i % 13) as f32 * 0.01).collect())
    }

    /// Two stems: the chunk times 0.25, and the chunk reversed (so each chunk's position matters).
    fn echo(x: &[Vec<f32>; 2]) -> Result<Vec<[Vec<f32>; 2]>, String> {
        Ok(vec![
            std::array::from_fn(|c| x[c].iter().map(|v| v * 0.25).collect()),
            std::array::from_fn(|c| x[c].iter().rev().copied().collect()),
        ])
    }

    #[test]
    fn streamed_as_whole() {
        let chunk = 1000;
        // shorter than a chunk (zeros; reflection), one border, many chunks, odd lengths; overlap 1, 2, 4
        for overlap in [1, 2, 4] {
            for n in [300usize, 700, 1000, 1001, 2001, 5432, 10000] {
                let plan = Plan::new(n, chunk, overlap);
                let mix = track(n);
                let want = whole(&mix, &plan, &mut echo);
                let mut got: Vec<[Vec<f32>; 2]> = vec![[vec![], vec![]], [vec![], vec![]]];
                let mut out = |b: Vec<[Vec<f32>; 2]>| {
                    for (g, s) in got.iter_mut().zip(b) {
                        for c in 0..2 {
                            g[c].extend(s[c].iter());
                        }
                    }
                    Ok(())
                };
                let mut calls = 0;
                demix(&mix, &plan, &mut echo, &mut out, &|| false, &mut |d, all| { calls = d; assert!(d <= all) }).unwrap();
                assert_eq!(calls, plan.chunks());
                assert!(got == want, "overlap {overlap}, n {n}");
            }
        }
    }

    #[test]
    fn identity_gives_the_track_back() {
        let n = 7777;
        let plan = Plan::new(n, 1000, 2);
        let mix = track(n);
        let mut got: [Vec<f32>; 2] = [vec![], vec![]];
        let mut id = |x: &[Vec<f32>; 2]| Ok(vec![x.clone()]);
        let mut out = |b: Vec<[Vec<f32>; 2]>| {
            for c in 0..2 {
                got[c].extend(b[0][c].iter());
            }
            Ok(())
        };
        demix(&mix, &plan, &mut id, &mut out, &|| false, &mut |_, _| {}).unwrap();
        for c in 0..2 {
            let err = mix[c].iter().zip(&got[c]).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
            assert!(err < 1e-5, "{err}");
        }
    }

    /// Without overlap no sample at a seam is lost (MSST's window makes two zeros there).
    #[test]
    fn no_overlap_no_gaps() {
        let mix: [Vec<f32>; 2] = std::array::from_fn(|_| vec![0.5; 3300]);
        let plan = Plan::new(3300, 1000, 1);
        assert_eq!((plan.step, plan.border, plan.chunks()), (1000, 0, 4));
        let mut got = vec![];
        let mut id = |x: &[Vec<f32>; 2]| Ok(vec![x.clone()]);
        demix(&mix, &plan, &mut id, &mut |b| { got.extend(b[0][0].iter().copied()); Ok(()) }, &|| false, &mut |_, _| {}).unwrap();
        assert!(got.len() == 3300 && got.iter().all(|v| *v == 0.5));
    }

    #[test]
    fn plan_as_msst() {
        let p = Plan::new(10 * 352800, 352800, 2);
        assert_eq!((p.step, p.fade, p.border), (176400, 35280, 176400));
        assert_eq!(Plan::new(352800, 352800, 2).border, 0); // not over 2 * border
        assert_eq!(window(10, 3), vec![0.0, 0.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.5, 0.0]);
    }

    #[test]
    fn cancel_stops_it() {
        let mix = track(5000);
        let plan = Plan::new(5000, 1000, 2);
        let mut out = |_: Vec<[Vec<f32>; 2]>| Ok(());
        let e = demix(&mix, &plan, &mut echo, &mut out, &|| true, &mut |_, _| {}).unwrap_err();
        assert_eq!(e, "cancelled");
    }
}
