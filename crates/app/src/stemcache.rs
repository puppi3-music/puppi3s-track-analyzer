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
const KEEP_FREE: u64 = 15_000_000_000;
/// What a stem takes per minute of audio, float WavPack on the 2^-23 grid (check33: 10.5 MB; a little over)
const MB_PER_STEM_MINUTE: f64 = 11.0;
const QUEUE: &str = "stems-queue.json";
/// This computer's speeds: {model: {device: seconds per minute of audio}}, from Check now and every batch
const SPEED: &str = "stems-speed.json";
const GB: f64 = 1e9;

fn fail(m: impl std::fmt::Display) -> Error {
    Error::Py(format!("SystemExit: {m}"))
}

fn setting(k: &str) -> Option<Json> {
    store::settings::get(&tk::settings(), k).ok().flatten()
}

fn save(k: &str, v: Option<Json>) -> Result<(), Error> {
    store::settings::save(&tk::settings(), k, v).map_err(|e| Error::Py(format!("OSError: settings.json: {e:?}")))
}

fn number(j: &Json) -> Option<f64> {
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

fn gb(b: u64) -> String {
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

    fn label(self) -> &'static str {
        match self {
            Quality::Fast => "Fast",
            Quality::Best => "Best",
            Quality::BestPlus => "Best+",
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
struct Picked {
    name: &'static str,
    onnx: PathBuf,
    /// names the file's bytes in the cache key
    sha: String,
    sidecar: separate::Sidecar,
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
fn pick(q: Quality) -> Result<Picked, String> {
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
                    return Err(format!("Best+ stems need {} built from your own {}: Add it on the Setup tab, under \"Stems on the GPU\".",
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
fn quality(asked: &str) -> Result<Quality, Error> {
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

/// The stems loop parts use for `path`: the best this track has in the cache, made with the defaults (overlap 2, added
/// up): BS-RoFormer SW, then SubRoformer, then SC-Former. The model's id, the entry and the cache. Nothing is read when
/// the track's stems were never made (its audio id isn't remembered).
pub(super) fn for_parts(path: &Path) -> Option<(&'static str, ::stems::Entry, ::stems::Cache)> {
    let c = cache();
    let audio = c.known_audio_id(path)?;
    let sw = super::gpu::own_model().0;
    let mut models: Vec<(&'static str, String)> = vec![(sw.key, sw.onnx_sha256.to_string()), (SUBROFORMER_P.id, pinned_sha(&SUBROFORMER_P)),
                                                       (SCFORMER.id, pinned_sha(&SCFORMER))];
    if stand_in().is_some() {
        models.insert(0, (SCFORMER.id, "stand-in".into())); // the tests' stand-in is an SC-Former
    }
    models.into_iter().find_map(|(model, sha)| {
        let key = ::stems::Key { audio: audio.clone(), model: model.into(), model_sha: sha, overlap: 2, add_up: true };
        c.has(&key).map(|e| (model, e, c.clone()))
    })
}

/// How a batch runs, as the queue keeps it.
#[derive(Clone, Debug, PartialEq)]
struct Batch {
    quality: Quality,
    overlap: Option<usize>,
    add_up: bool,
    total: usize,
    /// still to make, in order
    paths: Vec<String>,
    /// made or found already
    done: usize,
    failed: Vec<(String, String)>,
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
    })
}

fn save_queue(b: &Batch) {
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
fn scanned() -> Result<Vec<String>, Error> {
    let mut con = super::db()?;
    let rows = con.query("SELECT path FROM tracks WHERE type='track' AND (error IS NULL OR error LIKE 'tags:%') ORDER BY path", &[]).map_err(sql)?;
    Ok(rows.into_iter().filter_map(|mut r| match r.pop() { Some(Value::Text(p)) => Some(p), _ => None }).collect())
}

/// The tracks asked for: files, a playlist of the DJ app, or every scanned track; each once, in order, on disk.
fn selection(ns: &Namespace) -> Result<(Vec<String>, usize), Error> {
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
fn minutes(paths: &[String]) -> f64 {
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
fn measured(model: &str, gpu: bool) -> Option<f64> {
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
    let p = host::home().join(SPEED);
    let _ = std::fs::write(&p, store::pyjson::dumps(&Json::Object(all)));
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
    let mut b = if resume {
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
        let ov = get(ns, "overlap");
        let overlap = match number(ov) {
            Some(n) if (1.0..=8.0).contains(&n) => Some(n as usize),
            Some(n) => return Err(fail(format!("--overlap takes 1 to 8, not {n}"))),
            None => None,
        };
        Batch { quality: quality(text(ns, "quality"))?, overlap, add_up: !truthy(ns, "no_add_up"), total: paths.len(), paths, done: 0, failed: vec![] }
    };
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
    say!("Stems at {} quality ({}, {} stems{}): {} tracks, {} of audio{}.", b.quality.label(), picked.name, picked.sidecar.stems.len(),
         if b.add_up { "" } else { ", not added up" }, todo.len(), fmt_minutes(mins * 60.0),
         if have > 0 { format!(" ({have} more have them already)") } else { String::new() });
    say!("About {} on disk and {} to make{}; the cache holds {} of {}, the drive has {} free.", gb(need), fmt_minutes(secs),
         if gpu { "" } else { " on the CPU" }, gb(used), gb(lim), free.map_or("an unknown amount".into(), gb));
    if todo.is_empty() {
        b.done += b.paths.len();
        b.paths.clear();
        let _ = std::fs::remove_file(queue_path());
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
        match ::stems::make(c, Path::new(&p), &sep, &picked.sha, opt, Some(lim), &stopped, &mut |_, _| {}) {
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
        say!("Stopped: {} of {} tracks have their stems; Resume on the page (or stems-cache --resume) goes on with the {} left.",
             b.done, b.total, b.paths.len());
        host::exit_interrupted();
    }
    let _ = std::fs::remove_file(queue_path());
    if made == 0 && !b.failed.is_empty() {
        let (p, e) = &b.failed[0];
        return Err(fail(format!("No stems were made: {} of {} tracks couldn't be (the first, {}: {e}).",
                                b.failed.len(), b.total, library::write::path_name(p))));
    }
    say!("Made stems for {made} tracks in {}{}; the cache holds {} of {}.", analysis::fmt_time(started.elapsed().as_secs_f64()),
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
    say!("Stems cache: {} tracks, {} of {} ({folder}){}.", int("tracks") as i64, gb(int("bytes") as u64), gb((int("limit_gb") * GB) as u64),
         match f("free") { Json::Int(n) => format!("; {} free on the drive", gb(n as u64)), _ => String::new() });
    if let Json::Object(q) = f("queue") {
        let g = |k: &str| q.iter().find(|(n, _)| n == k).and_then(|(_, v)| number(v)).unwrap_or(0.0);
        say!("A stopped batch has {} of {} tracks left: stems-cache --resume goes on with it.", g("left") as i64, g("total") as i64);
    }
}
