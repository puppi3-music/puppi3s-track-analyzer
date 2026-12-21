//! The stems cache as the app runs it (2.1 stems, Phase 3; crate `stems` keeps the files): the `stems-cache`
//! command the page's jobs run, its settings (folder, limit, quality), the queue a batch resumes from, the checks
//! before a batch (the models there, free space, an estimate, the battery) and the Setup tab's numbers. A child of
//! native.rs, built with the decoder.
//!
//! - Quality: Fast = SC-Former, Best = SubRoformer (perceptual), Best+ = BS-RoFormer SW built from the user's own file;
//!   each downloaded (or added) on the Setup tab first. The stems sum to the track (the add-up step) unless asked not to.
//! - A batch never starts on its own: the queue (`stems-queue.json`) keeps what's left of one that was stopped, and
//!   Resume (`--resume`) goes on with it.
//! - Before a batch: what it would take (about 11 MB per stem and minute of audio), refused when it's more than the
//!   cache's limit (its first tracks would be deleted for its last) or would leave the drive with less than 15 GB free
//!   (below about 12 GB macOS starts deleting purgeable files, CoreML's compiled models among them).
//! - Don't disturb a set: before each track, while Traktor or Rekordbox is open, it waits (`--run-anyway` doesn't);
//!   on battery, a batch longer than the set minutes (10) asks first (`--on-battery` goes on).

use super::webread::{obj, s};
use super::*;
use demucs::Device;
use library::model_files::{SCFORMER, SUBROFORMER_P, StemModel};
use library::own_model as own;
use std::sync::atomic::Ordering;

/// A line of the answer: on stdout, or in a page's job in its log.
macro_rules! say {
    ($($t:tt)*) => {{
        let m = format!($($t)*);
        if host::job_mode() { host::log(&m) } else { println!("{m}") }
    }};
}

/// settings.json's keys
const FOLDER: &str = "stems_folder";
const LIMIT: &str = "stems_limit_gb";
const QUALITY: &str = "stems_quality";
const BATTERY: &str = "stems_battery_minutes";
const DEFAULT_LIMIT_GB: f64 = 50.0;
const DEFAULT_BATTERY_MIN: f64 = 10.0;
/// The free space a batch leaves on the drive (macOS purges below about 12 GB; docs/notes/stems.md)
pub(super) const KEEP_FREE: u64 = 15_000_000_000;
/// What a stem takes per minute of audio, float WavPack on the 2^-23 grid (check33: 10.5 MB; a little over)
const MB_PER_STEM_MINUTE: f64 = 11.0;
const QUEUE: &str = "stems-queue.json";
/// This computer's speeds: {model: {device: seconds per minute of audio}}, from Check now and every batch
const SPEED: &str = "stems-speed.json";
const GB: f64 = 1e9;

pub(super) fn fail(m: impl std::fmt::Display) -> Error {
    Error::Py(format!("SystemExit: {m}"))
}

pub(super) fn setting(k: &str) -> Option<Json> {
    store::settings::get(&tk::settings(), k).ok().flatten()
}

pub(super) fn save(k: &str, v: Option<Json>) -> Result<(), Error> {
    store::settings::save(&tk::settings(), k, v).map_err(|e| Error::Py(format!("OSError: settings.json: {e:?}")))
}

pub(super) fn number(j: &Json) -> Option<f64> {
    match j {
        Json::Int(i) => Some(*i as f64),
        Json::Float(f) => Some(*f),
        _ => None,
    }
}

fn default_folder() -> PathBuf {
    host::home().join("stems")
}

/// The cache's folder: the Setup tab's choice, else the data folder's `stems`.
pub(super) fn folder() -> PathBuf {
    match setting(FOLDER) {
        Some(Json::Str(p)) if !p.is_empty() => PathBuf::from(p),
        _ => default_folder(),
    }
}

/// The cache's limit in bytes (the Setup tab's, in GB; default 50).
pub(super) fn limit() -> u64 {
    (setting(LIMIT).as_ref().and_then(number).filter(|v| *v > 0.0).unwrap_or(DEFAULT_LIMIT_GB) * GB) as u64
}

fn battery_minutes() -> f64 {
    setting(BATTERY).as_ref().and_then(number).filter(|v| *v >= 0.0).unwrap_or(DEFAULT_BATTERY_MIN)
}

pub(super) fn cache() -> ::stems::Cache {
    ::stems::Cache::new(folder())
}

pub(super) fn gb(b: u64) -> String {
    let g = b as f64 / GB;
    if g >= 10.0 { format!("{g:.0} GB") } else if g >= 0.1 { format!("{g:.1} GB") } else { format!("{:.0} MB", b as f64 / 1e6) }
}

/// The stems' quality: which model makes them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Quality {
    Fast,
    Best,
    BestPlus,
}

const QUALITIES: [Quality; 3] = [Quality::Fast, Quality::Best, Quality::BestPlus];

impl Quality {
    fn parse(v: &str) -> Option<Quality> {
        match v {
            "fast" => Some(Quality::Fast),
            "best" => Some(Quality::Best),
            "best+" | "bestplus" => Some(Quality::BestPlus),
            _ => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Quality::Fast => "fast",
            Quality::Best => "best",
            Quality::BestPlus => "best+",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Quality::Fast => "Fast",
            Quality::Best => "Best",
            Quality::BestPlus => "Best+",
        }
    }

    /// The quality whose model is `model` (a Found's model id)
    fn of(model: &str) -> Option<Quality> {
        QUALITIES.into_iter().find(|q| q.model_id() == model)
    }

    fn model_id(self) -> &'static str {
        match self {
            Quality::Fast => SCFORMER.id,
            Quality::Best => SUBROFORMER_P.id,
            Quality::BestPlus => super::gpu::own_model().0.key,
        }
    }

    /// Its model's name, there or not (the page says what a quality that isn't ready needs)
    fn model(self) -> &'static str {
        match self {
            Quality::Fast => SCFORMER.name,
            Quality::Best => SUBROFORMER_P.name,
            Quality::BestPlus => super::gpu::own_model().0.name,
        }
    }

    /// Seconds per minute of audio before this computer's own are measured (M1 Pro, check29-33): on the GPU, on the CPU.
    fn guess(self) -> (f64, f64) {
        match self {
            Quality::Fast => (8.0, 40.0),
            Quality::Best => (50.0, 260.0),
            Quality::BestPlus => (45.0, 235.0),
        }
    }
}

/// A quality's model, ready to open.
pub(super) struct Picked {
    pub(super) name: &'static str,
    onnx: PathBuf,
    /// names the file's bytes in the cache key
    pub(super) sha: String,
    pub(super) sidecar: separate::Sidecar,
}

fn models() -> PathBuf {
    host::home().join("models")
}

/// The app's tests' model for every quality: in a stand-in build only, TRACK_ANALYZER_STEMS_MODEL names an ONNX file
/// with its sidecar beside it (crates/accel's stand-ins), taken as it is.
fn stand_in() -> Option<PathBuf> {
    if !super::stand_in_on() {
        return None;
    }
    std::env::var_os("TRACK_ANALYZER_STEMS_MODEL").map(PathBuf::from).filter(|p| p.is_file())
}

fn pinned_sha(m: &StemModel) -> String {
    m.files_sha256.iter().find(|(n, _)| *n == m.onnx).map_or(String::new(), |(_, h)| h.to_string())
}

/// The model for `q`, or why it isn't there, in words that point to the Setup tab.
pub(super) fn pick(q: Quality) -> Result<Picked, String> {
    let (name, onnx, sha) = if let Some(p) = stand_in() {
        ("stand-in", p, "stand-in".to_string())
    } else {
        match q {
            Quality::Fast | Quality::Best => {
                let m = if q == Quality::Fast { &SCFORMER } else { &SUBROFORMER_P };
                if !super::parts::stem_model_ok(m) {
                    return Err(format!("{} stems need {}: press Download next to it on the Setup tab, under \"Stems on the GPU\" (or gpu --download {}).",
                                       q.label(), m.name, m.key));
                }
                (m.name, m.path(&models()), pinned_sha(m))
            }
            Quality::BestPlus => {
                let m = super::gpu::own_model().0;
                let Some(p) = own::built(m, &models()) else {
                    return Err(format!("Best+ stems need {} built from {}: Download SW on the Setup tab, under \"Stems on the GPU\" (or gpu --download sw).",
                                       m.name, m.ckpt_name));
                };
                (m.name, p, m.onnx_sha256.to_string())
            }
        }
    };
    let sidecar = separate::Sidecar::beside(&onnx).map_err(|e| format!("{name}: {e}"))?;
    Ok(Picked { name, onnx, sha, sidecar })
}

/// The quality asked for, else the saved one, else Best when SubRoformer is there, else Fast.
pub(super) fn quality(asked: &str) -> Result<Quality, Error> {
    if !asked.is_empty() {
        return Quality::parse(asked).ok_or_else(|| fail(format!("--quality takes fast, best or best+, not {asked:?}")));
    }
    if let Some(Json::Str(v)) = setting(QUALITY)
        && let Some(q) = Quality::parse(&v)
    {
        return Ok(q);
    }
    Ok(if pick(Quality::Best).is_ok() { Quality::Best } else { Quality::Fast })
}

/// `--quality`'s value, and the model id, for the stem files Traktor already has (stemexport.rs's TkStems).
pub(super) const TRAKTOR: &str = "traktor";

/// A track's stems as the player, loop parts and exports read them: made ones in the cache, or Traktor's stem file
/// read where it is, nothing copied (stemexport.rs's remembered line-up).
pub(super) struct Found {
    /// The model's id ("sw", "subroformer-p", "scformer"), or TRAKTOR
    pub(super) model: &'static str,
    pub(super) stems: Vec<String>,
    pub(super) rate: u32,
    pub(super) samples: usize,
    /// the track file's rate (its offset, grids::audio_offset, is in its samples): `rate` for made stems; Traktor's
    /// stem file can be at another
    pub(super) track_rate: u32,
    held: Held,
    /// Folded to a stem file's four (`four`): the cache's stems each of `stems` sums (SW's other, guitar and piano are
    /// Other); empty when `stems` are the cache's own
    fold: Vec<Vec<String>>,
    /// The stems of a `stems --make` run waiting for Traktor to close (stemsmake::WAITING), not in Traktor yet
    pub(super) waiting: bool,
}

enum Held {
    Cache(::stems::Entry, ::stems::Cache),
    /// the stem file and its lead (stems::export::Source::StemFile's)
    Traktor(PathBuf, i64),
}

impl Found {
    pub(super) fn cached(model: &'static str, e: ::stems::Entry, c: ::stems::Cache) -> Found {
        Found { model, stems: e.stems.clone(), rate: e.rate, samples: e.samples, track_rate: e.rate, held: Held::Cache(e, c),
                fold: vec![], waiting: false }
    }

    /// As the four stems of a stem file (stems::export::STEM_FILE_STEMS): what a DJ app plays. Other sums every stem
    /// that isn't drums, bass or vocals, as the stem file Make stems for Traktor writes does; a stem the model doesn't
    /// make is left out. Traktor's stem file is four already.
    pub(super) fn four(mut self) -> Found {
        if matches!(self.held, Held::Traktor(..)) {
            return self;
        }
        let solo = ["drums", "bass", "vocals"];
        let (mut names, mut fold) = (vec![], vec![]);
        for n in ::stems::export::STEM_FILE_STEMS {
            let parts: Vec<String> = self.stems.iter().filter(|s| if n == "other" { !solo.contains(&s.as_str()) } else { s.as_str() == n })
                .cloned().collect();
            if !parts.is_empty() {
                names.push(n.to_string());
                fold.push(parts);
            }
        }
        self.stems = names;
        self.fold = fold;
        self
    }

    /// The cache's stems `stem` is made of: itself, or those `four` folded into it.
    fn parts(&self, stem: &str) -> Vec<String> {
        match self.stems.iter().position(|s| s == stem) {
            Some(i) if !self.fold.is_empty() => self.fold[i].clone(),
            _ => vec![stem.to_string()],
        }
    }

    /// Who made these stems and when, for the player's "made by" line: a quality of ours, its model and the time it
    /// made them (seconds since 1970); Traktor's stem file's maker (stemexport::stem_maker).
    pub(super) fn made_by(&self) -> (String, Json) {
        match &self.held {
            Held::Cache(e, _) => (Quality::of(self.model).map_or_else(|| self.model.to_string(), |q| format!("{} ({})", q.label(), q.model())),
                                  Json::Int(e.made as i64)),
            Held::Traktor(f, _) => super::stemexport::stem_maker(f),
        }
    }

    /// What tells these stems from the ones the track had before (made again with the same model, or Traktor's stem
    /// file written again): the cache entry and when it was made, or the stem file's size, date and lead. For what's
    /// kept of them in memory (webmedia.rs's stretched pieces).
    pub(super) fn version(&self) -> String {
        let v = match &self.held {
            Held::Cache(e, _) => format!("{}@{}", e.id, e.made),
            Held::Traktor(f, lead) => {
                let m = std::fs::metadata(f).ok();
                let date = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos());
                format!("{}@{date}+{lead}", m.map_or(0, |m| m.len()))
            }
        };
        if self.fold.is_empty() { v } else { v + "+four" }
    }

    /// `n` samples of `stem` from the track's sample `from` (fewer at its end), left and right.
    pub(super) fn read(&self, stem: &str, from: usize, n: usize) -> Result<[Vec<f32>; 2], String> {
        sum(self.parts(stem).iter().map(|p| self.read_one(p, from, n)))
    }

    fn read_one(&self, stem: &str, from: usize, n: usize) -> Result<[Vec<f32>; 2], String> {
        match &self.held {
            Held::Cache(e, c) => {
                let mut r = audio::Reader::open(&c.stem_file(e, stem)).map_err(|x| format!("the cached {stem} stem: {x}"))?;
                r.seek(from).map_err(|x| x.to_string())?;
                r.read(n).map_err(|x| x.to_string())
            }
            Held::Traktor(f, lead) => ::stems::export::StemFileReader::open(f, stem, *lead, self.samples, from)
                .and_then(|mut r| r.read(n)).map_err(|x| format!("Traktor's {stem} stem ({}): {x}", f.display())),
        }
    }

    /// The whole of `stem`, left and right.
    pub(super) fn whole(&self, stem: &str) -> Result<[Vec<f32>; 2], String> {
        sum(self.parts(stem).iter().map(|p| self.whole_one(p)))
    }

    fn whole_one(&self, stem: &str) -> Result<[Vec<f32>; 2], String> {
        match &self.held {
            Held::Cache(e, c) => {
                let d = audio::decode(&c.stem_file(e, stem)).map_err(|x| format!("the cached {stem} stem: {x}"))?;
                Ok([d.stereo.iter().step_by(2).copied().collect(), d.stereo.iter().skip(1).step_by(2).copied().collect()])
            }
            Held::Traktor(..) => self.read_one(stem, 0, self.samples),
        }
    }

    /// Kept longer by the cache's limit (made stems only: Traktor's aren't the cache's).
    pub(super) fn mark_used(&self) {
        if let Held::Cache(e, c) = &self.held {
            c.mark_used(e);
        }
    }
}

/// The player's words when it has no stems to play (stem_wav, webmedia's stretched stems).
pub(super) const NO_PLAYER_STEMS: &str = "Traktor has no stems for this track: Make stems for Traktor in its player first (Rekordbox makes its own on the deck).";

/// Stems added up, sample by sample (the longest's length: a stem file's last frame can run short).
fn sum(parts: impl Iterator<Item = Result<[Vec<f32>; 2], String>>) -> Result<[Vec<f32>; 2], String> {
    let mut out: Option<[Vec<f32>; 2]> = None;
    for p in parts {
        let p = p?;
        match &mut out {
            None => out = Some(p),
            Some(o) => {
                for (a, b) in o.iter_mut().zip(p) {
                    if b.len() > a.len() {
                        a.resize(b.len(), 0.0);
                    }
                    for (x, y) in a.iter_mut().zip(b) {
                        *x += y;
                    }
                }
            }
        }
    }
    out.ok_or_else(|| "no stems".to_string())
}

/// The stems loop parts and exports use for `path`, the best it has: made with the defaults (overlap 2,
/// added up) by BS-RoFormer SW, then SubRoformer; then Traktor's, lined up (Make stems' Traktor's); then SC-Former's
/// (Fast: below Traktor's, so making Fast stems never pushes Traktor's aside). Nothing is read when the track's stems
/// were never made or lined up; a file changed since they were made (a tag written, a date touched) is read once for
/// its audio id, so its stems are found again.
pub(super) fn for_parts(path: &Path) -> Option<Found> {
    let c = cache();
    let made = |models: Vec<(&'static str, String)>| {
        let audio = c.remembered_audio_id(path)?;
        models.into_iter().find_map(|(model, sha)| {
            let key = ::stems::Key { audio: audio.clone(), model: model.into(), model_sha: sha, overlap: 2, add_up: true };
            c.has(&key).map(|e| Found::cached(model, e, c.clone()))
        })
    };
    let sw = super::gpu::own_model().0;
    let mut fast = vec![(SCFORMER.id, pinned_sha(&SCFORMER))];
    if stand_in().is_some() {
        fast.insert(0, (SCFORMER.id, "stand-in".into())); // the tests' stand-in is an SC-Former
    }
    made(vec![(sw.key, sw.onnx_sha256.to_string()), (SUBROFORMER_P.id, pinned_sha(&SUBROFORMER_P))])
        .or_else(|| traktors(path))
        .or_else(|| made(fast))
}

/// What the panel's player plays for `path`: the stems the DJ app has or is about to get, always four, never the
/// cache's for their own sake (a stem the app won't play isn't worth hearing). Traktor: the stems of a `stems --make`
/// run waiting to write the track's stem file (folded to four as that file will be), else the track's stem file, lined
/// up. Rekordbox (and every other DJ app) makes its stems live on the deck and reads no stem file: none.
pub(super) fn for_player(path: &Path) -> Option<Found> {
    if !traktor_is_the_app() {
        return None;
    }
    waiting(path).or_else(|| traktors(path))
}

pub(super) fn traktor_is_the_app() -> bool {
    tk::app().map_or(true, |a| a != "rekordbox")
}

/// The stems a `stems --make` run has for `path` and is waiting to write (stemsmake::WAITING): while the run is alive
/// (it saves the list every few seconds while it waits, and after each file).
fn waiting(path: &Path) -> Option<Found> {
    let p = host::home().join(super::stemsmake::WAITING);
    let age = std::fs::metadata(&p).ok()?.modified().ok()?.elapsed().map_or(0, |d| d.as_secs());
    if age > super::stemsmake::WAITING_ALIVE_SECS {
        return None;
    }
    let j = store::pyjson::loads(&std::fs::read_to_string(&p).ok()?).ok()?;
    let want = library::text::nfc(&path.to_string_lossy());
    let Some(Json::List(l)) = field(&j, "tracks") else { return None };
    let t = l.iter().find(|t| matches!(field(t, "path"), Some(Json::Str(x)) if library::text::nfc(x) == want))?;
    let txt = |k: &str| match field(t, k) { Some(Json::Str(x)) => Some(x.clone()), _ => None };
    let key = ::stems::Key { audio: txt("audio")?, model: txt("model")?, model_sha: txt("model_sha")?,
                             overlap: match field(t, "overlap") { Some(Json::Int(n)) => *n as u32, _ => return None },
                             add_up: !matches!(field(t, "add_up"), Some(Json::Bool(false))) };
    let sw = super::gpu::own_model().0;
    let model = [sw.key, SUBROFORMER_P.id, SCFORMER.id].into_iter().find(|m| *m == key.model)?;
    let c = cache();
    let e = c.has(&key)?;
    let mut f = Found::cached(model, e, c).four();
    f.waiting = true;
    Some(f)
}

/// Traktor's stems for `path`, read where they are, when its line-up is remembered and both files are as they were.
fn traktors(path: &Path) -> Option<Found> {
    let l = super::stemexport::lined(&path.to_string_lossy())?;
    Some(Found { model: TRAKTOR, stems: ::stems::export::STEM_FILE_STEMS.iter().map(|s| s.to_string()).collect(),
                 rate: l.at.rate, samples: l.at.samples, track_rate: l.at.track_rate, held: Held::Traktor(l.stem, l.at.lead),
                 fold: vec![], waiting: false })
}

/// The panel's player (/api/stems/info): the stems it plays (for_player's), their model and quality
/// (`traktor` for Traktor's), who `made` them and when (`here`: made by a model of ours), and `lost` when they're
/// Traktor's from a stem file Traktor itself no longer links to the track (its AUDIO_ID names another or none: the
/// file was rewritten; Upkeep's Check and repair… links it back when its artist, title and length still match). `stems` null when it has none yet, with `traktor` true when Traktor has a stem file for it
/// that isn't lined up yet (the player then asks `line_up_one`), or `unfit` why it can't be (found before; neither file
/// changed), `several` the number of Traktor's stem files that could be its (Check and repair… asks which), or `gone`
/// when Traktor flags it as having stems and there's no file for it. `waiting`: a `stems --make` run's, not in Traktor
/// yet; `traktors_own`: the stem file is Traktor's own (the player offers better ones); `flag`: what the stem check
/// found wrong with Traktor's stem file for it (stemsmake::flag_of; Fix… offers what to do). `app` "rekordbox": no stems
/// row, as Rekordbox makes its stems live on the deck.
pub(super) fn stems_info(path: &str) -> Json {
    use super::stemexport::TkFound;
    if !traktor_is_the_app() {
        return obj(vec![("stems", Json::Null), ("app", s("rekordbox"))]);
    }
    match for_player(Path::new(path)) {
        Some(f) => {
            let own = matches!(&f.held, Held::Traktor(stem, _) if super::stemsmake::maker(stem) == super::stemsmake::Maker::Traktor);
            let (by, when) = f.made_by();
            let lost = match &f.held {
                Held::Traktor(stem, _) => !matches!(super::stemexport::traktor_stem_how(path), TkFound::Linked(l) if l == *stem),
                Held::Cache(..) => false,
            };
            let quality = if f.model == TRAKTOR { TRAKTOR } else { Quality::of(f.model).map_or("", |q| q.key()) };
            obj(vec![("stems", Json::List(f.stems.iter().map(|n| s(n.as_str())).collect())), ("model", s(f.model)),
                     ("quality", s(quality)),
                     ("made", obj(vec![("here", Json::Bool(f.model != TRAKTOR)), ("by", s(by)), ("when", when)])),
                     ("lost", Json::Bool(lost)), ("waiting", Json::Bool(f.waiting)), ("traktors_own", Json::Bool(own)),
                     ("flag", super::stemsmake::flag_of(path))])
        }
        None => {
            let how = super::stemexport::traktor_stem_how(path);
            let tk = match &how { TkFound::Linked(f) | TkFound::Lost(f) => Some(f.as_path()), _ => None };
            let unfit = tk.and_then(|f| super::stemexport::unfit(path, f));
            obj(vec![("stems", Json::Null), ("traktor", Json::Bool(tk.is_some() && unfit.is_none())),
                     ("unfit", unfit.map_or(Json::Null, s)),
                     ("several", if let TkFound::Several(n) = how { Json::Int(n as i64) } else { Json::Null }),
                     ("gone", Json::Bool(matches!(how, TkFound::Gone))), ("flag", super::stemsmake::flag_of(path))])
        }
    }
}

/// POST /api/stems/lineup: Traktor's stems for the track at `path` lined up with it and remembered (a second or two,
/// once; read where they are, nothing copied), as Make stems' Traktor's does for many; then `stems_info`.
pub(super) fn line_up_one(path: &str) -> Result<Json, Error> {
    let Some(f) = super::stemexport::traktor_stem(path) else {
        return Err(Error::Py("ValueError: Traktor has no stem file for this track.".into()));
    };
    // the reason as the player says it ("Traktor's stems couldn't be used: ..."): the files, not a bug
    super::stemexport::lined_up(path, &f).map_err(|e| Error::Py(format!("ValueError: {e}")))?;
    Ok(stems_info(path))
}

/// A stretch of one of the track's stems for the panel's player (/api/loop's `stem`): `start` and `len` in the DJ
/// app's time (the app's decode + the track's offset, as /api/loop cuts the track), 32-bit float WAV at the stem's
/// rate, silence where it runs past either end; a stem at a time, read up to the stretch (no more held).
pub(super) fn stem_wav(path: &str, stem: &str, start: f64, len: f64) -> Result<Vec<u8>, Error> {
    let Some(f) = for_player(Path::new(path)) else {
        return Err(Error::Py(format!("ValueError: {}", NO_PLAYER_STEMS)));
    };
    if !f.stems.iter().any(|n| n == stem) {
        return Err(Error::Py(format!("ValueError: no stem {stem:?} (it has {})", f.stems.join(", "))));
    }
    let sr = f.rate as f64;
    // the track's offset is in its own samples: at the stem's rate (Traktor's stem file can be at another)
    let off = (super::grids::audio_offset(path).map_err(Error::Py)? as f64 * sr / f64::from(f.track_rate.max(1))).round() as i64;
    let a = (start * sr).round() as i64 - off;  // the first sample in the stem
    let n = (len * sr).round().max(0.0) as usize;
    let lead = (-a).clamp(0, n as i64) as usize;
    let [l, rr] = f.read(stem, a.max(0) as usize, n - lead).map_err(|x| Error::Py(format!("RuntimeError: {x}")))?;
    f.mark_used();
    let mut data = Vec::with_capacity(n * 8);
    for i in 0..n {
        let k = i.wrapping_sub(lead);
        let (x, y) = if i >= lead && k < l.len() { (l[k], rr[k]) } else { (0.0, 0.0) };
        data.extend_from_slice(&x.to_le_bytes());
        data.extend_from_slice(&y.to_le_bytes());
    }
    Ok(float_wav(f.rate, &data))
}

/// A stereo 32-bit float WAV (format 3, with the fact chunk) around interleaved little-endian samples.
pub(super) fn float_wav(rate: u32, data: &[u8]) -> Vec<u8> {
    let mut w = Vec::with_capacity(data.len() + 58);
    let n = data.len() as u32;
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(50 + n).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&18u32.to_le_bytes());
    w.extend_from_slice(&3u16.to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 8).to_le_bytes());
    w.extend_from_slice(&8u16.to_le_bytes());
    w.extend_from_slice(&32u16.to_le_bytes());
    w.extend_from_slice(&0u16.to_le_bytes());
    w.extend_from_slice(b"fact");
    w.extend_from_slice(&4u32.to_le_bytes());
    w.extend_from_slice(&(n / 8).to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&n.to_le_bytes());
    w.extend_from_slice(data);
    w
}

/// How a batch runs, as the queue keeps it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Batch {
    pub(super) quality: Quality,
    pub(super) overlap: Option<usize>,
    pub(super) add_up: bool,
    total: usize,
    /// still to make, in order
    pub(super) paths: Vec<String>,
    /// made or found already
    done: usize,
    failed: Vec<(String, String)>,
    /// kept as the stopped batch for Resume: Make stems' batches; an export's making of its tracks' stems isn't (it
    /// leaves a stopped Make stems batch as it was, and exporting again goes on with it)
    queued: bool,
}

impl Batch {
    /// An export's making of the stems `lacking` of its tracks (the others have theirs): not queued.
    pub(super) fn for_export(mut self, lacking: Vec<String>) -> Batch {
        self.done = self.total.saturating_sub(lacking.len());
        self.paths = lacking;
        self.queued = false;
        self
    }
}

fn queue_path() -> PathBuf {
    host::home().join(QUEUE)
}

fn queue_json(b: &Batch) -> Json {
    obj(vec![
        ("quality", s(b.quality.key())),
        ("overlap", b.overlap.map_or(Json::Null, |n| Json::Int(n as i64))),
        ("add_up", Json::Bool(b.add_up)),
        ("total", Json::Int(b.total as i64)),
        ("done", Json::Int(b.done as i64)),
        ("paths", Json::List(b.paths.iter().map(s).collect())),
        ("failed", Json::List(b.failed.iter().map(|(p, e)| Json::List(vec![s(p), s(e)])).collect())),
    ])
}

fn load_queue() -> Option<Batch> {
    let j = store::pyjson::loads(&std::fs::read_to_string(queue_path()).ok()?).ok()?;
    let f = |k: &str| match &j {
        Json::Object(v) => v.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()),
        _ => None,
    };
    let strs = |v: Option<Json>| -> Vec<Json> { if let Some(Json::List(l)) = v { l } else { vec![] } };
    let text = |v: &Json| if let Json::Str(s) = v { Some(s.clone()) } else { None };
    Some(Batch {
        quality: Quality::parse(&text(&f("quality")?)?)?,
        overlap: f("overlap").as_ref().and_then(number).map(|n| n as usize),
        add_up: !matches!(f("add_up"), Some(Json::Bool(false))),
        total: f("total").as_ref().and_then(number)? as usize,
        done: f("done").as_ref().and_then(number).unwrap_or(0.0) as usize,
        paths: strs(f("paths")).iter().filter_map(text).collect(),
        failed: strs(f("failed")).into_iter().filter_map(|p| match p {
            Json::List(v) if v.len() == 2 => Some((text(&v[0])?, text(&v[1])?)),
            _ => None,
        }).collect(),
        queued: true,
    })
}

/// The stopped batch done with (a queued one: an export's leaves Make stems' as it was).
fn forget_queue(b: &Batch) {
    if b.queued {
        let _ = std::fs::remove_file(queue_path());
    }
}

fn save_queue(b: &Batch) {
    if !b.queued {
        return;
    }
    let p = queue_path();
    let tmp = p.with_extension("json.part");
    if std::fs::write(&tmp, store::pyjson::dumps(&queue_json(b))).and_then(|_| std::fs::rename(&tmp, &p)).is_err() {
        host::log(&format!("  (couldn't save {}: a stop now can't be resumed)", p.display()));
    }
}

/// On battery power now: Some(true); on mains: Some(false); None when the system won't say (a desktop, a container).
fn on_battery() -> Option<bool> {
    if cfg!(target_os = "macos") {
        let out = std::process::Command::new("pmset").args(["-g", "batt"]).output().ok()?;
        let t = String::from_utf8_lossy(&out.stdout);
        return if t.contains("'Battery Power'") { Some(true) } else if t.contains("'AC Power'") { Some(false) } else { None };
    }
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Status {
            ac: u8,
            flag: u8,
            percent: u8,
            saver: u8,
            life: u32,
            full: u32,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetSystemPowerStatus(s: *mut Status) -> i32;
        }
        let mut st = Status { ac: 255, flag: 0, percent: 0, saver: 0, life: 0, full: 0 };
        // SAFETY: a SYSTEM_POWER_STATUS to fill
        if unsafe { GetSystemPowerStatus(&mut st) } == 0 || st.flag == 128 {
            return None; // 128: no battery
        }
        return match st.ac { 0 => Some(true), 1 => Some(false), _ => None };
    }
    #[cfg(not(windows))]
    {
        let mut mains = None;
        let mut discharging = false;
        for e in std::fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
            let read = |f: &str| std::fs::read_to_string(e.path().join(f)).unwrap_or_default().trim().to_string();
            match read("type").as_str() {
                "Mains" => mains = Some(mains.unwrap_or(false) || read("online") == "1"),
                "Battery" => discharging |= read("status") == "Discharging",
                _ => {}
            }
        }
        match mains {
            Some(on) => Some(!on && discharging),
            None => discharging.then_some(true),
        }
    }
}

/// The scanned tracks (collection.db's tracks that analysed), sorted.
pub(super) fn scanned() -> Result<Vec<String>, Error> {
    let mut con = super::db()?;
    let rows = con.query("SELECT path FROM tracks WHERE type='track' AND (error IS NULL OR error LIKE 'tags:%') ORDER BY path", &[]).map_err(sql)?;
    Ok(rows.into_iter().filter_map(|mut r| match r.pop() { Some(Value::Text(p)) => Some(p), _ => None }).collect())
}

/// The tracks asked for: files, a playlist of the DJ app, or every scanned track; each once, in order, on disk.
pub(super) fn selection(ns: &Namespace) -> Result<(Vec<String>, usize), Error> {
    let mut want: Vec<String> = vec![];
    if let Json::List(l) = get(ns, "files") {
        want.extend(l.iter().filter_map(|v| if let Json::Str(p) = v { Some(crate::py_path(p)) } else { None }));
    }
    if let Some(pl) = opt_str(ns, "playlist")? {
        let mut v: Vec<String> = set_playlist_paths(&pl, opt_str(ns, "nml")?.as_deref())?.into_iter().collect();
        v.sort();
        want.extend(v);
    }
    if truthy(ns, "all") {
        want.extend(scanned()?);
    }
    let mut seen = std::collections::HashSet::new();
    want.retain(|p| seen.insert(p.clone()));
    let n = want.len();
    want.retain(|p| Path::new(p).is_file());
    Ok((want.clone(), n - want.len()))
}

/// The seconds of audio in each file, as its header says (0 when it doesn't).
pub(super) fn minutes(paths: &[String]) -> f64 {
    paths.iter().map(|p| audio::stated_seconds(Path::new(p)).ok().flatten().unwrap_or(0.0)).sum::<f64>() / 60.0
}

fn speeds() -> Vec<(String, Json)> {
    match std::fs::read_to_string(host::home().join(SPEED)).ok().and_then(|t| store::pyjson::loads(&t).ok()) {
        Some(Json::Object(v)) => v,
        _ => vec![],
    }
}

/// The seconds a minute of audio took `model` (a sidecar's id) on this computer: on the CPU, or on its GPU (the one
/// measured last); None before Check now or a batch measured it.
pub(super) fn measured(model: &str, gpu: bool) -> Option<f64> {
    let all = speeds();
    let Some((_, Json::Object(devs))) = all.iter().find(|(k, _)| k == model) else { return None };
    devs.iter().rev().find(|(d, _)| (d != "CPU") == gpu).and_then(|(_, v)| number(v))
}

/// Keeps how long a minute of audio took `model` on `device` (its label): the first measure, then a running average
/// that follows the latest (a driver or an update can change it).
pub(super) fn remember_speed(model: &str, device: &str, secs_per_minute: f64) {
    if !(secs_per_minute.is_finite() && secs_per_minute > 0.0) {
        return;
    }
    let mut all = speeds();
    let at = match all.iter().position(|(k, _)| k == model) {
        Some(i) => i,
        None => {
            all.push((model.into(), Json::Object(vec![])));
            all.len() - 1
        }
    };
    let Json::Object(devs) = &mut all[at].1 else { return };
    let was = devs.iter().position(|(d, _)| d == device);
    let v = match was.and_then(|i| number(&devs[i].1)) {
        Some(old) => 0.6 * old + 0.4 * secs_per_minute,
        None => secs_per_minute,
    };
    if let Some(i) = was {
        devs.remove(i);
    }
    devs.push((device.into(), Json::Float((v * 10.0).round() / 10.0))); // the last measured last
    // whole or not at all: the page reads it while a batch writes it (a half-written file read as empty would lose
    // the other models' speeds at the next write)
    let p = host::home().join(SPEED);
    let tmp = p.with_extension("json.part");
    if std::fs::write(&tmp, store::pyjson::dumps(&Json::Object(all))).and_then(|_| std::fs::rename(&tmp, &p)).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// How long a minute of audio takes `sep` here, timed on 20 s of tones at 44.1 kHz (10 s on the CPU), and kept.
pub(super) fn time_it(sep: &separate::Separator) -> Result<f64, String> {
    let dev = sep.info().device;
    let secs = if dev == Device::Cpu { 10.0 } else { 20.0 };
    let n = (44_100.0 * secs) as usize;
    let x: [Vec<f32>; 2] = std::array::from_fn(|c| (0..n).map(|i| {
        let t = i as f32 / 44_100.0;
        0.2 * ((110.0 + 37.0 * c as f32) * std::f32::consts::TAU * t).sin() + 0.1 * (2345.0 * std::f32::consts::TAU * t).sin()
    }).collect());
    let t = std::time::Instant::now();
    sep.separate(&x, 44_100, &separate::Options::default(), &mut |_| Ok(()), &|| false, &mut |_, _| {})?;
    let per = t.elapsed().as_secs_f64() * 60.0 / secs;
    remember_speed(&sep.sidecar.model, dev.label(), per);
    Ok(per)
}

/// The seconds a minute of audio takes with `q` on the CPU or the GPU: this computer's own once measured, else the
/// M1 Pro's.
fn speed(q: Quality, gpu: bool) -> f64 {
    let (g, c) = q.guess();
    pick(q).ok().and_then(|p| measured(&p.sidecar.model, gpu)).unwrap_or(if gpu { g } else { c })
}

fn fmt_minutes(secs: f64) -> String {
    analysis::fmt_time(secs)
}

/// `stems-cache`: no option, the cache's state; `--make` (files, `--playlist`, `--all`) or `--resume` a batch;
/// `--forget` the stopped batch; `--clear`, `--folder`, `--limit`, `--quality` (saved when given alone).
pub(super) fn command(ns: &Namespace) -> R {
    let lim = get(ns, "limit");
    if let Some(v) = number(lim) {
        set_limit(v)?;
    }
    let to = text(ns, "folder");
    if !to.is_empty() {
        move_folder(Path::new(&crate::py_path(to)))?;
    }
    if truthy(ns, "clear") {
        let n = cache().clear();
        say!("Cleared the stems cache: {} freed. Stems are made again when asked for.", gb(n));
    }
    if truthy(ns, "forget") {
        let had = std::fs::remove_file(queue_path()).is_ok();
        say!("{}", if had { "The stopped batch is forgotten: Resume has nothing to go on with." } else { "No stopped batch." });
    }
    let make = truthy(ns, "make");
    let resume = truthy(ns, "resume");
    let q = text(ns, "quality");
    if q == TRAKTOR {
        if !make || resume {
            return Err(fail("--quality traktor goes with --make: it lines up the stems Traktor already has, for the player, loop parts and exports."));
        }
        line_up_traktor(ns)?;
        print_status(&status());
        return Ok(Done::Code(ExitCode::SUCCESS));
    }
    if !q.is_empty() && !make && !resume {
        let q = quality(q)?;
        save(QUALITY, Some(s(q.key())))?;
        say!("Saved: stems are made at {} quality unless asked otherwise.", q.label());
    }
    if make || resume {
        batch(ns, resume)?;
    }
    print_status(&status());
    Ok(Done::Code(ExitCode::SUCCESS))
}

fn set_limit(v: f64) -> Result<(), Error> {
    let gone = save_settings(None, Some(v), None)?;
    say!("Saved: the stems cache keeps up to {}{}.", gb((v * GB) as u64),
         if gone == 0 { String::new() } else { format!("; the {gone} least recently used tracks' stems went to fit") });
    Ok(())
}

/// The Setup tab's choices saved (each when given): the default quality, the limit in GB (the least recently used
/// tracks' stems going at once to fit: how many) and the battery minutes.
pub(super) fn save_settings(q: Option<&str>, limit_gb: Option<f64>, battery: Option<f64>) -> Result<usize, Error> {
    if let Some(q) = q {
        let q = Quality::parse(q).ok_or_else(|| fail(format!("The quality is fast, best or best+, not {q:?}")))?;
        save(QUALITY, Some(s(q.key())))?;
    }
    if let Some(m) = battery {
        if !(0.0..=1440.0).contains(&m) {
            return Err(fail(format!("The minutes on battery are 0 to 1440, not {m}")));
        }
        save(BATTERY, (m != DEFAULT_BATTERY_MIN).then_some(Json::Float(m)))?;
    }
    let Some(v) = limit_gb else { return Ok(0) };
    if !(1.0..=100_000.0).contains(&v) {
        return Err(fail(format!("The limit is 1 to 100000 GB, not {v}")));
    }
    save(LIMIT, (v != DEFAULT_LIMIT_GB).then_some(Json::Float(v)))?;
    Ok(cache().evict((v * GB) as u64, "").len())
}

/// The cache moved to `to` (entry by entry, each whole in one place or the other) and the setting saved.
fn move_folder(to: &Path) -> Result<(), Error> {
    if !to.is_absolute() {
        return Err(fail(format!("--folder takes a full path, not {}", to.display())));
    }
    let from = folder();
    if to == from {
        say!("The stems cache is already in {}.", to.display());
        return Ok(());
    }
    if to.starts_with(&from) || from.starts_with(to) {
        return Err(fail(format!("{} and {} are inside each other: pick a folder outside the stems cache", to.display(), from.display())));
    }
    let used = cache().bytes();
    if let Some(free) = host::free_bytes(to)
        && free < used + KEEP_FREE
        && !same_drive(&from, to)
    {
        return Err(fail(format!("{} has {} free; the stems take {} and 15 GB should stay free", to.display(), gb(free), gb(used))));
    }
    std::fs::create_dir_all(to).map_err(|e| fail(format!("{}: {e}", to.display())))?;
    let moved = cache().move_to(to).map_err(fail)?;
    save(FOLDER, (to != default_folder()).then(|| s(to.display().to_string())))?;
    say!("The stems cache is now in {} ({} moved).", to.display(), gb(moved.bytes()));
    Ok(())
}

#[cfg(unix)]
fn same_drive(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let dev = |p: &Path| p.ancestors().find_map(|a| std::fs::metadata(a).ok()).map(|m| m.dev());
    dev(a).is_some() && dev(a) == dev(b)
}

#[cfg(windows)]
fn same_drive(a: &Path, b: &Path) -> bool {
    let root = |p: &Path| p.components().next().map(|c| c.as_os_str().to_ascii_lowercase());
    root(a).is_some() && root(a) == root(b)
}

/// A batch: started (`--make`) or resumed (`--resume`), checked first, then track by track.
fn batch(ns: &Namespace, resume: bool) -> Result<(), Error> {
    let b = if resume {
        let Some(b) = load_queue() else { return Err(fail("No stopped batch to resume: pick tracks and press Make stems.")) };
        say!("Resuming: {} of {} tracks left, at {} quality.", b.paths.len(), b.total, b.quality.label());
        b
    } else {
        let (paths, missing) = selection(ns)?;
        if missing > 0 {
            say!("{missing} of the tracks asked for aren't on disk; left out.");
        }
        if paths.is_empty() {
            return Err(fail("No tracks to make stems for: pick tracks in the list, or a playlist."));
        }
        new_batch(ns, paths)?
    };
    make(ns, b)
}

/// `--make --quality traktor`: the stem files Traktor already has (its own or NUO Stems') lined up with their tracks
/// (stemexport.rs's `lined_up`, remembered in traktor-stems.json), so the player, loop parts and exports read them
/// where they are: nothing is copied, no model, no disk. Tracks lined up already, or without a stem file in Traktor,
/// are left out and counted.
fn line_up_traktor(ns: &Namespace) -> Result<(), Error> {
    let (paths, missing) = selection(ns)?;
    if missing > 0 {
        say!("{missing} of the tracks asked for aren't on disk; left out.");
    }
    if paths.is_empty() {
        return Err(fail("No tracks to make stems for: pick tracks in the list, or a playlist."));
    }
    let tk = super::stemexport::TkStems::load();
    let (mut todo, mut have, mut none) = (vec![], 0usize, vec![]);
    for p in &paths {
        match tk.find(p) {
            None => none.push(library::write::path_name(p).to_string()),
            Some(f) if super::stemexport::lined(p).is_some_and(|l| l.stem == f) => have += 1,
            Some(f) => todo.push((p.clone(), f)),
        }
    }
    say!("Traktor's stems, read where they are (nothing copied): {} track{} to line up{}{}.", todo.len(), if todo.len() == 1 { "" } else { "s" },
         if have > 0 { format!(" ({have} more lined up already)") } else { String::new() },
         if none.is_empty() { String::new() } else { format!("; {} without a stem file in Traktor (Fast or Best makes theirs)", none.len()) });
    for n in &none {
        host::log(&format!("  no stem file in Traktor: {n}"));
    }
    if todo.is_empty() {
        say!("{}", if have > 0 { "Nothing to line up: every track that has stems in Traktor is lined up already." } else { "Nothing to line up." });
        return Ok(());
    }
    if truthy(ns, "dry_run") {
        say!("Dry run: nothing lined up.");
        return Ok(());
    }
    crate::workers::STOP.store(false, Ordering::SeqCst);
    crate::workers::catch_ctrl_c();
    let started = std::time::Instant::now();
    let (mut done, mut failed) = (0usize, vec![]);
    for (i, (p, f)) in todo.iter().enumerate() {
        if crate::workers::stopped() {
            break;
        }
        let name = library::write::path_name(p);
        let left = if i > 0 { started.elapsed().as_secs_f64() / i as f64 * (todo.len() - i) as f64 } else { 0.0 };
        host::progress(i, todo.len(), left);
        host::log(&format!("[{}/{}] {name}", i + 1, todo.len()));
        match super::stemexport::lined_up(p, f) {
            Ok(_) => done += 1,
            Err(e) => {
                host::log(&format!("  couldn't line it up: {e}"));
                failed.push((name.to_string(), e));
            }
        }
    }
    for (n, why) in &failed {
        say!("Skipped {n}: {why}");
    }
    if crate::workers::stopped() {
        say!("Stopped: {done} of {} tracks lined up (kept: Make stems goes on with the rest).", todo.len());
        host::exit_interrupted();
    }
    if done == 0 {
        let (n, why) = &failed[0];
        return Err(fail(format!("No stems were lined up: {} of {} tracks couldn't be (the first, {n}: {why}).", failed.len(), todo.len())));
    }
    host::progress(todo.len(), todo.len(), 0.0);
    say!("Lined up Traktor's stems for {done} track{} in {}: the player, loop parts and exports read them where they are{}.",
         if done == 1 { "" } else { "s" }, analysis::fmt_time(started.elapsed().as_secs_f64()),
         if failed.is_empty() { String::new() } else { format!("; {} skipped: see above", failed.len()) });
    Ok(())
}

/// A batch of `paths` at the command's quality, overlap and add-up (stems-export has neither of the last two: the
/// defaults).
pub(super) fn new_batch(ns: &Namespace, paths: Vec<String>) -> Result<Batch, Error> {
    let overlap = match number(get(ns, "overlap")) {
        Some(n) if (1.0..=8.0).contains(&n) => Some(n as usize),
        Some(n) => return Err(fail(format!("--overlap takes 1 to 8, not {n}"))),
        None => None,
    };
    Ok(Batch { quality: quality(text(ns, "quality"))?, overlap, add_up: !truthy(ns, "no_add_up"), total: paths.len(), paths, done: 0, failed: vec![],
                queued: true })
}

/// A batch's checks (its model there, what it takes against the cache's limit and the drive, the battery), then each of
/// its tracks that has no stems yet; the dry run stops after the checks.
pub(super) fn make(ns: &Namespace, mut b: Batch) -> Result<(), Error> {
    let picked = pick(b.quality).map_err(fail)?;
    let opt = separate::Options { add_up: b.add_up, overlap: b.overlap };
    let c = cache();
    // what's there already (each file's audio read once for its id, then remembered)
    if b.paths.len() > 20 {
        say!("Checking which of the {} tracks have their stems already…", b.paths.len());
    }
    let mut todo = vec![];
    let mut have = 0;
    for p in &b.paths {
        match ::stems::key(&c, Path::new(p), &picked.sidecar, &picked.sha, &opt) {
            Ok(k) if c.has(&k).is_some() => have += 1,
            _ => todo.push(p.clone()),
        }
    }
    let mins = minutes(&todo);
    let (device, _) = super::gpu::device();
    let gpu = device != Device::Cpu;
    let secs = mins * speed(b.quality, gpu);
    let need = (mins * picked.sidecar.stems.len() as f64 * MB_PER_STEM_MINUTE * 1e6) as u64;
    let used = c.bytes();
    let lim = limit();
    let free = host::free_bytes(&c.root);
    say!("Stems at {} quality ({}, {} stems{}): {} track{}, {} of audio{}.", b.quality.label(), picked.name, picked.sidecar.stems.len(),
         if b.add_up { "" } else { ", not added up" }, todo.len(), if todo.len() == 1 { "" } else { "s" }, fmt_minutes(mins * 60.0),
         if have > 0 { format!(" ({have} more have them already)") } else { String::new() });
    say!("About {} on disk and {} to make{}; the cache holds {} of {}, the drive has {} free.", gb(need), fmt_minutes(secs),
         if gpu { "" } else { " on the CPU" }, gb(used), gb(lim), free.map_or("an unknown amount".into(), gb));
    if todo.is_empty() {
        b.done += b.paths.len();
        b.paths.clear();
        forget_queue(&b);
        say!("Nothing to make: every track has its stems.");
        return Ok(());
    }
    if need > lim {
        return Err(fail(format!("These stems take about {}, more than the cache keeps ({}): the first tracks' stems would be deleted to make room for the last. Raise the limit on the Setup tab, or pick fewer tracks.", gb(need), gb(lim))));
    }
    let grows = (used + need).min(lim).saturating_sub(used);
    if let Some(f) = free
        && f < grows + KEEP_FREE
    {
        return Err(fail(format!("Not enough space: these stems take about {} and the drive has {} free; 15 GB should stay free (macOS starts deleting files below about 12 GB). Pick fewer tracks, lower the cache's limit or move its folder on the Setup tab.", gb(grows), gb(f))));
    }
    if truthy(ns, "dry_run") {
        say!("Dry run: nothing made.");
        return Ok(());
    }
    if !truthy(ns, "on_battery") && secs > battery_minutes() * 60.0 && on_battery() == Some(true) {
        return Err(fail(format!("On battery: these stems take about {}. Plug in, or start again and choose to go on on battery.", fmt_minutes(secs))));
    }
    b.paths = todo;
    b.done += have;
    save_queue(&b);
    run(&mut b, &picked, &opt, &c, truthy(ns, "run_anyway"))
}

/// Waits while Traktor or Rekordbox is open (so a set isn't slowed down): false when stopped while waiting.
fn wait_for_dj_app(anyway: bool) -> bool {
    if anyway {
        return true;
    }
    let mut said = false;
    while super::webwrite::running_now().unwrap_or(false) {
        if !said {
            let name = super::webread::dj_name().unwrap_or("Traktor");
            say!("{name} is open: waiting for it to close before the next track, so your set isn't slowed down. To go on now, press Stop, then Resume with \"Run anyway\".");
            said = true;
        }
        for _ in 0..50 {
            if crate::workers::stopped() {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    if said {
        say!("Closed: going on.");
    }
    true
}

fn run(b: &mut Batch, picked: &Picked, opt: &separate::Options, c: &::stems::Cache, anyway: bool) -> Result<(), Error> {
    crate::workers::STOP.store(false, Ordering::SeqCst);
    crate::workers::catch_ctrl_c();
    let (device, _) = super::gpu::device();
    let say_line = |m: &str| host::log(m);
    let cfg = super::gpu::config(device, &say_line);
    if !wait_for_dj_app(anyway) {
        host::exit_interrupted();
    }
    say!("Opening {}…", picked.name);
    let t = std::time::Instant::now();
    let sep = separate::Separator::open(&picked.onnx, device, &cfg).map_err(fail)?;
    say!("Stems: {} (opened in {:.1} s)", sep.info().summary(), t.elapsed().as_secs_f64());
    let lim = limit();
    let started = std::time::Instant::now();
    let total_min = minutes(&b.paths);
    let (mut audio_done, mut made) = (0.0f64, 0usize);
    let stopped = || crate::workers::stopped();
    while let Some(p) = b.paths.first().cloned() {
        if stopped() || !wait_for_dj_app(anyway) {
            break;
        }
        let i = b.total - b.paths.len() + 1;
        let this_min = minutes(std::slice::from_ref(&p));
        let per_min = if audio_done > 0.0 { started.elapsed().as_secs_f64() / audio_done } else { speed(b.quality, device != Device::Cpu) };
        let left = (total_min - audio_done) * per_min;
        host::progress(i - 1, b.total, left);
        host::log(&format!("[{i}/{}  ~{} left] {}", b.total, analysis::fmt_time(left), library::write::path_name(&p)));
        let t = std::time::Instant::now();
        // how far into this track, after each chunk: the page's job bar shows it live (a line ending in \r)
        let mut meter = |done: usize, all: usize| {
            if all == 0 || done >= all {
                return;
            }
            let (f, s) = (done as f64 / all as f64, t.elapsed().as_secs_f64());
            let left = if done > 0 { format!(" · ~{} left", analysis::fmt_time(s / f - s)) } else { String::new() };
            eprint!("  {}% of its stems made{left}\r", (f * 100.0).round());
        };
        let r = ::stems::make(c, Path::new(&p), &sep, &picked.sha, opt, Some(lim), &stopped, &mut meter);
        if !host::job_mode() {
            eprint!("\x1b[K"); // the meter's line cleared
        }
        match r {
            Ok(e) => {
                made += 1;
                let took = t.elapsed().as_secs_f64();
                host::log(&format!("  {} stems, {} in {took:.0} s", e.stems.len(), gb(e.bytes)));
                if this_min >= 1.0 {  // a short clip is mostly the model's fixed cost
                    remember_speed(&sep.sidecar.model, sep.info().device.label(), took / this_min);
                }
            }
            Err(_) if stopped() => break,
            Err(e) => {
                host::log(&format!("  couldn't make its stems: {e}"));
                b.failed.push((p.clone(), e));
            }
        }
        audio_done += this_min;
        b.paths.remove(0);
        b.done += 1;
        save_queue(b);
    }
    if stopped() {
        let have = b.done.saturating_sub(b.failed.len());  // `done` counts the ones that couldn't be made too
        if b.queued {
            say!("Stopped: {have} of {} tracks have their stems; Resume on the page (or stems-cache --resume) goes on with the {} left.",
                 b.total, b.paths.len());
        } else {
            say!("Stopped: {have} of {} tracks have their stems (kept); nothing exported. Export again to go on: the stems made \
                  aren't made again.", b.total);
        }
        host::exit_interrupted();
    }
    forget_queue(b);
    if made == 0 && !b.failed.is_empty() {
        let (p, e) = &b.failed[0];
        return Err(fail(format!("No stems were made: {} of {} tracks couldn't be (the first, {}: {e}).",
                                b.failed.len(), b.total, library::write::path_name(p))));
    }
    say!("Made stems for {made} track{} in {}{}; the cache holds {} of {}.", if made == 1 { "" } else { "s" }, analysis::fmt_time(started.elapsed().as_secs_f64()),
         if b.failed.is_empty() { String::new() } else { format!(" ({} couldn't be made: see above)", b.failed.len()) },
         gb(c.bytes()), gb(lim));
    Ok(())
}

/// The `stems_cache` part of /api/setup: the folder, what it holds and keeps, the drive's free space, a stopped batch
/// and each quality's model (there or not).
pub(super) fn status() -> Json {
    let c = cache();
    let entries = c.entries();
    let q = load_queue();
    obj(vec![
        ("folder", s(c.root.display().to_string())),
        ("default_folder", Json::Bool(c.root == default_folder())),
        ("bytes", Json::Int(entries.iter().map(|l| l.bytes as i64).sum())),
        ("tracks", Json::Int(entries.len() as i64)),
        ("traktor", Json::Int(super::stemexport::lined_count() as i64)),
        ("limit_gb", Json::Float(limit() as f64 / GB)),
        ("free", host::free_bytes(&c.root).map_or(Json::Null, |f| Json::Int(f as i64))),
        ("quality", s(quality("").map(|q| q.key()).unwrap_or("fast"))),
        ("battery_minutes", Json::Float(battery_minutes())),
        ("on_battery", on_battery().map_or(Json::Null, Json::Bool)),
        ("mb_per_stem_minute", Json::Float(MB_PER_STEM_MINUTE)),
        ("queue", q.map_or(Json::Null, |b| obj(vec![("left", Json::Int(b.paths.len() as i64)), ("total", Json::Int(b.total as i64)),
                                                     ("quality", s(b.quality.key()))]))),
        ("qualities", Json::List(QUALITIES.iter().map(|&q| {
            let p = pick(q);
            obj(vec![
                ("key", s(q.key())),
                ("label", s(q.label())),
                ("model", s(p.as_ref().map_or(q.model(), |p| p.name))),
                ("stems", p.as_ref().map_or(Json::Null, |p| Json::Int(p.sidecar.stems.len() as i64))),
                ("ready", Json::Bool(p.is_ok())),
                ("secs_per_minute", Json::Float(speed(q, super::gpu::device().0 != Device::Cpu))),
                ("why", p.err().map_or(Json::Null, s)),
            ])
        }).collect())),
    ])
}

fn print_status(st: &Json) {
    let f = |k: &str| match st {
        Json::Object(v) => v.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or(Json::Null),
        _ => Json::Null,
    };
    let int = |k: &str| number(&f(k)).unwrap_or(0.0);
    let folder = if let Json::Str(p) = f("folder") { p } else { String::new() };
    let n = int("tracks") as i64;
    say!("Stems cache: {n} track{}, {} of {} ({folder}){}.", if n == 1 { "" } else { "s" }, gb(int("bytes") as u64), gb((int("limit_gb") * GB) as u64),
         match f("free") { Json::Int(n) => format!("; {} free on the drive", gb(n as u64)), _ => String::new() });
    let tk = int("traktor") as i64;
    if tk > 0 {
        say!("Traktor's stems in use for {tk} track{}, read where they are (nothing copied).", if tk == 1 { "" } else { "s" });
    }
    if let Json::Object(q) = f("queue") {
        let g = |k: &str| q.iter().find(|(n, _)| n == k).and_then(|(_, v)| number(v)).unwrap_or(0.0);
        say!("A stopped batch has {} of {} tracks left: stems-cache --resume goes on with it.", g("left") as i64, g("total") as i64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SW's six as the player hears them: a stem file's four, Other summing other, guitar and piano, sample by sample.
    #[test]
    fn six_stems_play_as_four() {
        let dir = std::env::temp_dir().join(format!("four-{}", std::process::id()));
        let c = ::stems::Cache::new(&dir);
        let names: Vec<String> = ["bass", "drums", "other", "vocals", "guitar", "piano"].iter().map(|s| s.to_string()).collect();
        let stems: Vec<::stems::Stereo> = (0..6).map(|i| [vec![0.01 * (i + 1) as f32; 100], vec![-0.02 * (i + 1) as f32; 100]]).collect();
        let key = ::stems::Key { audio: "a".into(), model: "sw".into(), model_sha: "s".into(), overlap: 2, add_up: true };
        let e = c.put(&key, &names, &stems, 44_100, None).unwrap();
        let f = Found::cached("sw", e, c).four();
        assert_eq!(f.stems, ["drums", "bass", "other", "vocals"]);
        let [l, r] = f.read("other", 10, 20).unwrap();
        assert_eq!(l.len(), 20);
        assert!((l[0] - (0.03 + 0.05 + 0.06)).abs() < 1e-4 && (r[0] + (0.06 + 0.10 + 0.12)).abs() < 1e-4, "{} {}", l[0], r[0]);
        let [l, _] = f.read("drums", 0, 5).unwrap();
        assert!((l[0] - 0.02).abs() < 1e-4, "drums alone: {}", l[0]);
        assert!(f.version().ends_with("+four"), "the stretched pieces kept apart from the six's");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
