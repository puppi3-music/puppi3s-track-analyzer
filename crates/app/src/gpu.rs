//! The GPU layer (crate accel, through demucs) as the app sets it up (2.1 stems, stage 1-5): devices.json and the
//! WebGPU plugin in the data folder, the plugin downloaded the first time a model would use it. Linux and Windows
//! have a download (library::model_files::webgpu_source, our release asset plugin-webgpu-1); macOS has none, CoreML
//! being faster there (TRACK_ANALYZER_WEBGPU_PLUGIN still points at one). A child of native.rs.
//!
//! Stage 1-6: the device stems use (the Setup tab's Auto / CPU / GPU, saved in settings.json; an environment
//! variable wins), the device line read from devices.json without opening a model, the compiled CoreML models on
//! disk, and the `gpu` command the page's buttons run.

use super::webread::{obj, s};
use super::*;
use demucs::{Device, accel};
use library::model_files::{self as mf, WEBGPU_FOLDER, WEBGPU_VERSION};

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
    /// "CoreML (Apple M1 Pro), 89.0 dB against the CPU", "CPU", or what happens on first use
    pub text: String,
    /// The device it names; None: not known until a model is opened
    pub device: Option<Device>,
    /// Each device passed over before it, in plain words: "WebGPU isn't used: …"
    pub why: Vec<String>,
}

/// The line for `model` on `want`: down the device order, the first that devices.json says works (or the CPU),
/// stopping at one it hasn't checked (or checked with another app version) since that one's outcome isn't known.
pub(super) fn line(model: &str, want: Device, cfg: &demucs::Config, plugin_ready: bool, plugin_download: bool) -> Line {
    let mut why = vec![];
    for dev in want.order() {
        if dev == Device::Cpu {
            return Line { text: "CPU".into(), device: Some(Device::Cpu), why };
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
                return Line { text: first.replace("{MB}", &mb.to_string()), device: None, why };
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
                let db = r.snr_db.map_or(String::new(), |db| format!(", {db:.1} dB against the CPU"));
                return Line { text: format!("{} ({}){db}", dev.label(), r.adapter), device: Some(dev), why };
            }
            Some(r) if !r.stale => why.push(format!("{} ({}) isn't used: {}", dev.label(), r.adapter, r.reason)),
            stale => {
                let first = if dev == Device::CoreMl {
                    "the first stems made compile the model for CoreML (about 35-50 s, once) and check it against the CPU"
                } else {
                    "the first stems made check this computer's GPU against the CPU"
                };
                let again = if stale.is_some() { "Checked again after the update: " } else { "Not used yet: " };
                return Line { text: format!("{again}{first}"), device: None, why };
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

/// The `gpu` part of /api/setup: the choice and where it came from, the device line for Demucs, the plugin
/// (Linux, Windows) and the compiled models (macOS).
pub(super) fn status() -> Json {
    let (want, from) = device();
    let cfg = config_quiet();
    let download = mf::webgpu_source();
    let given = std::env::var_os("TRACK_ANALYZER_WEBGPU_PLUGIN").is_some();
    let ready = accel::plugin_path(&cfg).is_ok_and(|p| p.is_file());
    let l = line(demucs::MODEL_ID, want, &cfg, ready, download.is_some() && !given);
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
        ("model_ready", Json::Bool(super::parts::parts_available())),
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
    }
}

/// The `gpu` command: no option prints the device line, the plugin and the compiled models; `--use` saves the
/// choice, `--check` opens Demucs as stems would (fetching it and the plugin first) and says the device it got,
/// `--clear-cache` deletes the compiled CoreML models.
pub(super) fn command(ns: &Namespace) -> R {
    let v = text(ns, "use");
    if !v.is_empty() {
        let d = save_device(v)?;
        println!("Saved: stems use {}.", match d { Device::Auto => "Auto (the GPU when it works, else the CPU)".to_string(),
            Device::Cpu => "the CPU only".into(), d => format!("the GPU ({})", d.label()) });
        if let (_, Source::Env(k)) = device() {
            println!("{k} is set, and wins over the saved choice while it is.");
        }
    }
    if truthy(ns, "clear_cache") {
        clear_caches()?;
    }
    if truthy(ns, "check") {
        check()?;
    }
    print_status(&status());
    Ok(Done::Code(ExitCode::SUCCESS))
}

fn clear_caches() -> Result<(), Error> {
    let caches = coreml_caches();
    if caches.is_empty() {
        println!("No compiled models to clear{}.", if cfg!(target_os = "macos") { "" } else { " (only macOS keeps them)" });
        return Ok(());
    }
    let mut freed = 0;
    for (p, n) in &caches {
        match std::fs::remove_dir_all(p) {
            Ok(()) => freed += n,
            Err(e) => host::log(&format!("  couldn't delete {}: {e}", p.display())),
        }
    }
    println!("Cleared the compiled models: {} freed. The next stems made compile again (about 35-50 s per model, once).", mb(freed));
    Ok(())
}

/// `gpu --check`: Demucs (fetched if it isn't there) opened on the chosen device as loop parts open it; the GPU
/// check runs when devices.json doesn't already say.
fn check() -> Result<(), Error> {
    let log = |m: &str| host::log(m);
    let p = super::parts::demucs_model(&log).map_err(|e| Error::Py(format!("SystemExit: {e}")))?;
    let (want, _) = device();
    println!("Opening Demucs on {}…", if want == Device::Auto { "Auto".to_string() } else { want.label().into() });
    let t = std::time::Instant::now();
    let sep = demucs::Separator::open(&p, want, &config(want, &log)).map_err(|e| Error::Py(format!("SystemExit: {e}")))?;
    println!("Stems: {} (opened in {:.1} s)", sep.info().summary(), t.elapsed().as_secs_f64());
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
    println!("Stems: {}", str_(g("line")));
    if let Json::List(w) = g("why") {
        for x in w {
            println!("  {}", str_(x));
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
        assert_eq!(line("htdemucs", Device::Cpu, &cfg, true, true), Line { text: "CPU".into(), device: Some(Device::Cpu), why: vec![] });

        // this system's GPU remembered working
        write(&entry(true, "", "2.1.0"), &entry(true, "", "2.1.0"));
        let l = line("htdemucs", gpu, &cfg, true, false);
        assert_eq!((l.text.as_str(), l.device), (format!("{} (Some GPU), 89.0 dB against the CPU", gpu.label()).as_str(), Some(gpu)));
        // checked by another version: checked again on the next use
        write(&entry(true, "", "2.0.9"), &entry(true, "", "2.0.9"));
        assert!(line("htdemucs", gpu, &cfg, true, false).text.starts_with("Checked again after the update: "));

        // both GPUs failed: the CPU, with each reason
        let bad = entry(false, "its stems didn't match the CPU's", "2.1.0");
        write(&bad, &bad);
        let l = line("htdemucs", Device::Auto, &cfg, true, false);
        assert_eq!(l.device, Some(Device::Cpu));
        assert!(l.why.iter().any(|w| w == "WebGPU (Some GPU) isn't used: its stems didn't match the CPU's"), "{:?}", l.why);
        assert_eq!(l.why.len(), if mac { 2 } else { 1 }, "{:?}", l.why);

        // WebGPU without its plugin and no download (macOS): passed over, said why
        let cfg2 = demucs::Config { plugin_missing: Some("it has no plugin on macOS (CoreML is the GPU here)".into()), ..cfg.clone() };
        let l = line("htdemucs", Device::WebGpu, &cfg2, false, false);
        assert_eq!(l.why[0], "WebGPU isn't used: it has no plugin on macOS (CoreML is the GPU here)");
        std::fs::remove_dir_all(&d).unwrap();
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
