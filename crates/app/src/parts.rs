//! What plays in a loop (cues.py's separate_parts, parts_available) and standalone.separate. Loop parts: SC-Former
//! without overlap (crates/separate; docs/notes/stems.md, stage 2-4) once it's downloaded (stage 2-5: the Setup tab's
//! Download button, gpu.rs), else Demucs.
//! standalone.separate: Demucs htdemucs as ONNX (crates/demucs, docs/RUST.md stage 14-3c-3b), fetched on first use from
//! its pinned release asset (library::model_files::demucs_fetch). Each model is loaded once per process (CoreML takes
//! ~11 s to load Demucs on macOS).
//! Numbers as numpy and scipy give them: the levels' means in float32 (numpy's pairwise sums), the kick band's
//! butter(4, [30, 150]) sosfilt in float64, every value rounded as numpy's float64 round does (rint(x * 10) / 10).
//! A child of native.rs.

use super::*;
use library::model_files::{DEMUCS_FILE, SCFORMER, StemModel, demucs_ok};
use analysis::np;
use std::sync::Mutex;

type PyErr = String;

/// cues.PARTS: model.sources' names on the page
const PARTS: [&str; 4] = ["drums", "bass", "synth", "vocals"];

fn models() -> PathBuf {
    host::home().join("models")
}

/// cues.parts_available(): the Demucs model is in the models folder and is the pinned file (its sha256 read once per
/// process for each size and modification time), in a binary built with the decoder.
pub(super) fn parts_available() -> bool {
    if !cfg!(feature = "ffmpeg") {
        return false;
    }
    if stand_in_model().is_some() {
        return true;
    }
    type Stamp = (u64, Option<std::time::SystemTime>);
    static SEEN: Mutex<Option<(Stamp, bool)>> = Mutex::new(None);
    let Ok(md) = std::fs::metadata(models().join(DEMUCS_FILE)) else { return false };
    let stamp = (md.len(), md.modified().ok());
    let mut s = SEEN.lock().unwrap();
    match *s {
        Some((st, ok)) if st == stamp => ok,
        _ => {
            let ok = demucs_ok(&models());
            *s = Some((stamp, ok));
            ok
        }
    }
}

/// The model that separates the loop ideas. Its numbers are cached and judged apart from the other's (cues.rs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum LoopModel {
    ScFormer,
    Demucs,
}

/// The file in a stems model's folder that remembers its files passed the check: a line per file, its name, the
/// pinned sha256, its size and its modified time in nanoseconds.
const CHECKED: &str = ".checked";

/// A stems model's pinned files are all in the models folder and right (library::model_files::StemModel, downloaded
/// by the Setup tab's Download button): their bytes read once per process for each set of sizes and times, and once
/// for good when they pass (`CHECKED`, so the first Setup tab of each run doesn't hash ~1 GB again, 1.5 s).
pub(super) fn stem_model_ok(m: &'static StemModel) -> bool {
    type Stamp = Vec<(u64, Option<std::time::SystemTime>)>;
    static SEEN: Mutex<Vec<(&str, Stamp, bool)>> = Mutex::new(Vec::new());
    let dir = models().join(m.folder);
    let (mut stamp, mut lines) = (vec![], String::new());
    for (n, h) in m.files_sha256 {
        let Ok(md) = std::fs::metadata(dir.join(n)) else { return false };
        let t = md.modified().ok();
        let ns = t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
        lines.push_str(&format!("{n}\t{h}\t{}\t{ns}\n", md.len()));
        stamp.push((md.len(), t));
    }
    let mut s = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = s.iter().find(|e| e.0 == m.key && e.1 == stamp) {
        return e.2;
    }
    let ok = std::fs::read_to_string(dir.join(CHECKED)).is_ok_and(|c| c == lines) || m.ok(&models());
    // remembered only when every file passed; a file changed since doesn't match its line, so it's read again
    let _ = if ok { std::fs::write(dir.join(CHECKED), &lines) } else { std::fs::remove_file(dir.join(CHECKED)) };
    s.retain(|e| e.0 != m.key);
    s.push((m.key, stamp, ok));
    ok
}

/// SC-Former once it's downloaded (its pinned files in the models folder), else Demucs: 2.0's users keep Demucs's
/// loop parts until they press Download on the Setup tab.
pub(super) fn loop_model() -> LoopModel {
    if cfg!(feature = "ffmpeg") && stand_in_model().is_none() && stem_model_ok(&SCFORMER) { LoopModel::ScFormer } else { LoopModel::Demucs }
}

/// Whether loop ideas can be separated: the model for them is there.
pub(super) fn loop_parts_available() -> bool {
    loop_model() == LoopModel::ScFormer || parts_available()
}

/// The app's tests' Demucs: in a stand-in build (native.rs `stand_in`) only, TRACK_ANALYZER_DEMUCS_MODEL names a file
/// taken as it is, no pin and no download (demucs::stand_in_model, a few hundred bytes, for the 175 MB model).
fn stand_in_model() -> Option<PathBuf> {
    if !super::stand_in_on() {
        return None;
    }
    std::env::var_os("TRACK_ANALYZER_DEMUCS_MODEL").map(PathBuf::from).filter(|p| p.is_file())
}

/// The Demucs model's file: the models folder's, fetched first if it isn't there (or the tests' stand-in).
pub(super) fn demucs_model(log: &dyn Fn(&str)) -> Result<PathBuf, String> {
    match stand_in_model() {
        Some(p) => Ok(p),
        None if parts_available() => Ok(models().join(DEMUCS_FILE)),
        None => library::model_files::demucs_fetch(&models(), log),
    }
}

/// For --standalone-separate: the model there, fetched now if it isn't (false, said, when that fails).
#[cfg(feature = "ffmpeg")]
pub(super) fn ensure_model(say: &dyn Fn(&str)) -> bool {
    parts_available()
        || match library::model_files::demucs_fetch(&models(), say) {
            Ok(_) => parts_available(),
            Err(e) => {
                say(&format!("standalone pieces: no Demucs model ({e}); tracks without a stem file are measured whole"));
                false
            }
        }
}

/// numpy's round(np.float64, 1): rint(x * 10) / 10
fn round1(x: f64) -> f64 {
    (x * 10.0).round_ties_even() / 10.0
}

/// Python's slice bounds [a:b] of a sequence of length n (negative ones from the end, clipped).
fn pyslice(n: usize, a: i64, b: i64) -> (usize, usize) {
    let fix = |i: i64| if i < 0 { (i + n as i64).max(0) as usize } else { (i as usize).min(n) };
    let (a, b) = (fix(a), fix(b));
    (a, b.max(a))
}

/// np.mean of a float64 array: numpy's pairwise sums of 8192-value buffers, then the division.
fn mean_f64(a: &[f64]) -> f64 {
    let mut chunks = a.chunks(np::NUMPY_BUFSIZE);
    let mut s = chunks.next().map_or(0.0, np::pairwise_sum_f64);
    for c in chunks {
        s += np::pairwise_sum_f64(c);
    }
    s / a.len() as f64
}

/// db(y) of float32 samples: 10 * log10(mean(y ** 2) + 1e-12), the square and the mean in float32.
fn db32(y: &[f32]) -> f64 {
    let sq: Vec<f32> = y.iter().map(|v| v * v).collect();
    10.0 * (np::mean_f32(&sq) as f64 + 1e-12).log10()
}

/// db(y) of float64 samples
fn db64(y: &[f64]) -> f64 {
    let sq: Vec<f64> = y.iter().map(|v| v * v).collect();
    10.0 * (mean_f64(&sq) + 1e-12).log10()
}

/// scipy.signal.butter(4, [30, 150], "bandpass", fs=44100, output="sos") (scipy 1.17.1), as its doubles.
const KICK_SOS: [[f64; 6]; 4] = [
    [5.222889454946034e-09, 1.0445778909892068e-08, 5.222889454946034e-09, 1.0, -1.9770873729259897, 0.9773265994266663],
    [1.0, 2.0, 1.0, 1.0, -1.988833071032621, 0.9892616752096538],
    [1.0, -2.0, 1.0, 1.0, -1.9913450156916865, 0.9913793523193399],
    [1.0, -2.0, 1.0, 1.0, -1.9976945673294533, 0.9977139085756543],
];

/// scipy.signal.sosfilt(KICK_SOS, x) of float32 samples, in float64 (its loop, section after section).
fn sosfilt(x: &[f32]) -> Vec<f64> {
    let mut zi = [[0.0f64; 2]; 4];
    x.iter()
        .map(|&v| {
            let mut cur = v as f64;
            for (s, z) in KICK_SOS.iter().zip(zi.iter_mut()) {
                let new = s[0] * cur + z[0];
                z[0] = s[1] * cur - s[4] * new + z[1];
                z[1] = s[2] * cur - s[5] * new;
                cur = new;
            }
            cur
        })
        .collect()
}

/// The loaded separator, opened once per process and device (the Setup tab's choice, gpu::device: a new choice
/// opens it again on the next use, so the page needn't restart); the model fetched first if it isn't there, and the
/// WebGPU plugin when it would be tried (gpu::config). Its device line goes to the log.
#[cfg(feature = "ffmpeg")]
fn separator() -> Result<std::sync::Arc<demucs::Separator>, PyErr> {
    type Opened = (demucs::Device, std::sync::Arc<demucs::Separator>);
    static SEP: Mutex<Option<Opened>> = Mutex::new(None);
    let device = super::gpu::device().0;
    let mut g = SEP.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((d, s)) = g.as_ref()
        && *d == device
    {
        return Ok(s.clone());
    }
    // only an opened one is kept: a failed open (a download that didn't come) is tried again next time, as
    // loop_separator does, instead of failing every loop part until the page restarts
    let open = || -> Result<std::sync::Arc<demucs::Separator>, String> {
        let p = demucs_model(&|m| eprintln!("{m}"))?;
        let cfg = super::gpu::config(device, &|m| eprintln!("{m}"));
        let sep = demucs::Separator::open(&p, device, &cfg)?;
        eprintln!("Stems: {}", sep.info().summary());
        Ok(std::sync::Arc::new(sep))
    };
    let sep = open().map_err(|e| format!("RuntimeError: {e}"))?;
    *g = Some((device, sep.clone()));
    Ok(sep)
}

/// The loop ideas' separator, opened once per process, model and device, as `separator`.
#[cfg(feature = "ffmpeg")]
enum LoopSeparator {
    ScFormer(separate::Separator),
    Demucs(std::sync::Arc<demucs::Separator>),
}

#[cfg(feature = "ffmpeg")]
impl LoopSeparator {
    /// A piece's stems at 44.1 kHz, in demucs::SOURCES' order.
    fn stems(&self, x: &[Vec<f32>; 2], sr: u32, cancel: &dyn Fn() -> bool) -> Result<Vec<[Vec<f32>; 2]>, String> {
        match self {
            LoopSeparator::Demucs(s) => s.stems(x, sr, cancel),
            LoopSeparator::ScFormer(s) => {
                // no overlap: twice as fast, and the labels came out the same; no add-up step: they didn't need it
                let opt = separate::Options { add_up: false, overlap: Some(1) };
                let at = demucs::SAMPLERATE;
                if sr == at {
                    return s.stems(x, at, &demucs::SOURCES, &opt, cancel);
                }
                let r = demucs::resample::ResampleFrac::new(sr, at);
                s.stems(&[r.apply(&x[0]), r.apply(&x[1])], at, &demucs::SOURCES, &opt, cancel)
            }
        }
    }
}

#[cfg(feature = "ffmpeg")]
fn loop_separator() -> Result<std::sync::Arc<LoopSeparator>, PyErr> {
    use std::sync::Arc;
    type Opened = (demucs::Device, Arc<LoopSeparator>);
    static SEP: Mutex<Option<Opened>> = Mutex::new(None);
    if loop_model() == LoopModel::Demucs {
        return Ok(Arc::new(LoopSeparator::Demucs(separator()?)));
    }
    let device = super::gpu::device().0;
    let mut g = SEP.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((d, s)) = g.as_ref()
        && *d == device
    {
        return Ok(s.clone());
    }
    let cfg = super::gpu::config(device, &|m| eprintln!("{m}"));
    let sep = separate::Separator::open(&SCFORMER.path(&models()), device, &cfg).map_err(|e| format!("RuntimeError: {e}"))?;
    eprintln!("Loop parts: {}", sep.info().summary());
    let sep = Arc::new(LoopSeparator::ScFormer(sep));
    *g = Some((device, sep.clone()));
    Ok(sep)
}

/// analysis.decode(p): the stereo samples ([left, right]) at the file's own rate.
#[cfg(feature = "ffmpeg")]
fn decode(p: &str) -> Result<([Vec<f32>; 2], u32), PyErr> {
    let d = audio::decode(Path::new(p)).map_err(|e| match e {
        audio::Error::NotFound(s) => format!("FileNotFoundError: {s}"),
        audio::Error::Other(s) => format!("ValueError: {s}"),
    })?;
    let (l, r): (Vec<f32>, Vec<f32>) = d.stereo.as_chunks::<2>().0.iter().map(|c| (c[0], c[1])).unzip();
    Ok(([l, r], d.sample_rate))
}

/// A separator's stems (44.1 kHz) of a piece at its own rate.
#[cfg(feature = "ffmpeg")]
type Split<'a> = dyn Fn(&[Vec<f32>; 2], u32) -> Result<Vec<[Vec<f32>; 2]>, String> + 'a;

/// The samples [a, b) of a signal `n` long that starts at 0: (the silence before it, for a window that starts before
/// the signal does, then its samples i..j). A loop at the very start of an MP3 starts in its lead-in (Traktor's time
/// is the decoded time + the offset): read as a Python slice, its negative start counted from the end and the
/// window came out empty.
fn window(n: usize, a: i64, b: i64) -> (usize, usize, usize) {
    let lead = (-a).clamp(0, (b - a).max(0)) as usize;
    let (i, j) = pyslice(n, a.max(0), b.max(0));
    (lead, i, j)
}

/// cues.demucs_stems over x[:, int(a0 * sr):int(b0 * sr)], then each stem's mono mix (the channels' mean) over
/// [int(from * 44100):][:int(secs * 44100)] at the model's 44.1 kHz (silence first when `from` is before the piece).
#[cfg(feature = "ffmpeg")]
fn stems_cut(split: &Split, x: &[Vec<f32>; 2], sr: u32, a0: f64, b0: f64, from: f64, secs: f64) -> Result<Vec<Vec<f32>>, PyErr> {
    let srf = sr as f64;
    let (i, j) = pyslice(x[0].len(), (a0 * srf) as i64, (b0 * srf) as i64);
    let seg = [x[0][i..j].to_vec(), x[1][i..j].to_vec()];
    let st = split(&seg, sr).map_err(|e| format!("RuntimeError: {e}"))?;
    let msr = demucs::SAMPLERATE as f64;
    let k0 = (from * msr) as i64;
    let k1 = k0 + (secs * msr) as i64;
    Ok(st.iter()
        .map(|s| {
            let (lead, i, j) = window(s[0].len(), k0, k1);
            std::iter::repeat_n(0.0, lead).chain(s[0][i..j].iter().zip(&s[1][i..j]).map(|(l, r)| (l + r) / 2.0)).collect()
        })
        .collect())
}

/// cues.separate_parts' numbers for one piece: its stems (PARTS' order, mono at 44.1 kHz) over `nb` beats.
#[cfg(feature = "ffmpeg")]
fn levels(st: &[Vec<f32>], nb: usize) -> Json {
    let msr = demucs::SAMPLERATE as f64;
    let len = st[0].len();
    let mut mix = st[0].clone();
    for s in &st[1..] {
        for (m, v) in mix.iter_mut().zip(s) {
            *m += v;
        }
    }
    let hop = len / nb;
    let mixb: Vec<f64> = (0..nb).map(|k| db32(&mix[k * hop..(k + 1) * hop])).collect();
    let mut dbs = vec![];
    for (j, s) in st.iter().enumerate() {
        let v = (0..nb).map(|k| Json::Float(round1(db32(&s[k * hop..(k + 1) * hop]) - mixb[k]))).collect();
        dbs.push((PARTS[j].to_string(), Json::List(v)));
    }
    let low = sosfilt(&st[0]);
    let hit = (0.06 * msr) as usize; // the kick's first 60 ms, against the middle of the beat
    let cut = |i: usize, j: usize| &low[i.min(len)..j.min(len).max(i.min(len))];
    let kick_db = (0..nb).map(|k| Json::Float(round1(db64(cut(k * hop, k * hop + hit)) - mixb[k]))).collect();
    let pulse = (0..nb)
        .map(|k| {
            let mid = cut(k * hop + (0.3 * hop as f64) as usize, k * hop + (0.75 * hop as f64) as usize);
            Json::Float(round1(db64(cut(k * hop, k * hop + hit)) - db64(mid)))
        })
        .collect();
    Json::Object(vec![
        ("db".into(), Json::Object(dbs)),
        ("kick_db".into(), Json::List(kick_db)),
        ("kick_pulse".into(), Json::List(pulse)),
    ])
}

/// cues.separate_parts(p, todo, bpm): each idea's ((ms, len_ms) on Traktor's timeline) per-beat measurements, handed
/// to `done` one idea at a time (so each can be stored as it's done): {db: {part: per beat, the stem's level against
/// the loop's}, kick_db: the drum stem's 30-150 Hz over each beat's first 60 ms against the loop, kick_pulse: that
/// against the middle of the beat}.
/// With `cached` (the track's stems in the stems cache), measured on those instead of separated now.
#[cfg(feature = "ffmpeg")]
pub(super) fn separate_parts(p: &str, todo: &[(f64, f64)], bpm: f64, cached: Option<&Cached>, cancel: &dyn Fn() -> bool,
                             done: &mut dyn FnMut(usize, Json) -> Result<(), Error>) -> Result<(), Error> {
    if todo.is_empty() {
        return Ok(());
    }
    check_cancel(cancel)?;
    if let Some(c) = cached {
        return cached_parts(c, p, todo, bpm, cancel, done);
    }
    let sep = loop_separator().map_err(Error::Py)?;
    let (x, sr) = decode(p).map_err(Error::Py)?;
    let off = super::grids::audio_offset(p).map_err(Error::Py)? as f64 / sr as f64; // Traktor time = decoded time + off
    for (n, &(ms, len_ms)) in todo.iter().enumerate() {
        check_cancel(cancel)?;
        let a = ms / 1000.0 - off;
        let b = a + len_ms / 1000.0;
        let (a0, b0) = ((a - 4.0).max(0.0), (x[0].len() as f64 / sr as f64).min(b + 4.0)); // 4 s of context either side
        let st = match stems_cut(&|x, sr| sep.stems(x, sr, cancel), &x, sr, a0, b0, a - a0, b - a) {
            Err(_) if cancel() => return Err(Error::Py(crate::web::CANCELLED.into())),
            r => r.map_err(Error::Py)?,
        };
        let m = levels(&st, np::py_round_int((b - a) * bpm / 60.0).max(1) as usize);
        done(n, m)?;
    }
    Ok(())
}

#[cfg(not(feature = "ffmpeg"))]
pub(super) fn separate_parts(_p: &str, todo: &[(f64, f64)], _bpm: f64, _cached: Option<&Cached>, _cancel: &dyn Fn() -> bool,
                             _done: &mut dyn FnMut(usize, Json) -> Result<(), Error>) -> Result<(), Error> {
    if todo.is_empty() { Ok(()) } else { Err(Error::Py("RuntimeError: built without the decoder".into())) }
}

/// A track's stems that loop parts use (stemcache::for_parts: made ones in the cache, or Traktor's): which model
/// made them, and where.
pub(super) struct Cached {
    /// The model's id ("sw", "subroformer-p", "scformer", "traktor"): its parts are measured and stored apart (cues.rs)
    pub model: &'static str,
    #[cfg(feature = "ffmpeg")]
    found: super::stemcache::Found,
}

/// The stems `p` has (the best: stemcache::for_parts), None when it has none.
#[cfg(feature = "ffmpeg")]
pub(super) fn cached(p: &str) -> Option<Cached> {
    let found = super::stemcache::for_parts(Path::new(p))?;
    Some(Cached { model: found.model, found })
}

#[cfg(not(feature = "ffmpeg"))]
pub(super) fn cached(_p: &str) -> Option<Cached> {
    None
}

/// separate_parts on cached stems: each idea's window (no context needed: they were made from the whole track) cut
/// from each stem, a stem at a time (one in memory), as the four parts (other = other + guitar + piano), mono, at 44.1
/// kHz.
#[cfg(feature = "ffmpeg")]
fn cached_parts(c: &Cached, p: &str, todo: &[(f64, f64)], bpm: f64, cancel: &dyn Fn() -> bool,
                done: &mut dyn FnMut(usize, Json) -> Result<(), Error>) -> Result<(), Error> {
    let (f, sr) = (&c.found, c.found.rate);
    // Traktor time = decoded time + off (in the track's samples: Traktor's stem file can be at another rate)
    let off = super::grids::audio_offset(p).map_err(Error::Py)? as f64 / f64::from(f.track_rate.max(1));
    // (silence first when the idea starts before the audio does, the stems' samples i..j, its seconds)
    let wins: Vec<(usize, usize, usize, f64)> = todo.iter().map(|&(ms, len_ms)| {
        let a = ms / 1000.0 - off;
        let b = a + len_ms / 1000.0;
        let (lead, i, j) = window(f.samples, (a * sr as f64) as i64, (b * sr as f64) as i64);
        (lead, i, j, b - a)
    }).collect();
    let mut parts: Vec<Vec<Vec<f32>>> = wins.iter().map(|(lead, i, j, _)| vec![vec![0.0f32; lead + j - i]; PARTS.len()]).collect();
    for stem in &f.stems {
        check_cancel(cancel)?;
        let slot = PARTS.iter().position(|p| *p == stem.as_str()).unwrap_or(2); // other, guitar, piano: the synth part
        let [l, r] = f.whole(stem).map_err(|x| Error::Py(format!("RuntimeError: {x}")))?;
        for ((lead, i, j, _), part) in wins.iter().zip(parts.iter_mut()) {
            for (k, t) in (*i..(*j).min(l.len())).enumerate() {
                part[slot][lead + k] += (l[t] + r[t]) / 2.0;
            }
        }
    }
    f.mark_used();
    let back = (sr != demucs::SAMPLERATE).then(|| resample::ResampleFrac::new(sr, demucs::SAMPLERATE));
    for (n, (st, (_, _, _, secs))) in parts.into_iter().zip(&wins).enumerate() {
        check_cancel(cancel)?;
        let st: Vec<Vec<f32>> = match &back {
            Some(r) => st.iter().map(|v| r.apply(v)).collect(),
            None => st,
        };
        done(n, levels(&st, np::py_round_int(secs * bpm / 60.0).max(1) as usize))?;
    }
    Ok(())
}

/// standalone.separate(path, t0, t1): the stems (drums, bass, other, vocals) of the original over its seconds t0..t1,
/// mono 44.1 kHz from max(0, t0), with 4 s of context each side as the loop parts use.
#[cfg(feature = "ffmpeg")]
pub(super) fn separate(path: &str, t0: f64, t1: f64) -> Result<Vec<Vec<f32>>, PyErr> {
    let sep = separator()?;
    let (x, sr) = decode(path)?;
    let a = t0.max(0.0);
    let (a0, b0) = ((t0 - 4.0).max(0.0), (x[0].len() as f64 / sr as f64).min(t1 + 4.0));
    stems_cut(&|x, sr| sep.stems(x, sr, &|| false), &x, sr, a0, b0, a - a0, t1 - a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numpy_round_and_slices() {
        assert_eq!(round1(0.25), 0.2); // rint: ties to even
        assert_eq!(round1(0.35), 0.4); // 0.35 * 10 is 3.5 in float64: numpy 0.4, Python's round(0.35, 1) 0.3
        assert_eq!(pyslice(10, 2, 5), (2, 5));
        assert_eq!(pyslice(10, -3, 20), (7, 10));
        assert_eq!(pyslice(10, 6, 3), (6, 6));
        // a loop idea's window: one that starts before the audio does gets silence there, never the track's end
        assert_eq!(window(10, 2, 5), (0, 2, 5));
        assert_eq!(window(10, -3, 4), (3, 0, 4));
        assert_eq!(window(10, -3, -1), (2, 0, 0));
        assert_eq!(window(10, 8, 20), (0, 8, 10));
    }

    /// Loop parts from cached stems: each idea's window cut from each stem (mono), SW's guitar and piano counted with
    /// other as the synth, resampled to 44.1 kHz from a 48 kHz track: the levels of those parts, as if separated now.
    #[cfg(feature = "ffmpeg")]
    #[test]
    fn parts_from_cached_stems() {
        let dir = std::env::temp_dir().join(format!("parts-cached-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let tone = |f: f32, a: f32, sr: u32, n: usize| -> Vec<f32> { (0..n).map(|i| a * (f * std::f32::consts::TAU * i as f32 / sr as f32).sin()).collect() };
        for sr in [44_100u32, 48_000] {
            let n = sr as usize * 12;
            let names = ["bass", "drums", "other", "vocals", "guitar", "piano"];
            let mono: Vec<Vec<f32>> = [(60.0, 0.3), (2000.0, 0.2), (440.0, 0.1), (900.0, 0.05), (330.0, 0.08), (660.0, 0.06)].iter()
                .map(|&(f, a)| tone(f, a, sr, n)).collect();
            let stems: Vec<[Vec<f32>; 2]> = mono.iter().map(|m| [m.clone(), m.iter().map(|v| v * 0.5).collect()]).collect();
            let track = dir.join(format!("t{sr}.wv"));
            let mix: [Vec<f32>; 2] = std::array::from_fn(|c| (0..n).map(|i| stems.iter().map(|s| s[c][i]).sum()).collect());
            audio::write_wavpack(&track, &mix[0], &mix[1], sr).unwrap();
            let cache = ::stems::Cache::new(dir.join("cache"));
            let key = ::stems::Key { audio: format!("a{sr}"), model: "sw".into(), model_sha: "x".into(), overlap: 2, add_up: true };
            let entry = cache.put(&key, &names.map(String::from), &stems, sr, None).unwrap();
            let c = Cached { model: "sw", found: super::super::stemcache::Found::cached("sw", entry, cache) };
            let off = super::super::grids::audio_offset(track.to_str().unwrap()).unwrap() as f64 / sr as f64;
            // the third starts 40 ms before the audio does, as a loop at the very start of an MP3 (in its lead-in)
            let todo = [(2000.0 + off * 1000.0, 1875.0), (6000.0 + off * 1000.0, 3750.0), (-40.0 + off * 1000.0, 1875.0)];
            let mut got = vec![];
            cached_parts(&c, track.to_str().unwrap(), &todo, 128.0, &|| false, &mut |_, j| { got.push(j); Ok(()) }).unwrap();
            // by hand: PARTS' order (drums, bass, synth = other + guitar + piano, vocals), mono, at 44.1 kHz
            let by_hand = |a: f64, secs: f64| -> Json {
                let (ia, j) = ((a * sr as f64) as i64, ((a + secs) * sr as f64) as usize);
                let (lead, i) = ((-ia).max(0) as usize, ia.max(0) as usize);
                let m = |k: usize| -> Vec<f32> {
                    std::iter::repeat_n(0.0, lead).chain((i..j).map(|t| (stems[k][0][t] + stems[k][1][t]) / 2.0)).collect()
                };
                let (o, g, p) = (m(2), m(4), m(5));
                let synth: Vec<f32> = (0..o.len()).map(|t| o[t] + g[t] + p[t]).collect();
                let mut st = vec![m(1), m(0), synth, m(3)];
                if sr != 44_100 {
                    let r = resample::ResampleFrac::new(sr, 44_100);
                    st = st.iter().map(|v| r.apply(v)).collect();
                }
                levels(&st, np::py_round_int(secs * 128.0 / 60.0).max(1) as usize)
            };
            assert_eq!(got.len(), 3);
            assert_eq!(store::pyjson::dumps(&got[0]), store::pyjson::dumps(&by_hand(2.0, 1.875)), "{sr} Hz, first idea");
            assert_eq!(store::pyjson::dumps(&got[1]), store::pyjson::dumps(&by_hand(6.0, 3.75)), "{sr} Hz, second idea");
            // silence, then the stems from their start (its window was empty: every level NaN)
            let early = store::pyjson::dumps(&got[2]);
            assert_eq!(early, store::pyjson::dumps(&by_hand(-0.04, 1.875)), "{sr} Hz, an idea from before the audio");
            assert!(!early.contains("NaN"), "{early}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kick_band_matches_scipy() {
        // scipy.signal.sosfilt(butter(4, [30, 150], "bandpass", fs=44100, output="sos"), impulse)[:4]
        let mut x = vec![0f32; 4];
        x[0] = 1.0;
        let y = sosfilt(&x);
        assert_eq!(y[0], 5.222889454946034e-09);
    }

    /// Loop parts by Demucs and by SC-Former (without overlap and at MSST's 2, the add-up step off and on) on real loop
    /// ideas, one JSON line per idea and way: seconds taken, the numbers and the page's label.
    /// PARTS_IDEAS=<JSON lines [path, {bpm, loop_ideas}]> SCFORMER=<scformer.onnx> PARTS_OUT=<file> PARTS_WAYS=dem,sc1,sc2
    #[cfg(feature = "ffmpeg")]
    #[test]
    #[ignore = "needs the models and tracks"]
    fn parts_compare() {
        use std::io::Write;
        let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k}"));
        let ways = env("PARTS_WAYS");
        let device = super::super::gpu::device().0;
        let cfg = demucs::Config::default();
        let sc = separate::Separator::open(Path::new(&env("SCFORMER")), device, &cfg).unwrap();
        let dem = ways.split(',').any(|w| w == "dem").then(|| separator().unwrap());
        println!("scformer on {}", sc.info().summary());
        let mut out = std::fs::OpenOptions::new().create(true).append(true).open(env("PARTS_OUT")).unwrap();
        for line in std::fs::read_to_string(env("PARTS_IDEAS")).unwrap().lines() {
            let j = crate::fail::loads(line).unwrap();
            let Json::List(l) = &j else { panic!() };
            let Json::Str(p) = &l[0] else { panic!() };
            let bpm = jkey(&l[1], "bpm").and_then(jnum).unwrap();
            let Some(Json::List(ideas)) = jkey(&l[1], "loop_ideas") else { panic!() };
            let (x, sr) = decode(p).unwrap();
            let off = super::super::grids::audio_offset(p).unwrap() as f64 / sr as f64;
            for o in ideas {
                let (ms, len_ms) = (jkey(o, "ms").and_then(jnum).unwrap(), jkey(o, "len_ms").and_then(jnum).unwrap());
                let a = ms / 1000.0 - off;
                let b = a + len_ms / 1000.0;
                let (a0, b0) = ((a - 4.0).max(0.0), (x[0].len() as f64 / sr as f64).min(b + 4.0));
                let nb = np::py_round_int((b - a) * bpm / 60.0).max(1) as usize;
                let (i, j) = pyslice(x[0].len(), (a0 * sr as f64) as i64, (b0 * sr as f64) as i64);
                let seg: [Vec<f32>; 2] = std::array::from_fn(|c| if sr == 44100 { x[c][i..j].to_vec() } else { demucs::resample::ResampleFrac::new(sr, 44100).apply(&x[c][i..j]) });
                let cut = |st: &[[Vec<f32>; 2]]| -> Vec<Vec<f32>> {
                    let k0 = ((a - a0) * 44100.0) as i64;
                    st.iter().map(|s| {
                        let (i, j) = pyslice(s[0].len(), k0, k0 + ((b - a) * 44100.0) as i64);
                        s[0][i..j].iter().zip(&s[1][i..j]).map(|(l, r)| (l + r) / 2.0).collect()
                    }).collect()
                };
                let mut write = |way: &str, secs: f64, st: &[[Vec<f32>; 2]]| {
                    let m = levels(&cut(st), nb);
                    let label = super::super::cues::parts_of(&m, super::super::cues::PartLevels::of(if way == "dem" { LoopModel::Demucs } else { LoopModel::ScFormer })).map(|l| pyjson::dumps(&l)).unwrap_or_default();
                    writeln!(out, "{{\"track\": {}, \"ms\": {ms}, \"piece\": {:.2}, \"way\": \"{way}\", \"secs\": {secs:.2}, \"m\": {}, \"parts\": {label}}}",
                             pyjson::dumps(&Json::Str(p.clone())), b0 - a0, pyjson::dumps(&m)).unwrap();
                };
                for w in ways.split(',') {
                    let t = std::time::Instant::now();
                    if w == "dem" {
                        let st = dem.as_ref().unwrap().stems(&seg, 44100, &|| false).unwrap();
                        write("dem", t.elapsed().as_secs_f64(), &st);
                        continue;
                    }
                    let overlap = w.strip_prefix("sc").unwrap().parse().ok();
                    let opt = separate::Options { add_up: false, overlap };
                    let raw = sc.stems(&seg, 44100, &demucs::SOURCES, &opt, &|| false).unwrap();
                    let secs = t.elapsed().as_secs_f64();
                    let sum = separate::addup::AddUp::new(&seg, 4).push(raw.clone());
                    write(w, secs, &raw);
                    write(&format!("{w}+"), t.elapsed().as_secs_f64(), &sum);
                }
            }
            println!("done {}", p.rsplit('/').next().unwrap());
        }
    }

    /// Prints one track's loop-part numbers (an 8-bar and a 16-bar loop at 126 BPM), to compare before and after a
    /// change to the separator, ONNX Runtime or the device (TRACK_ANALYZER_DEVICE):
    /// TRACK_ANALYZER_HOME=<folder with models/htdemucs.onnx> PARTS_TRACK=<audio file>
    /// cargo test -p app --features tf parts_numbers -- --ignored --nocapture
    #[cfg(feature = "ffmpeg")]
    #[test]
    #[ignore = "needs the Demucs model and a track"]
    fn parts_numbers() {
        let p = std::env::var("PARTS_TRACK").expect("PARTS_TRACK");
        let mut out = vec![];
        let todo = [(30000.0, 8.0 * 4.0 * 60000.0 / 126.0), (90000.0, 16.0 * 4.0 * 60000.0 / 126.0)];
        separate_parts(&p, &todo, 126.0, None, &|| false, &mut |_, j| {
            out.push(j);
            Ok(())
        })
        .unwrap();
        for j in out {
            println!("PARTS {}", store::pyjson::dumps(&j));
        }
        println!("MODEL {:?}", loop_model());
    }
}

/// analysis.check_cancel(cancel): Cancelled once the page no longer wants the answer.
fn check_cancel(cancel: &dyn Fn() -> bool) -> Result<(), Error> {
    if cancel() { Err(Error::Py(crate::web::CANCELLED.into())) } else { Ok(()) }
}
