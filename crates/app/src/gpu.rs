//! The GPU layer (crate accel, through demucs) as the app sets it up (2.1 stems, stage 1-5): devices.json and the
//! WebGPU plugin in the data folder, the plugin downloaded the first time a model would use it. Linux and Windows
//! have a download (library::model_files::webgpu_source, our release asset plugin-webgpu-1); macOS has none, CoreML
//! being faster there (TRACK_ANALYZER_WEBGPU_PLUGIN still points at one). A child of native.rs.
//!
//! Stage 1-6: the device stems use (the Setup tab's Auto / CPU / GPU, saved in settings.json; an environment
//! variable wins), the device line read from devices.json without opening a model, the compiled CoreML models on
//! disk, and the `gpu` command the page's buttons run.
//!
//! Stage 2-5: the stems models (library::model_files::StemModel, release assets pinned by sha256) are downloaded only
//! by the Setup tab's Download button (`gpu --download`), which shows the download, CoreML's compiled copy and the
//! licence first; Check now opens the models already there and fetches none.
//!
//! Stage 2-6: BS-RoFormer SW has no licence, so the model is built from a checkpoint (library::own_model): the
//! user's own (`gpu --own-model FILE`, or the Setup tab's dialog, which uploads the file first: webmedia::own_upload),
//! or its uploader's copy, fetched by the user's Download (`gpu --download sw`; never rehosted by us). Check now
//! leaves it out: its first CoreML compile takes minutes, so it has its own button (`--check-own`), and one that
//! takes it away again (`--remove-own`).

use super::webread::{obj, s};
use super::*;
use demucs::{Device, accel};
use library::model_files::{self as mf, SCFORMER, SUBROFORMER_P, StemModel, WEBGPU_FOLDER, WEBGPU_VERSION};
use library::own_model::{self as own, OwnModel};

/// A line of the answer: on stdout, or in a page's job in its log (a job's stdout is only read for a JSON result).
macro_rules! say {
    ($($t:tt)*) => {{
        let m = format!($($t)*);
        if host::job_mode() { host::log(&m) } else { println!("{m}") }
    }};
}

/// settings.json's key for the Setup tab's choice: "auto", "cpu" or "gpu".
const SETTING: &str = "device";
/// Where the choice in use came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Source {
    /// TRACK_ANALYZER_DEVICE (or 2.0's TRACK_ANALYZER_DEMUCS_DEVICE): wins over the page's
    Env(&'static str),
    Saved,
    Default,
}

/// The device stems are made on and where that came from: an environment variable, else the Setup tab's choice,
/// else Auto.
pub(super) fn device() -> (Device, Source) {
    if let Some((k, d)) = Device::env_choice() {
        return (d, Source::Env(k));
    }
    match store::settings::get_str(&tk::settings(), SETTING).ok().flatten().and_then(|v| Device::parse(&v)) {
        Some(d) => (d, Source::Saved),
        None => (Device::Auto, Source::Default),
    }
}

/// The page's name for a device: "auto", "cpu" or "gpu" (this system's GPU); a GPU of another kind, only nameable
/// through the environment, by its own name ("webgpu" on a Mac).
fn choice_name(d: Device) -> &'static str {
    match d {
        Device::Auto | Device::Cpu => d.name(),
        d if d == Device::gpu() => "gpu",
        d => d.name(),
    }
}

/// Saves the Setup tab's choice (`gpu --use`): "auto" removes the setting.
pub(super) fn save_device(v: &str) -> Result<Device, Error> {
    let d = match v.trim().to_ascii_lowercase().as_str() {
        x @ ("auto" | "cpu" | "gpu") => Device::parse(x).unwrap_or(Device::Auto),
        _ => return tk::exit(format!("--use takes auto, cpu or gpu, not {v:?}")),
    };
    let val = (d != Device::Auto).then(|| Json::Str(choice_name(d).into()));
    store::settings::save(&tk::settings(), SETTING, val).map_err(|e| Error::Py(format!("OSError: settings.json: {e:?}")))?;
    Ok(d)
}

/// What the device line says before the model is opened (devices.json, the plugin's state; nothing loaded).
#[derive(Debug, PartialEq)]
pub(super) struct Line {
    /// In words, after "Stems run": "on the GPU (CoreML, Apple M1 Pro): its stems match the CPU's", "on the CPU only,
    /// as chosen", "on the CPU (slower): the GPU isn't used" (why lists why); or what happens on first use
    pub text: String,
    /// The device it names; None: not known until a model is opened
    pub device: Option<Device>,
    /// Each device passed over before it, in plain words: "WebGPU isn't used: …"
    pub why: Vec<String>,
    /// The GPU's stems against the CPU's when it was checked, in dB (None on the CPU, or bit for bit the same)
    pub db: Option<f64>,
}

/// The line for `model` on `want`: down the device order, the first that devices.json says works (or the CPU),
/// stopping at one it hasn't checked (or checked with another app version) since that one's outcome isn't known.
pub(super) fn line(model: &str, want: Device, cfg: &demucs::Config, plugin_ready: bool, plugin_download: bool) -> Line {
    let mut why = vec![];
    for dev in want.order() {
        if dev == Device::Cpu {
            let text = if !why.is_empty() { "on the CPU (slower): the GPU isn't used" } else if want == Device::Cpu { "on the CPU only, as chosen" } else { "on the CPU" };
            return Line { text: text.into(), device: Some(Device::Cpu), why, db: None };
        }
        if dev == Device::CoreMl && !cfg!(target_os = "macos") {
            why.push(format!("{} isn't used: it's only on macOS", dev.label()));
            continue;
        }
        if dev == Device::WebGpu && !plugin_ready {
            if plugin_download {
                let first = "Not used yet: the first stems made download the GPU plugin (WebGPU, about {MB} MB) and check \
                             this computer's GPU against the CPU";
                let mb = mf::webgpu_source().map_or(0, |s| s.mb);
                return Line { text: first.replace("{MB}", &mb.to_string()), device: None, why, db: None };
            }
            why.push(match &cfg.plugin_missing {
                Some(m) => format!("WebGPU isn't used: {m}"),
                None if cfg!(target_os = "macos") => "WebGPU isn't used: it has no plugin on macOS (CoreML is the GPU here)".into(),
                None => "WebGPU isn't used: its plugin isn't installed".into(),
            });
            continue;
        }
        match accel::remembered(cfg, model, dev) {
            Some(r) if !r.stale && r.ok => {
                let text = format!("on the GPU ({}, {}): its stems match the CPU's", dev.label(), r.adapter);
                return Line { text, device: Some(dev), why, db: r.snr_db };
            }
            Some(r) if !r.stale => why.push(format!("{} ({}) isn't used: {}", dev.label(), r.adapter, r.reason)),
            stale => {
                let first = if dev == Device::CoreMl && !accel::coreml_seen(model) {
                    let takes = if model == own::SW.key { "about 4 minutes" } else { "about 35-50 s" };
                    format!("the first stems made compile the model for CoreML ({takes}, once) and check it against the CPU")
                } else if dev == Device::CoreMl {
                    "the first stems made check it against the CPU (compiled for CoreML already)".into()
                } else {
                    "the first stems made check this computer's GPU against the CPU".into()
                };
                let again = if stale.is_some() { "Checked again after the update: " } else { "Not used yet: " };
                return Line { text: format!("{again}{first}"), device: None, why, db: None };
            }
        }
    }
    unreachable!("Device::order ends with the CPU")
}

/// This system's compiled CoreML models: ours (one folder per model) and macOS's own copy, each with its bytes.
/// Empty off macOS.
pub(super) fn coreml_caches() -> Vec<(PathBuf, u64)> {
    if !cfg!(target_os = "macos") {
        return vec![];
    }
    let root = accel::coreml_root();
    let mut out: Vec<(PathBuf, u64)> = std::fs::read_dir(&root).into_iter().flatten().flatten()
        .map(|e| e.path()).filter(|p| p.is_dir()).map(|p| { let n = accel::dir_bytes(&p); (p, n) }).collect();
    out.sort();
    out.extend(accel::e5rt_caches().into_iter().map(|p| { let n = accel::dir_bytes(&p); (p, n) }));
    out
}

/// The stems models the Setup tab offers, with Download: SC-Former (loop parts, Fast stems) and SubRoformer (Best stems).
const PAGE_MODELS: [&StemModel; 2] = [&SCFORMER, &SUBROFORMER_P];

/// The model loop parts use now (SC-Former once downloaded, else Demucs when it's there), for the device line.
fn loop_model() -> Option<(&'static str, &'static str)> {
    use super::parts::LoopModel;
    match super::parts::loop_model() {
        LoopModel::ScFormer => Some((SCFORMER.id, SCFORMER.name)),
        LoopModel::Demucs if super::parts::parts_available() => Some((demucs::MODEL_ID, "Demucs")),
        LoopModel::Demucs => None,
    }
}

/// A stems model as the Setup tab shows it before its Download button: the download, CoreML's compiled copy (macOS),
/// the licence, whether it's there, and how fast it is here on the device it runs on (Check now times it).
fn model_json(m: &'static StemModel, want: Device, cfg: &demucs::Config, plugin_ready: bool, plugin_download: bool) -> Json {
    let ready = super::parts::stem_model_ok(m);
    let dev = if ready { line(m.id, want, cfg, plugin_ready, plugin_download).device } else { None };
    obj(vec![
        ("key", s(m.key)),
        ("name", s(m.name)),
        ("used_for", s(m.used_for)),
        ("mb", Json::Int(m.download.mb as i64)),
        ("coreml_mb", if cfg!(target_os = "macos") { Json::Int(m.coreml_mb as i64) } else { Json::Null }),
        ("licence", s(m.licence)),
        ("licence_url", s(m.licence_url)),
        ("ready", Json::Bool(ready)),
        ("speed", speed_json(m.id, dev)),
    ])
}

/// Seconds a minute of audio takes `model` (its sidecar's name) on `dev` here, as measured (Check now, Check SW…,
/// each batch of stems); null when it hasn't been, or the device isn't known yet.
fn speed_json(model: &str, dev: Option<Device>) -> Json {
    dev.and_then(|d| super::stemcache::measured(model, d != Device::Cpu)).map_or(Json::Null, Json::Float)
}

/// A stems model Check now can open is there: a downloaded one, or Demucs (2.0's download, or the tests' stand-in).
fn any_model() -> bool {
    mf::STEM_MODELS.iter().any(|m| super::parts::stem_model_ok(m)) || super::parts::parts_available()
}

/// The model the user can add from their own checkpoint (SW), and the folder its graph ships in. The app's tests give
/// a made-up one of a few hundred bytes (TRACK_ANALYZER_OWN_GRAPH, a stand-in build only), and the URL its Download
/// fetches (TRACK_ANALYZER_OWN_URL, a file:// one).
pub(super) fn own_model() -> (&'static OwnModel, PathBuf) {
    static STAND_IN: std::sync::OnceLock<Option<(OwnModel, PathBuf)>> = std::sync::OnceLock::new();
    let made_up = STAND_IN.get_or_init(|| {
        let d = std::env::var_os("TRACK_ANALYZER_OWN_GRAPH").filter(|_| super::stand_in_on()).map(PathBuf::from)?;
        let mut m = own::stand_in(&d).ok()?;
        if let Some(u) = std::env::var_os("TRACK_ANALYZER_OWN_URL") {
            m.url = u.to_string_lossy().into_owned().leak();
        }
        Some((m, d))
    });
    match made_up {
        Some((m, d)) => (m, d.clone()),
        None => (&own::SW, host::resources().join("stems").join(own::SW.folder)),
    }
}

/// The checkpoint the page's upload takes: its name and its exact size.
pub(super) fn own_ckpt() -> (&'static str, u64) {
    let m = own_model().0;
    (m.ckpt_name, m.ckpt_size)
}

/// The own model as the Setup tab shows it: the one file accepted, the disk it takes, whether it's there, and then
/// its device line.
fn own_json(want: Device, cfg: &demucs::Config, plugin_ready: bool, plugin_download: bool) -> Json {
    let m = own_model().0;
    let ready = own::built(m, &host::home().join("models")).is_some();
    let l = ready.then(|| line(m.key, want, cfg, plugin_ready, plugin_download));
    obj(vec![
        ("key", s(m.key)),
        ("name", s(m.name)),
        ("ckpt", s(m.ckpt_name)),
        ("ckpt_size", Json::Int(m.ckpt_size as i64)),
        ("ckpt_sha256", s(m.ckpt_sha256)),
        ("source", s(m.source)),
        ("bytes", Json::Int(m.onnx_size as i64)),
        ("coreml_mb", if cfg!(target_os = "macos") { Json::Int(m.coreml_mb as i64) } else { Json::Null }),
        ("ready", Json::Bool(ready)),
        ("line", l.as_ref().map_or(Json::Null, |l| s(&l.text))),
        ("device", l.as_ref().and_then(|l| l.device).map_or(Json::Null, |d| s(d.label()))),
        ("why", Json::List(l.iter().flat_map(|l| &l.why).map(s).collect())),
        ("speed", speed_json(m.key, l.as_ref().and_then(|l| l.device))),
    ])
}

/// The `gpu` part of /api/setup: the choice and where it came from, the device line for the model loop parts use,
/// the stems models to download, the plugin (Linux, Windows) and the compiled models (macOS).
pub(super) fn status() -> Json {
    let (want, from) = device();
    let cfg = config_quiet();
    let download = mf::webgpu_source();
    let given = std::env::var_os("TRACK_ANALYZER_WEBGPU_PLUGIN").is_some();
    let ready = accel::plugin_path(&cfg).is_ok_and(|p| p.is_file());
    let lm = loop_model();
    let fetches = download.is_some() && !given;
    let l = line(lm.map_or(SCFORMER.id, |m| m.0), want, &cfg, ready, fetches);
    let caches = coreml_caches();
    let ours = accel::coreml_root();
    let (mine, macos): (Vec<_>, Vec<_>) = caches.iter().partition(|(p, _)| p.starts_with(&ours));
    let sum = |v: &[&(PathBuf, u64)]| Json::Int(v.iter().map(|x| x.1 as i64).sum());
    obj(vec![
        ("choice", s(choice_name(want))),
        ("env", match from { Source::Env(k) => s(format!("{k}={}", want.name())), _ => Json::Null }),
        ("gpu", s(Device::gpu().label())),
        ("line", s(&l.text)),
        ("device", l.device.map_or(Json::Null, |d| s(d.label()))),
        ("why", Json::List(l.why.iter().map(s).collect())),
        ("db", l.db.map_or(Json::Null, Json::Float)),
        ("min_db", Json::Float(accel::MIN_SNR_DB)),
        ("model_ready", Json::Bool(any_model())),
        ("loop_model", lm.map_or(Json::Null, |m| s(m.1))),
        ("models", Json::List(PAGE_MODELS.iter().map(|m| model_json(m, want, &cfg, ready, fetches)).collect())),
        ("own", own_json(want, &cfg, ready, fetches)),
        ("plugin", match download {
            Some(d) if !given => obj(vec![("version", s(WEBGPU_VERSION)), ("installed", Json::Bool(ready)), ("mb", Json::Int(d.mb as i64)),
                                          ("folder", s(plugin_dir().display().to_string()))]),
            _ => Json::Null,
        }),
        ("caches", if cfg!(target_os = "macos") {
            obj(vec![("ours", sum(&mine)), ("macos", sum(&macos)),
                     ("folders", Json::List(caches.iter().map(|(p, _)| s(p.display().to_string())).collect()))])
        } else { Json::Null }),
    ])
}

/// `config` without the download (drawing the page or the `gpu` line fetches nothing).
fn config_quiet() -> demucs::Config {
    demucs::Config {
        devices_json: Some(host::home().join("devices.json")),
        plugin_dir: Some(plugin_dir()),
        plugin_missing: None,
        app_version: super::webjobs::installed_version().unwrap_or_default(),
        say: Some(host::log),
        recheck: false,
    }
}

/// The `gpu` command: no option prints the device line, the stems models, the plugin and the compiled models;
/// `--download` fetches a stems model (its size, CoreML's copy and licence said first), `--use` saves the choice,
/// `--check` opens each stems model that's there as stems would (fetching the plugin first, never a model) and says
/// the device it got, `--clear-cache` deletes the compiled CoreML models. `--own-model`, `--check-own` and
/// `--remove-own`: the model built from the user's own file.
pub(super) fn command(ns: &Namespace) -> R {
    let key = text(ns, "download");
    if key == own_model().0.key {
        download_own()?;
    } else if !key.is_empty() {
        let m = StemModel::by_key(key).ok_or_else(|| Error::Py(format!("SystemExit: no stems model called {key}")))?;
        say!("{}", about(m));
        let p = download(m, &|l: &str| host::log(l)).map_err(|e| Error::Py(format!("SystemExit: {e}")))?;
        say!("{}: downloaded into {}.", m.name, p.parent().unwrap_or(&p).display());
    }
    if truthy(ns, "remove_own") {
        remove_own()?;
    }
    let file = text(ns, "own_model");
    if !file.is_empty() {
        add_own(Path::new(file), false)?;
    }
    let v = text(ns, "use");
    if !v.is_empty() {
        let d = save_device(v)?;
        say!("Saved: stems use {}.", match d { Device::Auto => "Auto (the GPU when it works, else the CPU)".to_string(),
            Device::Cpu => "the CPU only".into(), d => format!("the GPU ({})", d.label()) });
        if let (_, Source::Env(k)) = device() {
            say!("{k} is set, and wins over the saved choice while it is.");
        }
    }
    if truthy(ns, "clear_cache") {
        clear_caches()?;
    }
    let mut warned = vec![];
    if truthy(ns, "check") {
        warned.extend(check()?);
    }
    if truthy(ns, "check_own") {
        warned.extend(check_own()?);
    }
    // a page's job reads its stdout for a JSON result only: the Setup tab shows the rest itself
    if !host::job_mode() {
        print_status(&status());
    } else if !warned.is_empty() {
        super::print_json(&obj(vec![("warning", s(warned.join(" ")))]));
    }
    Ok(Done::Code(ExitCode::SUCCESS))
}

fn clear_caches() -> Result<(), Error> {
    let caches = coreml_caches();
    if caches.is_empty() {
        say!("No compiled models to clear{}.", if cfg!(target_os = "macos") { "" } else { " (only macOS keeps them)" });
        return Ok(());
    }
    let mut freed = 0;
    for (p, n) in &caches {
        match std::fs::remove_dir_all(p) {
            Ok(()) => freed += n,
            Err(e) => host::log(&format!("  couldn't delete {}: {e}", p.display())),
        }
    }
    let sw = own::built(own_model().0, &host::home().join("models")).map_or("", |_| "; SW about 4 minutes");
    say!("Cleared the compiled models: {} freed. The next stems made compile again (about 35-50 s per model{sw}, once).", mb(freed));
    Ok(())
}

/// A stems model's download, compiled copy (macOS) and licence, in one sentence: said before it's fetched.
fn about(m: &StemModel) -> String {
    let coreml = if cfg!(target_os = "macos") { format!(", then CoreML compiles a copy of about {} the first time it's used", mb(m.coreml_mb as u64 * 1_000_000)) } else { String::new() };
    format!("{} ({}): a {} MB download{coreml}. Licence: {} ({}).", m.name, m.used_for, m.download.mb, m.licence, m.licence_url)
}

/// appcmds::no_curl's words when curl is missing for a stems model.
const CURL_AGAIN_MODEL: (&str, &str) = ("Stems on the GPU", "Download on the Setup tab");

/// `m` downloaded into the models folder (tflib::install: the zip's sha256 checked, unpacked whole or not at all),
/// each unpacked file then checked against its pin (a mismatch deletes the folder), and its other versions' folders
/// (`scformer-<n>`) removed. Already there: nothing fetched. Ok: the ONNX file.
pub(super) fn download(m: &'static StemModel, log: &dyn Fn(&str)) -> Result<PathBuf, String> {
    let models = host::home().join("models");
    if !super::parts::stem_model_ok(m) {
        super::tflib::install(&m.download, &models, m.folder, m.name, CURL_AGAIN_MODEL, log)?;
        if !super::parts::stem_model_ok(m) {
            let _ = std::fs::remove_dir_all(models.join(m.folder));
            return Err(format!("{}'s unpacked files aren't the expected ones; deleted, try again", m.name));
        }
    }
    let base = m.folder.rsplit_once('-').map_or(m.folder, |(b, _)| b);
    for e in std::fs::read_dir(&models).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let version = name.strip_prefix(base).and_then(|r| r.strip_prefix('-'));
        if name != m.folder && version.is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())) && e.path().is_dir() {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    Ok(m.path(&models))
}

/// `gpu --check`: each stems model in use (the downloaded ones; Demucs only while loop parts use it) opened on the
/// chosen device as stems open it, each GPU checked against the CPU again whatever devices.json says (`recheck`: a GPU
/// that failed once, even during a run, is tried again here, and the new outcome remembered), and timed;
/// `report` says each in words. None there: said, with the button to press. Ok: the warnings for the page (a GPU
/// passed over).
fn check() -> Result<Vec<String>, Error> {
    let log = |m: &str| host::log(m);
    let (want, from) = device();
    let fail = |e: String| Error::Py(format!("SystemExit: {e}"));
    let models = host::home().join("models");
    let mut warned = vec![];
    let mut opened = 0;
    if any_model() {
        say!("This check {WHAT_A_CHECK_DOES}");
    }
    for m in mf::STEM_MODELS.iter().filter(|m| super::parts::stem_model_ok(m)) {
        checking(m.name, m.id, want, "about 35-50 s");
        let t = std::time::Instant::now();
        let cfg = demucs::Config { recheck: true, ..config(want, &log) };
        let sep = with_clock(|| separate::Separator::open(&m.path(&models), want, &cfg)).map_err(fail)?;
        let secs = t.elapsed().as_secs_f64();
        // how long a minute of audio takes here, for the stems cache's estimates (stemcache.rs)
        let per = timed(&sep).map_err(fail)?;
        warned.extend(report(m.name, &sep.info(), secs, Some(per), want, from));
        opened += 1;
    }
    if super::parts::parts_available() && super::parts::loop_model() == super::parts::LoopModel::Demucs {
        let p = super::parts::demucs_model(&log).map_err(fail)?;
        checking("Demucs", demucs::MODEL_ID, want, "about 35-50 s");
        let t = std::time::Instant::now();
        let cfg = demucs::Config { recheck: true, ..config(want, &log) };
        let sep = with_clock(|| demucs::Separator::open(&p, want, &cfg)).map_err(fail)?;
        warned.extend(report("Demucs", &sep.info(), t.elapsed().as_secs_f64(), None, want, from));
        opened += 1;
    }
    if opened == 0 {
        return Err(fail(format!("No stems model is downloaded yet. Download {} first: Download on the Setup tab, under \"Stems on the GPU\" (or gpu --download {}).", SCFORMER.name, SCFORMER.key)));
    }
    // what this check leaves out, and how to check it
    let page = host::job_mode();
    let mut left = vec![];
    for m in PAGE_MODELS.iter().filter(|m| !super::parts::stem_model_ok(m)) {
        left.push(if page { format!("{} (not downloaded yet: Download {} under \"Stems on the GPU\")", m.name, m.name) }
                  else { format!("{} (not downloaded yet: gpu --download {})", m.name, m.key) });
    }
    let o = own_model().0;
    if own::built(o, &models).is_some() {
        let first = if first_compile(o.key, want) { ", about 4 minutes the first time" } else { "" };
        left.push(format!("{} ({} checks it{first})", o.name, if page { "Check SW…" } else { "gpu --check-own" }));
    }
    if !left.is_empty() {
        say!("Not checked here: {}.", left.join("; "));
    }
    Ok(warned)
}

/// CoreML compiles `id` when it's opened: macOS, a device that tries CoreML, and this program hasn't had it compiled
/// (accel::coreml_seen; a copy macOS deleted since, accel says itself).
fn first_compile(id: &str, want: Device) -> bool {
    cfg!(target_os = "macos") && matches!(want, Device::Auto | Device::CoreMl) && !accel::coreml_seen(id)
}

/// What Check now and Check SW… do, said first: the job's log then starts with it.
const WHAT_A_CHECK_DOES: &str = "makes sure stems come out right on the GPU: the model runs a short test sound on the GPU \
    and on the CPU, and the GPU is used only when their stems match. Then it's timed, for Make stems' estimates. Nothing \
    in your library changes.";

/// The line said before a model is opened, with how long CoreML's compile takes when one is due.
fn checking(name: &str, id: &str, want: Device, takes: &str) {
    let on = if want == Device::Auto { "Auto" } else { want.label() };
    if first_compile(id, want) {
        say!("Checking {name} on {on}. First, macOS compiles it for this Mac's GPU ({takes}, once)…");
    } else {
        say!("Checking {name} on {on}…");
    }
}

/// `f` with a clock on the terminal ("  0:42 so far", from 3 s on, rewritten in place and cleared after); a page's job
/// has its own clock. A line said meanwhile starts at the line's beginning and is longer, so it covers the clock.
fn with_clock<T>(f: impl FnOnce() -> T) -> T {
    use std::io::IsTerminal;
    if host::job_mode() || !std::io::stderr().is_terminal() {
        return f();
    }
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|sc| {
        sc.spawn(|| {
            let t = std::time::Instant::now();
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(250));
                let s = t.elapsed().as_secs();
                if s >= 3 {
                    eprint!("  {}:{:02} so far\r", s / 60, s % 60);
                }
            }
            eprint!("\x1b[K");
        });
        let r = f();
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        r
    })
}

/// `sep` timed on test sound, said first (how long a minute of audio takes it here: stemcache::time_it).
fn timed(sep: &separate::Separator) -> Result<f64, String> {
    say!("  Timing it on {} s of test sound…", if sep.info().device == Device::Cpu { 10 } else { 20 });
    with_clock(|| super::stemcache::time_it(sep))
}

/// What a check found, in words: whether the model runs on the GPU (and if not, why, from the first device passed
/// over: the system's GPU), how fast it is here (`per`: seconds per minute of audio), and the numbers behind it.
/// Some: the warning for the page, when a GPU was passed over that the choice would have used.
fn report(name: &str, info: &accel::DeviceInfo, opened: f64, per: Option<f64>, want: Device, from: Source) -> Option<String> {
    let mut warn = None;
    if info.device != Device::Cpu {
        say!("✓ {name} runs on the GPU ({}, {}): its stems match the CPU's.", info.device.label(), info.adapter);
    } else if want == Device::Cpu {
        say!("{name} runs on the CPU only, {}.", match from { Source::Env(k) => format!("as {k}=cpu says"), _ => "as chosen".into() });
    } else if let Some((d, why)) = info.fallbacks.first() {
        let w = format!("{name} doesn't use the GPU ({}): {why}. It runs on the CPU, which is slower.", d.label());
        say!("✗ {w}");
        warn = Some(w);
    } else {
        say!("{name} runs on the CPU: there's no GPU it can use here.");
    }
    if let Some(per) = per {
        say!("  Speed on this computer: about {per:.0} s per minute of audio (a 6-minute track: {}). Make stems' time estimates use it.",
             about_secs(per * 6.0));
    }
    say!("  Details: {}; opened in {opened:.1} s.", info.summary());
    warn
}

/// A time in words for a sentence: "about 25 s", "about a minute", "about 4 minutes".
fn about_secs(x: f64) -> String {
    if x < 50.0 {
        format!("about {} s", ((x / 5.0).round() * 5.0).max(5.0))
    } else if x < 90.0 {
        "about a minute".into()
    } else {
        format!("about {} minutes", (x / 60.0).round())
    }
}

/// `gpu --own-model FILE`: the model built from the user's checkpoint into the models folder (library::own_model: the
/// file is checked first, only read, and free to go afterwards). Ctrl-C (Stop on the page) leaves nothing half-done.
fn add_own(file: &Path, downloaded: bool) -> Result<(), Error> {
    let (m, graph) = own_model();
    crate::workers::STOP.store(false, std::sync::atomic::Ordering::SeqCst);
    crate::workers::catch_ctrl_c();
    let t = std::time::Instant::now();
    let total = (m.ckpt_size + m.onnx_size) as f64;
    let mut said = 0; // tenths
    let built = own::build(m, file, &graph, &host::home().join("models"), &mut |stage, done, _| {
        let (before, what) = if stage == "checking" { (0, format!("Checking that it's {}", m.ckpt_name)) }
            else { (m.ckpt_size, "Writing the model".into()) };
        let at = (before + done) as f64 / total;
        let tenth = (at * 10.0) as usize;
        if tenth > said {
            said = tenth;
            let left = t.elapsed().as_secs_f64() * (1.0 - at) / at;
            host::progress(tenth * 10, 100, left);
            host::log(&format!("[{}/100  ~{} left] {what}", tenth * 10, analysis::fmt_time(left)));
        }
        !crate::workers::stopped()
    });
    if crate::workers::stopped() && built.as_ref().is_err_and(|e| e == own::STOPPED) {
        // Download's copy goes, built or not (download_own can't: this ends the process), so 700 MB aren't left
        // unseen in the models folder
        if downloaded {
            let _ = std::fs::remove_file(file);
        }
        host::exit_interrupted();
    }
    let p = built.map_err(|e| Error::Py(format!("SystemExit: {e}")))?;
    say!("{}: added in {}.{}", m.name, p.parent().unwrap_or(&p).display(), if downloaded { "" } else { " Your own file isn't needed any more." });
    Ok(())
}

/// `gpu --download sw`: the own model's checkpoint fetched from its uploader's page (OwnModel::url, pinned to one
/// commit) into the models folder, built as `--own-model` builds it (its size and sha256 checked first), then deleted,
/// built or not (stopped while building too: `add_own`). Stopped while it downloads: the `.part` stays, and Download
/// goes on from there.
fn download_own() -> Result<(), Error> {
    let m = own_model().0;
    let fail = |e: String| Error::Py(format!("SystemExit: {e}"));
    let models = host::home().join("models");
    if own::built(m, &models).is_some() {
        say!("{} is added already: nothing to download.", m.name);
        return Ok(());
    }
    std::fs::create_dir_all(&models).map_err(|e| fail(format!("{}: {e}", models.display())))?;
    let ckpt = models.join(m.ckpt_name);
    let part = models.join(format!("{}.part", m.ckpt_name));
    let have = [&ckpt, &part].iter().map(|p| p.metadata().map_or(0, |x| x.len())).max().unwrap_or(0).min(m.ckpt_size);
    let need = m.ckpt_size - have + m.onnx_size + 500_000_000;
    if let Some(free) = host::free_bytes(&models).filter(|f| *f < need) {
        return Err(fail(format!("{} needs {} free on the drive with {} ({} free): free some space, then press Download again.",
                                m.name, mb(need), models.display(), mb(free))));
    }
    say!("{}: a {} download from {} (its uploader's page; the model comes with no licence), then the app builds its \
          model from it ({} on disk) and deletes the download.", m.name, mb(m.ckpt_size), m.source, mb(m.onnx_size));
    if ckpt.metadata().map_or(0, |x| x.len()) != m.ckpt_size {
        say!("Step 1 of 2: downloading {}…", m.ckpt_name);
        let host_name = library::model_files::url_host(m.url).to_string();
        match super::appcmds::fetch_or_unreachable(m.url, &ckpt) {
            super::appcmds::Fetched::Yes => {}
            super::appcmds::Fetched::Unreachable => return Err(fail(format!(
                "couldn't reach {host_name}: check the internet connection, then press Download again (it goes on where it stopped)."))),
            super::appcmds::Fetched::No => return Err(fail(super::appcmds::no_curl("Stems on the GPU", "Download SW on the Setup tab").unwrap_or_else(|| format!(
                "couldn't download {} from {}: press Download again (it goes on where it stopped).", m.ckpt_name, m.source)))),
        }
    }
    say!("Step 2 of 2: building the model from it…");
    let r = add_own(&ckpt, true);
    let _ = std::fs::remove_file(&ckpt);
    if r.is_ok() {
        say!("The download is deleted: the model doesn't need it.");
    }
    r
}

/// `gpu --check-own`: the own model opened on the chosen device as stems would open it, each GPU checked against the
/// CPU again whatever devices.json says (as `check`).
fn check_own() -> Result<Vec<String>, Error> {
    let log = |m: &str| host::log(m);
    let m = own_model().0;
    let fail = |e: String| Error::Py(format!("SystemExit: {e}"));
    let p = own::built(m, &host::home().join("models")).ok_or_else(|| fail(format!(
        "{} isn't added yet: Download SW on the Setup tab, under \"Stems on the GPU\" (or gpu --download sw).", m.name)))?;
    let (want, from) = device();
    say!("This check {WHAT_A_CHECK_DOES}");
    checking(m.name, m.key, want, "about 4 minutes, up to 11 GB of memory");
    let t = std::time::Instant::now();
    // checked again whatever devices.json says, as Check now does (the page's dialog asks first: it's the heavy one)
    let cfg = demucs::Config { recheck: true, ..config(want, &log) };
    let sep = with_clock(|| separate::Separator::open(&p, want, &cfg)).map_err(fail)?;
    let secs = t.elapsed().as_secs_f64();
    let per = timed(&sep).map_err(fail)?;
    Ok(report(m.name, &sep.info(), secs, Some(per), want, from).into_iter().collect())
}

/// `gpu --remove-own`: the built model and our compiled copy of it deleted (macOS's own copy isn't kept per model:
/// Clear compiled models takes it).
fn remove_own() -> Result<(), Error> {
    let m = own_model().0;
    let mut freed = own::remove(m, &host::home().join("models")).map_err(|e| Error::Py(format!("SystemExit: {e}")))?;
    let compiled = accel::coreml_root().join(m.key);
    if cfg!(target_os = "macos") && compiled.is_dir() {
        let n = accel::dir_bytes(&compiled);
        std::fs::remove_dir_all(&compiled).map_err(|e| Error::Py(format!("OSError: {}: {e}", compiled.display())))?;
        freed = Some(freed.unwrap_or(0) + n);
    }
    match freed {
        Some(n) => say!("{}: removed, {} freed. Your own file wasn't touched.", m.name, mb(n)),
        None => say!("{} isn't added: nothing to remove.", m.name),
    }
    Ok(())
}

fn mb(b: u64) -> String {
    if b >= 1_000_000_000 { format!("{:.1} GB", b as f64 / 1e9) } else { format!("{} MB", b.div_ceil(1_000_000)) }
}

fn print_status(st: &Json) {
    let g = |k: &str| match st { Json::Object(v) => v.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone()).unwrap_or(Json::Null), _ => Json::Null };
    let str_ = |j: Json| if let Json::Str(x) = j { x } else { String::new() };
    let choice = str_(g("choice"));
    let from = match g("env") { Json::Str(e) => format!(" (from {e})"), _ => String::new() };
    let known = |j: &Json| !matches!(j, Json::Null);
    let db = match g("db") { Json::Float(d) => format!(" ({d:.1} dB against the CPU's)"), _ => String::new() };
    let line = str_(g("line"));
    println!("{}", if known(&g("device")) { format!("Stems run {line}{db}.") } else { format!("Stems: {line}.") });
    if let Json::List(w) = g("why") {
        for x in w {
            println!("  {}", str_(x));
        }
    }
    // seconds per minute of audio, as Check now measured it, in words
    let speed = |j: Option<&Json>| match j {
        Some(Json::Float(per)) => format!(" About {per:.0} s per minute of audio here (a 6-minute track: {}).", about_secs(per * 6.0)),
        _ => String::new(),
    };
    let field = |o: &Json, k: &str| match o { Json::Object(v) => v.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone()), _ => None };
    let models = host::home().join("models");
    let rows = match g("models") { Json::List(v) => v, _ => vec![] };
    for m in mf::STEM_MODELS {
        let ready = super::parts::stem_model_ok(m);
        if ready {
            let row = rows.iter().find(|r| field(r, "key") == Some(Json::Str(m.key.into())));
            println!("{} ({}): downloaded in {}.{}", m.name, m.used_for, models.join(m.folder).display(), speed(row.and_then(|r| field(r, "speed")).as_ref()));
        } else if PAGE_MODELS.iter().any(|p| p.key == m.key) {
            println!("{} Not downloaded yet: gpu --download {}", about(m), m.key);
        }
    }
    let m = own_model().0;
    let o = g("own");
    if let Json::Object(_) = o {
        match field(&o, "line").map(str_).filter(|l| !l.is_empty()) {
            Some(l) if field(&o, "device").is_some_and(|d| known(&d)) => println!("{} (Best+): added in {}. Runs {l}.{}", m.name,
                models.join(m.folder).display(), speed(field(&o, "speed").as_ref())),
            Some(l) => println!("{} (Best+): added in {}. {l}.", m.name, models.join(m.folder).display()),
            None => println!("{}: not added. Download it: gpu --download sw ({} from {}, its uploader's page; the model comes with no licence), or with your own {}: gpu --own-model FILE",
                             m.name, mb(m.ckpt_size), m.source, m.ckpt_name),
        }
    }
    println!("Device: {choice}{from}. Change it with: gpu --use auto|cpu|gpu");
    if let Json::Object(p) = g("plugin") {
        let installed = p.iter().any(|(k, v)| k == "installed" && *v == Json::Bool(true));
        println!("GPU plugin (WebGPU {WEBGPU_VERSION}): {}", if installed { format!("installed in {}", plugin_dir().display()) }
                 else { "not downloaded yet (install webgpu, or on first use)".into() });
    }
    if let Json::Object(c) = g("caches") {
        let n = |k: &str| c.iter().find(|(x, _)| x == k).map_or(0, |(_, v)| if let Json::Int(i) = v { *i as u64 } else { 0 });
        println!("Compiled models: {} (ours {}, macOS's copy {}). Clear them with: gpu --clear-cache", mb(n("ours") + n("macos")), mb(n("ours")), mb(n("macos")));
    }
}

fn plugins() -> PathBuf {
    host::home().join("plugins")
}

/// Where this version of the plugin is unpacked: `<data>/plugins/webgpu-0.6.0/`.
pub(super) fn plugin_dir() -> PathBuf {
    plugins().join(WEBGPU_FOLDER)
}

/// The plugin is in the data folder (its folder only appears once every file is unpacked).
pub(super) fn plugin_installed() -> bool {
    plugin_dir().join(demucs::PLUGIN_FILE).is_file()
}

/// accel's settings for a model opened on `device`. When `device` would try WebGPU before the CPU and this system
/// has a plugin download that isn't there yet, it's downloaded first; a failed download becomes the reason WebGPU is
/// passed over (the CPU is used), and the next open tries again.
pub(super) fn config(device: Device, log: &dyn Fn(&str)) -> demucs::Config {
    let mut cfg = demucs::Config {
        devices_json: Some(host::home().join("devices.json")),
        plugin_dir: Some(plugin_dir()),
        plugin_missing: None,
        app_version: super::webjobs::installed_version().unwrap_or_default(),
        say: Some(host::log),
        recheck: false,
    };
    if mf::webgpu_source().is_none() && cfg!(target_os = "macos") {
        cfg.plugin_missing = Some("it has no plugin on macOS (CoreML is the GPU here)".into());
    }
    if wants_plugin(device, mf::webgpu_source().is_some(), std::env::var_os("TRACK_ANALYZER_WEBGPU_PLUGIN").is_some(), plugin_installed())
        && let Err(e) = fetch_plugin(log)
    {
        log(&format!("  WebGPU plugin: {e}"));
        cfg.plugin_missing = Some(format!("the WebGPU plugin couldn't be downloaded ({e})"));
    }
    cfg
}

/// The plugin should be fetched: there's a download for this system, no plugin given by hand or already there, and
/// `device` doesn't start on the CPU (a forced CPU is all that's tried).
fn wants_plugin(device: Device, has_download: bool, given: bool, installed: bool) -> bool {
    has_download && !given && !installed && device.order().first() != Some(&Device::Cpu)
}

/// appcmds::no_curl's words when curl is missing for the plugin: who downloads it, and the button to press again.
const CURL_AGAIN: (&str, &str) = ("Stems on the GPU", "Download plugin on the Setup tab");

/// This system's plugin download unpacked into `plugin_dir()` (tflib::install: sha256 checked, nothing half-done
/// left), then other versions' folders removed.
pub(super) fn fetch_plugin(log: &dyn Fn(&str)) -> Result<(), String> {
    let Some(src) = mf::webgpu_source() else {
        return Err("there's no WebGPU plugin download for this system".into());
    };
    super::tflib::install(src, &plugins(), WEBGPU_FOLDER, &format!("the GPU plugin (WebGPU {WEBGPU_VERSION})"), CURL_AGAIN, log)?;
    for e in std::fs::read_dir(plugins()).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("webgpu-") && name != WEBGPU_FOLDER && e.path().is_dir() {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_fetched_only_when_webgpu_could_be_tried() {
        for d in [Device::Auto, Device::WebGpu, Device::CoreMl] {
            assert!(wants_plugin(d, true, false, false), "{d:?}");
        }
        assert!(!wants_plugin(Device::Cpu, true, false, false));
        assert!(!wants_plugin(Device::Auto, false, false, false), "no download for this system (macOS)");
        assert!(!wants_plugin(Device::Auto, true, true, false), "TRACK_ANALYZER_WEBGPU_PLUGIN given");
        assert!(!wants_plugin(Device::Auto, true, false, true), "already there");
    }

    /// The device line from devices.json alone: what's remembered working, a GPU passed over with its reason, one not
    /// checked yet (or checked by another app version) stopping the guess, a forced CPU, and the plugin not there yet.
    #[test]
    fn device_line() {
        let d = std::env::temp_dir().join(format!("djta-gpu-line-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let cfg = demucs::Config { devices_json: Some(d.join("devices.json")), app_version: "2.1.0".into(), ..Default::default() };
        let entry = |ok: bool, reason: &str, app: &str| format!(
            r#"{{"ok": {ok}, "snr_db": {}, "reason": "{reason}", "adapter": "Some GPU", "sha": "x", "fingerprint": "y", "app": "{app}"}}"#,
            if ok { "89.0" } else { "null" });
        let write = |coreml: &str, webgpu: &str| std::fs::write(d.join("devices.json"),
            format!(r#"{{"htdemucs": {{"coreml": {coreml}, "webgpu": {webgpu}}}}}"#)).unwrap();
        let mac = cfg!(target_os = "macos");
        let gpu = Device::gpu();

        // nothing remembered: the first use tells (the plugin's download named where there is one)
        let l = line("htdemucs", Device::Auto, &cfg, !mac, false);
        assert_eq!(l.device, None);
        assert!(l.text.starts_with("Not used yet: "), "{}", l.text);
        let l = line("htdemucs", Device::WebGpu, &cfg, false, true);
        assert!(l.device.is_none() && l.text.contains("download the GPU plugin"), "{}", l.text);
        assert_eq!(line("htdemucs", Device::Cpu, &cfg, true, true), Line { text: "on the CPU only, as chosen".into(), device: Some(Device::Cpu), why: vec![], db: None });

        // this system's GPU remembered working
        write(&entry(true, "", "2.1.0"), &entry(true, "", "2.1.0"));
        let l = line("htdemucs", gpu, &cfg, true, false);
        assert_eq!((l.text.as_str(), l.device, l.db), (format!("on the GPU ({}, Some GPU): its stems match the CPU's", gpu.label()).as_str(), Some(gpu), Some(89.0)));
        // checked by another version: checked again on the next use
        write(&entry(true, "", "2.0.9"), &entry(true, "", "2.0.9"));
        assert!(line("htdemucs", gpu, &cfg, true, false).text.starts_with("Checked again after the update: "));

        // both GPUs failed: the CPU, with each reason
        let bad = entry(false, "its stems didn't match the CPU's", "2.1.0");
        write(&bad, &bad);
        let l = line("htdemucs", Device::Auto, &cfg, true, false);
        assert_eq!((l.device, l.text.as_str()), (Some(Device::Cpu), "on the CPU (slower): the GPU isn't used"));
        assert!(l.why.iter().any(|w| w == "WebGPU (Some GPU) isn't used: its stems didn't match the CPU's"), "{:?}", l.why);
        assert_eq!(l.why.len(), if mac { 2 } else { 1 }, "{:?}", l.why);

        // WebGPU without its plugin and no download (macOS): passed over, said why
        let cfg2 = demucs::Config { plugin_missing: Some("it has no plugin on macOS (CoreML is the GPU here)".into()), ..cfg.clone() };
        let l = line("htdemucs", Device::WebGpu, &cfg2, false, false);
        assert_eq!(l.why[0], "WebGPU isn't used: it has no plugin on macOS (CoreML is the GPU here)");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Check now's speed in words (core.js's aboutSecs says the same on the page).
    #[test]
    fn about_secs_words() {
        let words: Vec<String> = [2.0, 23.0, 49.0, 58.0, 89.0, 270.0, 600.0].map(about_secs).into();
        assert_eq!(words, ["about 5 s", "about 25 s", "about 50 s", "about a minute", "about a minute", "about 5 minutes", "about 10 minutes"]);
    }

    #[test]
    fn each_download_holds_the_file_accel_loads() {
        for src in [&mf::WEBGPU_LINUX_X64, &mf::WEBGPU_WINDOWS_X64] {
            assert!(src.url.contains(&format!("/releases/download/{}/", mf::WEBGPU_TAG)), "{}", src.url);
            assert!(src.url.ends_with(".zip") && src.url.contains(WEBGPU_VERSION) && src.sha256.len() == 64);
            assert!(src.files.iter().any(|(_, to)| *to == "LICENSE"));
        }
        assert_eq!(mf::WEBGPU_LINUX_X64.files[0].1, "libonnxruntime_providers_webgpu.so");
        assert_eq!(mf::WEBGPU_WINDOWS_X64.files[0].1, "onnxruntime_providers_webgpu.dll");
        if let Some(src) = mf::webgpu_source() {
            assert_eq!(src.files[0].1, demucs::PLUGIN_FILE);
        }
        assert!(!WEBGPU_FOLDER.ends_with(".part") && WEBGPU_FOLDER == format!("webgpu-{WEBGPU_VERSION}"));
    }

    /// The stems models' release zips as scripts/stem_model_zips.py makes them (STEM_ZIPS=<folder>, default the
    /// checkout's logs/stem-models/; STEM_ZIPS=github downloads the release assets; run with --ignored): installed
    /// through curl as the Download button does, the zip's sha256 checked, and every unpacked file its pin.
    #[test]
    #[ignore]
    fn stem_model_zips_install() {
        let github = std::env::var_os("STEM_ZIPS").is_some_and(|v| v == "github");
        let dir = std::env::var_os("STEM_ZIPS").filter(|_| !github).map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../logs/stem-models"));
        let dir = std::path::absolute(dir).unwrap();
        for m in mf::STEM_MODELS {
            let zip = dir.join(m.download.url.rsplit('/').next().unwrap());
            let url = format!("file://{}", zip.to_string_lossy().replace('\\', "/"));
            let local = mf::Download { url: if github { m.download.url } else { Box::leak(url.into_boxed_str()) }, ..m.download };
            let parent = std::env::temp_dir().join(format!("djta-stem-model-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&parent);
            super::super::tflib::install(&local, &parent, m.folder, m.name, CURL_AGAIN_MODEL, &|l| eprintln!("{l}")).unwrap();
            assert!(m.ok(&parent), "{}: an unpacked file isn't its pin", m.key);
            let left: Vec<String> = std::fs::read_dir(&parent).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            assert_eq!(left, [m.folder], "only the unpacked folder is left");
            assert_eq!(std::fs::read_dir(parent.join(m.folder)).unwrap().count(), m.download.files.len());
            assert!(std::fs::read_to_string(parent.join(m.folder).join("LICENSE")).unwrap().starts_with("MIT License"));
            std::fs::remove_dir_all(&parent).unwrap();
        }
    }

    /// The release zips as scripts/webgpu_plugin_zips.py makes them (WEBGPU_ZIPS=<folder>, default the checkout's
    /// logs/webgpu-plugin/; WEBGPU_ZIPS=github downloads the release assets themselves; run with --ignored):
    /// installed through curl as a download is, sha256 checked, every wanted file unpacked whole into the folder,
    /// nothing else left behind.
    #[test]
    #[ignore]
    fn release_zips_install() {
        let github = std::env::var_os("WEBGPU_ZIPS").is_some_and(|v| v == "github");
        let dir = std::env::var_os("WEBGPU_ZIPS").filter(|_| !github).map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../logs/webgpu-plugin"));
        let dir = std::path::absolute(dir).unwrap();
        for src in [&mf::WEBGPU_LINUX_X64, &mf::WEBGPU_WINDOWS_X64] {
            let zip = dir.join(src.url.rsplit('/').next().unwrap());
            let url = format!("file://{}", zip.to_string_lossy().replace('\\', "/"));
            let local = mf::Download { url: if github { src.url } else { Box::leak(url.into_boxed_str()) }, ..*src };
            let parent = std::env::temp_dir().join(format!("djta-webgpu-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&parent);
            super::super::tflib::install(&local, &parent, WEBGPU_FOLDER, "the WebGPU plugin", CURL_AGAIN, &|m| eprintln!("{m}")).unwrap();
            let mut left: Vec<String> = std::fs::read_dir(&parent).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            assert_eq!(left, [WEBGPU_FOLDER], "only the unpacked folder is left");
            for (_, name) in src.files {
                let n = std::fs::metadata(parent.join(WEBGPU_FOLDER).join(name)).unwrap().len();
                eprintln!("{n:>11} {name}");
                assert!(n > 500, "{name}");
            }
            left = std::fs::read_dir(parent.join(WEBGPU_FOLDER)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            assert_eq!(left.len(), src.files.len());
            std::fs::remove_dir_all(&parent).unwrap();
        }
    }
}
