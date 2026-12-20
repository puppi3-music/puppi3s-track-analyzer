//! The GPU layer (2.1 stems, Phase 1; docs/notes/stems.md "Devices"): an ONNX Runtime session for a model on the
//! best device the machine has, for every ONNX model the app runs (Demucs now; SC-Former and SubRoformer next).
//!
//! - `Device::Auto` tries CoreML (macOS only), then WebGPU (Microsoft's plugin, loaded at run time when it's
//!   installed), then the CPU. A device asked for by name is tried first, then that same order.
//! - Before a GPU is used for a model, its output on the model's own fixed input (`Model::check`) must match the
//!   CPU's to `MIN_SNR_DB`. The outcome, or the error opening it gave, is remembered in devices.json per model and
//!   device, keyed by the model's SHA-1, the device's fingerprint (OS and driver, plugin and ONNX Runtime versions)
//!   and the app's version: when any of them changes, the device is checked again.
//! - A device passed over is named in `DeviceInfo::fallbacks` with its reason in plain words; the CPU never fails
//!   over, so work never stops because of a GPU.
//! - A GPU that fails during a run: the caller calls `failed` and opens again, which skips that device until the
//!   fingerprint or the app's version changes, or a check asked for (`Config::recheck`) finds it working.
//!
//! TRACK_ANALYZER_ACCEL_FAIL=<device>:<open|check|run>[,…] fakes failures (tests); `onnx` writes small stand-in
//! models for them.

pub mod onnx;

use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub use ort;
use ort::AsPointer;
use ort::environment::Environment;
use ort::session::Session;
use store::pyjson::{self, Json};

/// A GPU's output against the CPU's on the check input, in dB: below this the GPU isn't used for that model.
/// Measured 73-79 dB for htdemucs and SC-Former on CoreML and WebGPU (Metal).
pub const MIN_SNR_DB: f64 = 60.0;

/// Microsoft's WebGPU execution provider, as a plugin library (onnxruntime-ep-webgpu).
const PLUGIN_EP: &str = "WebGpuExecutionProvider";
#[cfg(target_os = "macos")]
pub const PLUGIN_FILE: &str = "libonnxruntime_providers_webgpu.dylib";
#[cfg(target_os = "windows")]
pub const PLUGIN_FILE: &str = "onnxruntime_providers_webgpu.dll";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub const PLUGIN_FILE: &str = "libonnxruntime_providers_webgpu.so";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Auto,
    Cpu,
    /// CoreML in fp32 on the CPU and GPU (never the fp16-only Neural Engine)
    CoreMl,
    WebGpu,
}

impl Device {
    pub fn name(self) -> &'static str {
        match self {
            Device::Auto => "auto",
            Device::Cpu => "cpu",
            Device::CoreMl => "coreml",
            Device::WebGpu => "webgpu",
        }
    }

    /// The name people read: "CPU", "CoreML", "WebGPU".
    pub fn label(self) -> &'static str {
        match self {
            Device::Auto => "Auto",
            Device::Cpu => "CPU",
            Device::CoreMl => "CoreML",
            Device::WebGpu => "WebGPU",
        }
    }

    pub fn parse(s: &str) -> Option<Device> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Device::Auto),
            "cpu" => Some(Device::Cpu),
            "coreml" => Some(Device::CoreMl),
            "webgpu" => Some(Device::WebGpu),
            "gpu" => Some(Device::gpu()),
            _ => None,
        }
    }

    /// This system's GPU, as the page's "GPU" means it: CoreML on macOS, WebGPU elsewhere.
    pub fn gpu() -> Device {
        if cfg!(target_os = "macos") { Device::CoreMl } else { Device::WebGpu }
    }

    /// The environment variable that names a device, and its value: TRACK_ANALYZER_DEVICE, else
    /// TRACK_ANALYZER_DEMUCS_DEVICE (2.0's name). None: neither names one (unset or not a device).
    pub fn env_choice() -> Option<(&'static str, Device)> {
        ["TRACK_ANALYZER_DEVICE", "TRACK_ANALYZER_DEMUCS_DEVICE"]
            .into_iter()
            .find_map(|k| std::env::var(k).ok().and_then(|v| Device::parse(&v)).map(|d| (k, d)))
    }

    /// TRACK_ANALYZER_DEVICE, else TRACK_ANALYZER_DEMUCS_DEVICE (2.0's name): auto | cpu | coreml | webgpu.
    /// Unset or anything else: Auto.
    pub fn from_env() -> Device {
        Device::env_choice().map_or(Device::Auto, |(_, d)| d)
    }

    /// The devices to try, in order; the CPU always last.
    pub fn order(self) -> Vec<Device> {
        let auto: &[Device] =
            if cfg!(target_os = "macos") { &[Device::CoreMl, Device::WebGpu, Device::Cpu] } else { &[Device::WebGpu, Device::Cpu] };
        let mut v = vec![];
        if self != Device::Auto {
            v.push(self);
        }
        v.extend(auto.iter().copied().filter(|d| *d != self));
        v
    }
}

/// Where accel keeps and finds things; the app gives its data folder's.
#[derive(Clone, Debug, Default)]
pub struct Config {
    /// devices.json; None: nothing is remembered, so each GPU is checked on every open (the probes)
    pub devices_json: Option<PathBuf>,
    /// The folder the WebGPU plugin is installed in (TRACK_ANALYZER_WEBGPU_PLUGIN, the file itself, comes first)
    pub plugin_dir: Option<PathBuf>,
    /// Why the plugin isn't in plugin_dir, said instead of "isn't installed" (the app's download failed)
    pub plugin_missing: Option<String>,
    /// The app's version: a new version checks every GPU again
    pub app_version: String,
    /// Where a line goes before a slow step that needs explaining (macOS deleted its compiled copy, so CoreML compiles
    /// the model again; the GPU compared with the CPU) and after a long compile: the app's job log. None: not said.
    pub say: Option<fn(&str)>,
    /// Check every GPU again, whatever devices.json remembers (the Setup tab's Check now), and remember the new outcome.
    /// A device that failed during a run in this process is still passed over: a reopen after it mustn't take it again.
    pub recheck: bool,
}

/// A model to open.
pub struct Model<'a> {
    /// Short and stable, e.g. "htdemucs": names its CoreML cache folder and its entry in devices.json
    pub id: &'a str,
    /// The ONNX file
    pub bytes: &'a [u8],
    /// Runs the model's fixed check input through a session: every output, flattened. The same on every call (no
    /// randomness), short (one chunk), and like real input, since the GPU check compares it with the CPU's.
    pub check: &'a dyn Fn(&mut Session) -> Result<Vec<f32>, String>,
}

/// The device a session was opened on, and why the ones before it were passed over.
#[derive(Clone, Debug)]
pub struct DeviceInfo {
    /// Never Auto
    pub device: Device,
    /// The hardware, e.g. "Apple M1 Pro", "NVIDIA GeForce RTX 3060"
    pub adapter: String,
    /// The GPU's output against the CPU's on the check input (None on the CPU)
    pub snr_db: Option<f64>,
    /// The check ran on this open (false: remembered from devices.json)
    pub checked_now: bool,
    /// Each device tried before this one, and why it wasn't used
    pub fallbacks: Vec<(Device, String)>,
    model: String,
    sha: String,
    fingerprint: String,
}

impl DeviceInfo {
    /// One line: "CoreML (Apple M1 Pro), 73.3 dB against the CPU" (a tiny stand-in model: "the same as the CPU's
    /// output"), then "; WebGPU not used: <reason>" per fallback.
    pub fn summary(&self) -> String {
        let mut s = match self.device {
            Device::Cpu => "CPU".to_string(),
            d => format!("{} ({})", d.label(), self.adapter),
        };
        if let Some(db) = self.snr_db {
            let now = if self.checked_now { " (checked now)" } else { "" };
            s += &if db.is_infinite() { format!(", the same as the CPU's output{now}") } else { format!(", {db:.1} dB against the CPU{now}") };
        }
        for (d, why) in &self.fallbacks {
            s += &format!("; {} not used: {why}", d.label());
        }
        s
    }
}

fn s<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// The model's SHA-1, lowercase hex.
pub fn model_sha(bytes: &[u8]) -> String {
    sha1_smol::Sha1::from(bytes).digest().to_string()
}

/// One environment per process, no telemetry.
fn env() -> Result<&'static Environment, String> {
    static ENV: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| ort::init().with_name("track-analyzer").with_telemetry(false).build().map_err(s))
        .as_ref()
        .map_err(Clone::clone)
}

/// TRACK_ANALYZER_ACCEL_FAIL names this device and stage (tests: "coreml:open,webgpu:check").
pub fn fake_failure(device: Device, stage: &str) -> bool {
    let want = format!("{}:{stage}", device.name());
    std::env::var("TRACK_ANALYZER_ACCEL_FAIL").is_ok_and(|v| v.split(',').any(|x| x.trim() == want))
}

/// The output of `test` against `reference`, in dB: their power over the power of the difference. -inf when the
/// lengths differ, NaN when either has a NaN.
pub fn snr_db(reference: &[f32], test: &[f32]) -> f64 {
    if reference.len() != test.len() {
        return f64::NEG_INFINITY;
    }
    let (mut sig, mut noise) = (0f64, 0f64);
    for (&r, &t) in reference.iter().zip(test) {
        sig += r as f64 * r as f64;
        noise += (r as f64 - t as f64).powi(2);
    }
    if noise.is_nan() || sig.is_nan() {
        return f64::NAN;
    }
    if noise == 0.0 { f64::INFINITY } else { 10.0 * (sig / noise).log10() }
}

/// A session on the CPU, named as the environment's device. With api-22, ort sets every new session's device policy
/// to MaxEfficiency, which on a Mac is the fp16-only Neural Engine (all NaN for htdemucs, after a 19 s compile);
/// adding the CPU provider by hand doesn't undo that, choosing the device does.
///
/// Memory pattern planning is off: it nearly doubled the peak (one minute on the CPU, 2026-12-17: SC-Former 4.2 ->
/// 2.3 GB, htdemucs 5.0 -> 2.9 GB) for the same time and byte-for-byte the same stems. The CPU arena made no difference
/// either way (logs/stems21/tools/mem22.sh). For SW's 9.7 GB no session option helped (2026-12-17: no arena, no
/// prepacking, lower optimization levels: as much memory or more, or other bytes; an arena growing by exactly what is
/// asked: a slower first chunk); splitting its time attention by band in the graph did (dsp/sw_own_graph.py).
fn open_cpu(bytes: &[u8]) -> Result<Session, String> {
    let env = env()?;
    let cpu: Vec<_> = env.devices().filter(|d| d.ep().is_ok_and(|n| n == "CPUExecutionProvider")).collect();
    let b = Session::builder(env).map_err(s)?.with_memory_pattern(false).map_err(s)?;
    let mut b = if cpu.is_empty() {
        b.with_auto_device(ort::session::builder::AutoDevicePolicy::PreferCPU).map_err(s)?
    } else {
        b.with_devices(cpu, None).map_err(s)?
    };
    b.commit_from_memory(bytes).map_err(s)
}

/// The OS's version: macOS "26.1 (25B78)", Linux the kernel's release, Windows nothing (its GPUs give a driver
/// version instead).
fn os_version() -> String {
    if cfg!(target_os = "macos") {
        let t = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").unwrap_or_default();
        let get = |k: &str| {
            let i = t.find(&format!("<key>{k}</key>"))?;
            let rest = &t[i..];
            let a = rest.find("<string>")? + 8;
            let b = rest[a..].find("</string>")?;
            Some(rest[a..a + b].to_string())
        };
        format!("macOS {} ({})", get("ProductVersion").unwrap_or_default(), get("ProductBuildVersion").unwrap_or_default())
    } else if cfg!(target_os = "linux") {
        format!("Linux {}", std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim())
    } else {
        String::new()
    }
}

/// The Mac's chip, e.g. "Apple M1 Pro".
fn mac_chip() -> String {
    std::process::Command::new("sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Apple GPU".into())
}

/// An ONNX Runtime key-value list (a device's metadata), in its order.
fn pairs(p: *const ort::sys::OrtKeyValuePairs) -> Vec<(String, String)> {
    if p.is_null() {
        return vec![];
    }
    let (mut k, mut v, mut n) = (std::ptr::null(), std::ptr::null(), 0usize);
    // SAFETY: p is a live list owned by the environment; the arrays it hands out hold n C strings each
    unsafe {
        (ort::api().GetKeyValuePairs)(p, &mut k, &mut v, &mut n);
        (0..n)
            .map(|i| {
                let c = |a: *const *const std::ffi::c_char| CStr::from_ptr(*a.add(i)).to_string_lossy().into_owned();
                (c(k), c(v))
            })
            .collect()
    }
}

// ---------------------------------------------------------------- CoreML

/// The compiled-model cache: ~/Library/Caches/track-analyzer/coreml (macOS clears the temp folder after three
/// days unused, and a recompile takes 10-40 s). Only used on macOS.
pub fn coreml_root() -> PathBuf {
    match std::env::var_os("HOME") {
        Some(h) => PathBuf::from(h).join("Library/Caches/track-analyzer/coreml"),
        None => std::env::temp_dir().join("track-analyzer-coreml"),
    }
}

/// `root/<model id>/<key>` (made), where CoreML's compile of one model's bytes goes. ONNX Runtime names its cache
/// after the model file's path, so every new path compiled the same model again into a new 625 MB folder
/// (docs/notes/bugs.md): the folder is named by the bytes and the model is loaded from memory. Every other folder of
/// that model (an older version's) is removed; other models' are kept.
/// Also says whether an older folder was removed (macOS's own copy then holds a dead compile: `coreml_open` clears it).
pub fn coreml_cache(root: &Path, model_id: &str, key: &str) -> (PathBuf, bool) {
    let dir = root.join(model_id);
    let mut removed = false;
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if e.file_name() != key {
            removed |= std::fs::remove_dir_all(e.path()).is_ok();
        }
    }
    let _ = std::fs::create_dir_all(dir.join(key));
    (dir.join(key), removed)
}

/// macOS's own copy of the CoreML compiles a program made (CoreML's e5rt cache, outside our control):
/// `~/Library/Caches/<program>/com.apple.e5rt.e5bundlecache`. A program it hasn't seen compiles again even with our
/// cache there (htdemucs: 34 s instead of 3.4). None off macOS.
pub fn e5rt_cache(program: &str) -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Caches").join(program).join("com.apple.e5rt.e5bundlecache"))
}

/// macOS's e5rt folders for the running program, those that are there: under its name, and, run from an app bundle
/// (`X.app/Contents/MacOS/`), under the bundle's id as well, since CoreML may file it under either.
pub fn e5rt_caches() -> Vec<PathBuf> {
    let Ok(exe) = std::env::current_exe() else { return vec![] };
    let mut names: Vec<String> = exe.file_name().map(|n| n.to_string_lossy().into_owned()).into_iter().collect();
    if let Some(contents) = exe.parent().filter(|d| d.ends_with("Contents/MacOS")).and_then(Path::parent)
        && let Ok(plist) = std::fs::read_to_string(contents.join("Info.plist"))
        && let Some(id) = bundle_id(&plist)
    {
        names.push(id);
    }
    names.iter().filter_map(|n| e5rt_cache(n)).filter(|p| p.is_dir()).collect()
}

/// CFBundleIdentifier's value in an XML Info.plist.
fn bundle_id(plist: &str) -> Option<String> {
    let rest = &plist[plist.find("<key>CFBundleIdentifier</key>")? + 29..];
    let v = rest.trim_start().strip_prefix("<string>")?;
    let id = v[..v.find("</string>")?].trim();
    // a folder name, never a path
    (!id.is_empty() && !id.contains(['/', '\\']) && !id.starts_with('.')).then(|| id.to_string())
}

/// The bytes the files under `p` take (links not followed); 0 when it isn't there.
pub fn dir_bytes(p: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(p) else { return 0 };
    if !m.is_dir() {
        return m.len();
    }
    std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| dir_bytes(&e.path())).sum()
}

/// The adapter and fingerprint, or why there's no CoreML here (not remembered).
fn coreml_probe() -> Result<(String, String), String> {
    if !cfg!(target_os = "macos") {
        return Err("CoreML is only on macOS".into());
    }
    Ok((mac_chip(), format!("{} | {}", os_version(), ort::info())))
}

#[cfg(target_os = "macos")]
fn coreml_open(model: &Model, sha: &str, cfg: &Config) -> Result<Session, String> {
    use ort::ep::coreml::{ComputeUnits, ModelFormat};
    // 2.0's cache, in the temp folder, one model only
    static OLD: OnceLock<()> = OnceLock::new();
    OLD.get_or_init(|| {
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("track-analyzer-demucs-coreml"));
    });
    let (dir, replaced) = coreml_cache(&coreml_root(), model.id, &sha[..16]);
    if replaced {
        for e5 in e5rt_caches() {
            let _ = std::fs::remove_dir_all(e5);
        }
    }
    let record = dir.join(format!("e5rt-{}.txt", program()));
    if let (Some(say), Some(line)) = (cfg.say, e5rt_gone(&record)) {
        say(&line);
    }
    let since = std::time::SystemTime::now();
    let t = std::time::Instant::now();
    let ep = ort::ep::CoreML::default()
        .with_model_format(ModelFormat::MLProgram)
        .with_compute_units(ComputeUnits::CPUAndGPU)
        .with_static_input_shapes(true)
        .with_model_cache_dir(dir.display())
        .build()
        .error_on_failure();
    let session = Session::builder(env()?)
        .map_err(s)?
        .with_execution_providers([ep])
        .map_err(s)?
        .commit_from_memory(model.bytes)
        .map_err(s)?;
    let secs = t.elapsed().as_secs_f64();
    e5rt_record(&record, since, secs, &e5rt_caches());
    if let Some(say) = cfg.say.filter(|_| secs >= 10.0) {
        say(&format!("  Compiled for this Mac's GPU in {}:{:02}; macOS keeps it for next time.", secs as u64 / 60, secs as u64 % 60));
    }
    Ok(session)
}

/// This program has opened `model_id` on CoreML before (its record of macOS's compiled copy is there), so the next
/// open doesn't compile it, unless macOS deleted that copy (`e5rt_gone` then says so). Off macOS: true.
pub fn coreml_seen(model_id: &str) -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    let name = format!("e5rt-{}.txt", program());
    std::fs::read_dir(coreml_root().join(model_id)).into_iter().flatten().flatten().any(|e| e.path().join(&name).is_file())
}

#[cfg(not(target_os = "macos"))]
fn coreml_open(_: &Model, _: &str, _: &Config) -> Result<Session, String> {
    Err("CoreML is only on macOS".into())
}

/// The running program's file name: macOS files its e5rt copy under it (`e5rt_cache`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn program() -> String {
    std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default()
}

/// macOS's compiled bundles under the e5rt folders `roots` (`<root>/<OS build>/<hash>/<hash>.bundle`; a `.tmp.` one
/// is still being written), each with its `.e5` file's time when it's whole. CoreML reuses a bundle only while its
/// `<chip>.bundle/<chip>.e5` is there (M1: H13S): macOS marks the bundle's files purgeable and deletes them when the
/// disk is nearly full, leaving the folders, and the next open then deletes the bundle and compiles again
/// (docs/notes/stems.md, 2026-12-17).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn e5rt_bundles(roots: &[PathBuf]) -> Vec<(PathBuf, Option<std::time::SystemTime>)> {
    let dirs = |p: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()
    };
    let mut out = vec![];
    for build in roots.iter().flat_map(|r| dirs(r)) {
        for b in dirs(&build).iter().flat_map(|h| dirs(h)) {
            let name = b.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.ends_with(".bundle") && !name.contains(".tmp.") {
                out.push((b.clone(), e5_time(&b)));
            }
        }
    }
    out
}

/// The time of the `.e5` file in one of `bundle`'s `*.bundle` folders: None when there's none (deleted by macOS).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn e5_time(bundle: &Path) -> Option<std::time::SystemTime> {
    let inner = std::fs::read_dir(bundle).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "bundle"));
    inner
        .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "e5"))
        .and_then(|p| p.metadata().ok()?.modified().ok())
}

/// After a CoreML open: the bundles macOS finished during it (`.e5` written since `since`) and how long the open took,
/// for `e5rt_gone` on the next open. An open that wrote none (it reused macOS's copy) leaves the record as it was; the
/// first one writes it anyway (no bundles), so `coreml_seen` knows this program opened the model.
/// Another program's or model's open at the same moment could add its bundles too: harmless, macOS deletes them all.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn e5rt_record(record: &Path, since: std::time::SystemTime, secs: f64, roots: &[PathBuf]) {
    let new: Vec<PathBuf> =
        e5rt_bundles(roots).into_iter().filter(|(_, t)| t.is_some_and(|t| t >= since)).map(|(p, _)| p).collect();
    if !new.is_empty() || !record.exists() {
        let mut text = format!("secs {secs:.0}\n");
        for p in new {
            text += &format!("{}\n", p.display());
        }
        let _ = std::fs::write(record, text);
    }
}

/// One line for the log when a bundle `record` names isn't whole any more, so CoreML is about to compile the model
/// again (as long as the open that wrote them took); None while they all are (macOS's copy loads in seconds) or
/// nothing was recorded.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn e5rt_gone(record: &Path) -> Option<String> {
    let text = std::fs::read_to_string(record).ok()?;
    let secs = text.lines().find_map(|l| l.strip_prefix("secs ")?.trim().parse::<f64>().ok()).unwrap_or(0.0);
    let bundles: Vec<&Path> = text.lines().filter(|l| !l.starts_with("secs ") && !l.trim().is_empty()).map(Path::new).collect();
    let why = if bundles.iter().any(|b| b.is_dir() && e5_time(b).is_none()) {
        "macOS deleted its compiled copy of this model (it does that when the disk is nearly full)"
    } else if bundles.iter().any(|b| !b.is_dir()) {
        "macOS's compiled copy of this model isn't there any more (a macOS update or a cleaned Caches folder does that)"
    } else {
        return None;
    };
    let takes = if secs >= 90.0 { format!("about {} minutes", (secs / 60.0).round()) } else { format!("about {} s", ((secs / 5.0).round() * 5.0).max(5.0)) };
    Some(format!("  CoreML: {why}, so it compiles the model again: {takes}, once."))
}

// ---------------------------------------------------------------- WebGPU

/// The plugin's file, absolute: TRACK_ANALYZER_WEBGPU_PLUGIN, else PLUGIN_FILE in the config's folder. (ONNX
/// Runtime reads a relative path from the binary's folder, not the working one.)
pub fn plugin_path(cfg: &Config) -> Result<PathBuf, String> {
    let p = match std::env::var_os("TRACK_ANALYZER_WEBGPU_PLUGIN") {
        Some(p) => PathBuf::from(p),
        None => match &cfg.plugin_dir {
            Some(d) if d.join(PLUGIN_FILE).is_file() => d.join(PLUGIN_FILE),
            _ => return Err(cfg.plugin_missing.clone().unwrap_or_else(|| "the WebGPU plugin isn't installed".into())),
        },
    };
    match p.is_file().then(|| std::path::absolute(&p)) {
        Some(Ok(abs)) => Ok(abs),
        _ => Err(format!("the WebGPU plugin isn't at {}", p.display())),
    }
}

/// Registers the plugin with the environment, once per process (a plugin that isn't there yet is looked for again
/// next time). On macOS it's only loaded when CoreML wasn't used: both carry the same Objective-C classes, which
/// the runtime warns about.
fn plugin(cfg: &Config) -> Result<(), String> {
    static DONE: Mutex<Option<Result<(), String>>> = Mutex::new(None);
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = done.as_ref() {
        return r.clone();
    }
    let path = plugin_path(cfg)?;
    let r = env()?.register_ep_library(PLUGIN_EP, &path).map_err(|e| format!("the WebGPU plugin didn't load: {e}"));
    *done = Some(r.clone());
    r
}

fn webgpu_device(env: &'static Environment) -> Result<ort::device::Device<'static>, String> {
    let hint = if cfg!(target_os = "linux") {
        " (Linux needs a Vulkan driver: on Debian or Ubuntu, sudo apt install mesa-vulkan-drivers)"
    } else if cfg!(windows) {
        " (it needs DirectX 12 and an up-to-date graphics driver)"
    } else {
        ""
    };
    env.devices().find(|d| d.ep().is_ok_and(|n| n == PLUGIN_EP)).ok_or_else(|| format!("WebGPU found no GPU it can use{hint}"))
}

/// The name the app shows for a WebGPU adapter: ONNX Runtime's Description, else the Mac's chip, else the vendor's
/// name, else (Linux CI's Dawn gives neither: it showed "WebGPU ( GPU)") the PCI vendor:device id, "GPU 1414:0006".
fn adapter_name(desc: Option<&str>, vendor: &str, vendor_id: u32, device_id: u32, mac: impl FnOnce() -> String) -> String {
    match desc.map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => d.to_string(),
        None if vendor == "Apple" => mac(),
        None if !vendor.trim().is_empty() => format!("{} GPU", vendor.trim()),
        None => format!("GPU {vendor_id:04x}:{device_id:04x}"),
    }
}

/// The adapter and fingerprint, or why there's no WebGPU here (not remembered).
fn webgpu_probe(cfg: &Config) -> Result<(String, String), String> {
    plugin(cfg)?;
    let d = webgpu_device(env()?)?;
    let hw = d.hardware_device();
    let meta = pairs(unsafe { (ort::api().HardwareDevice_Metadata)(hw.ptr()) });
    let vendor_id = unsafe { (ort::api().HardwareDevice_VendorId)(hw.ptr()) };
    let plugin = pairs(unsafe { (ort::api().EpDevice_EpMetadata)(d.ptr()) })
        .into_iter()
        .find(|(k, _)| k == "version")
        .map(|(_, v)| v)
        .unwrap_or_default();
    let vendor = hw.vendor().unwrap_or("").to_string();
    let desc = meta.iter().find(|(k, _)| k == "Description").map(|(_, v)| v.as_str());
    let adapter = adapter_name(desc, &vendor, vendor_id, hw.id(), mac_chip);
    let meta: Vec<String> = meta.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let fp = format!(
        "{} | {} | plugin {plugin} | {vendor} {vendor_id:04x}:{:04x} | {}",
        os_version(),
        ort::info(),
        hw.id(),
        meta.join(";")
    );
    Ok((adapter, fp))
}

fn webgpu_open(model: &Model) -> Result<Session, String> {
    let env = env()?;
    Session::builder(env)
        .map_err(s)?
        .with_devices([webgpu_device(env)?], None)
        .map_err(s)?
        .commit_from_memory(model.bytes)
        .map_err(s)
}

// ---------------------------------------------------------------- devices.json

/// What devices.json says about a model on a device.
#[derive(Clone, Debug, PartialEq)]
struct Memory {
    ok: bool,
    snr_db: Option<f64>,
    reason: String,
}

static FILE: Mutex<()> = Mutex::new(());
/// Devices that failed during a run in this process, per model (skipped even with nothing remembered)
static FAILED: Mutex<Vec<(String, Device)>> = Mutex::new(vec![]);

fn get<'a>(j: &'a Json, k: &str) -> Option<&'a Json> {
    match j {
        Json::Object(v) => v.iter().find(|(key, _)| key == k).map(|(_, v)| v),
        _ => None,
    }
}

fn str_of(j: Option<&Json>) -> &str {
    match j {
        Some(Json::Str(s)) => s,
        _ => "",
    }
}

fn load(p: &Path) -> Json {
    std::fs::read_to_string(p).ok().and_then(|t| pyjson::loads(&t).ok()).unwrap_or(Json::Object(vec![]))
}

fn recall(cfg: &Config, model: &str, dev: Device, sha: &str, fp: &str) -> Option<Memory> {
    let p = cfg.devices_json.as_ref()?;
    let _g = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let all = load(p);
    let e = get(get(&all, model)?, dev.name())?;
    if str_of(get(e, "sha")) != sha || str_of(get(e, "fingerprint")) != fp || str_of(get(e, "app")) != cfg.app_version {
        return None;
    }
    Some(memory(e))
}

/// What devices.json says about one model on one GPU, read for the page's device line (nothing opened, so the
/// fingerprint isn't compared: an entry from another app version is `stale`, checked again on the next open).
#[derive(Clone, Debug, PartialEq)]
pub struct Remembered {
    pub ok: bool,
    pub snr_db: Option<f64>,
    pub reason: String,
    pub adapter: String,
    pub stale: bool,
}

pub fn remembered(cfg: &Config, model: &str, dev: Device) -> Option<Remembered> {
    let p = cfg.devices_json.as_ref()?;
    let all = {
        let _g = FILE.lock().unwrap_or_else(|e| e.into_inner());
        load(p)
    };
    let e = get(get(&all, model)?, dev.name())?;
    let m = memory(e);
    Some(Remembered {
        ok: m.ok,
        snr_db: m.snr_db,
        reason: m.reason,
        adapter: str_of(get(e, "adapter")).to_string(),
        stale: str_of(get(e, "app")) != cfg.app_version,
    })
}

fn memory(e: &Json) -> Memory {
    Memory {
        ok: matches!(get(e, "ok"), Some(Json::Bool(true))),
        snr_db: match get(e, "snr_db") {
            Some(Json::Float(x)) => Some(*x),
            Some(Json::Int(x)) => Some(*x as f64),
            _ => None,
        },
        reason: str_of(get(e, "reason")).to_string(),
    }
}

fn set(obj: &mut Json, k: &str, v: Json) {
    if !matches!(obj, Json::Object(_)) {
        *obj = Json::Object(vec![]);
    }
    if let Json::Object(items) = obj {
        match items.iter_mut().find(|(key, _)| key == k) {
            Some((_, old)) => *old = v,
            None => items.push((k.to_string(), v)),
        }
    }
}

fn remember(cfg: &Config, model: &str, dev: Device, sha: &str, fp: &str, adapter: &str, m: &Memory) {
    let Some(p) = cfg.devices_json.as_ref() else { return };
    let _g = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = load(p);
    let mut per_model = get(&all, model).cloned().unwrap_or(Json::Object(vec![]));
    let mut e = Json::Object(vec![]);
    set(&mut e, "ok", Json::Bool(m.ok));
    set(&mut e, "snr_db", m.snr_db.filter(|x| x.is_finite()).map_or(Json::Null, |x| Json::Float((x * 10.0).round() / 10.0)));
    set(&mut e, "reason", Json::Str(m.reason.clone()));
    set(&mut e, "adapter", Json::Str(adapter.into()));
    set(&mut e, "sha", Json::Str(sha.into()));
    set(&mut e, "fingerprint", Json::Str(fp.into()));
    set(&mut e, "app", Json::Str(cfg.app_version.clone()));
    set(&mut per_model, dev.name(), e);
    set(&mut all, model, per_model);
    // this process's own temporary file: FILE only orders this process's threads, and two processes (the page and a
    // terminal's batch) writing one shared `.part` at once could rename a mix of both, which reads as nothing remembered
    let tmp = p.with_extension(format!("json.part-{}", std::process::id()));
    if std::fs::write(&tmp, pyjson::dumps_indent(&all, false) + "\n").and_then(|_| std::fs::rename(&tmp, p)).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

// ---------------------------------------------------------------- opening

/// A session for the model on `want` (or the next device that works; the CPU last), and what was chosen and why.
/// An error only when the CPU fails too.
pub fn open(model: &Model, want: Device, cfg: &Config) -> Result<(Session, DeviceInfo), String> {
    let sha = model_sha(model.bytes);
    let mut fallbacks = vec![];
    let mut cpu_ref: Option<Vec<f32>> = None;
    for dev in want.order() {
        if dev == Device::Cpu {
            let session = open_cpu(model.bytes).map_err(|e| format!("{}: {e}", model.id))?;
            let info = DeviceInfo {
                device: Device::Cpu,
                adapter: "CPU".into(),
                snr_db: None,
                checked_now: false,
                fallbacks,
                model: model.id.into(),
                sha,
                fingerprint: String::new(),
            };
            return Ok((session, info));
        }
        match try_gpu(model, dev, &sha, cfg, &mut cpu_ref) {
            Ok((session, adapter, fingerprint, snr_db, checked_now)) => {
                let info = DeviceInfo { device: dev, adapter, snr_db, checked_now, fallbacks, model: model.id.into(), sha, fingerprint };
                return Ok((session, info));
            }
            Err(why) => fallbacks.push((dev, why)),
        }
    }
    unreachable!("Device::order ends with the CPU")
}

type Opened = (Session, String, String, Option<f64>, bool);

fn try_gpu(model: &Model, dev: Device, sha: &str, cfg: &Config, cpu_ref: &mut Option<Vec<f32>>) -> Result<Opened, String> {
    // not there (no plugin, not macOS): not remembered, it may be installed later
    let (adapter, fp) = match dev {
        Device::CoreMl => coreml_probe()?,
        Device::WebGpu => webgpu_probe(cfg)?,
        _ => unreachable!(),
    };
    if FAILED.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(m, d)| m == model.id && *d == dev) {
        return Err("it failed during a run".into());
    }
    let mem = if cfg.recheck { None } else { recall(cfg, model.id, dev, sha, &fp) };
    if let Some(m) = mem.as_ref().filter(|m| !m.ok) {
        return Err(m.reason.clone());
    }
    let fail = |reason: String| {
        remember(cfg, model.id, dev, sha, &fp, &adapter, &Memory { ok: false, snr_db: None, reason: reason.clone() });
        reason
    };
    let opened = if fake_failure(dev, "open") {
        Err("faked failure (TRACK_ANALYZER_ACCEL_FAIL)".to_string())
    } else if dev == Device::CoreMl {
        coreml_open(model, sha, cfg)
    } else {
        webgpu_open(model)
    };
    let mut session = opened.map_err(|e| fail(format!("it didn't open: {e}")))?;
    if let Some(m) = mem {
        return Ok((session, adapter, fp, m.snr_db, false));
    }
    // the check: the model's input on this device against the CPU
    if let Some(say) = cfg.say {
        say("  Comparing its stems on the GPU with the CPU's, on a short test sound…");
    }
    let got = (model.check)(&mut session).map_err(|e| fail(format!("it failed on a test run: {e}")))?;
    if cpu_ref.is_none() {
        let mut cpu = open_cpu(model.bytes).map_err(|e| format!("the CPU didn't open for the check: {e}"))?;
        *cpu_ref = Some((model.check)(&mut cpu).map_err(|e| format!("the check failed on the CPU: {e}"))?);
    }
    let mut snr = snr_db(cpu_ref.as_ref().unwrap(), &got);
    if fake_failure(dev, "check") {
        snr = 20.0;
    }
    if snr.is_nan() || snr < MIN_SNR_DB {
        return Err(fail(format!("its stems didn't match the CPU's ({snr:.1} dB, {MIN_SNR_DB:.0} needed), so they'd come out wrong")));
    }
    remember(cfg, model.id, dev, sha, &fp, &adapter, &Memory { ok: true, snr_db: Some(snr), reason: String::new() });
    Ok((session, adapter, fp, Some(snr), true))
}

// ---------------------------------------------------------------- what's here

/// What this machine offers, one fact a line, for the probe (accel-probe devices) and bug reports: the OS, ONNX
/// Runtime's build, the WebGPU plugin (where it is, or why not), every device ONNX Runtime sees once the plugin is
/// loaded, and the adapter and fingerprint each GPU would be remembered under. Loads the plugin, also on a Mac.
pub fn machine_report(cfg: &Config) -> Vec<String> {
    let mut out = vec![format!("os: {}", os_version()), format!("onnx runtime: {}", ort::info())];
    let order: Vec<&str> = Device::Auto.order().iter().map(|d| d.label()).collect();
    out.push(format!("auto order: {}", order.join(", ")));
    out.push(match plugin_path(cfg) {
        Ok(p) => match plugin(cfg) {
            Ok(()) => format!("webgpu plugin: {} (loaded)", p.display()),
            Err(e) => format!("webgpu plugin: {} ({e})", p.display()),
        },
        Err(e) => format!("webgpu plugin: none ({e})"),
    });
    match env() {
        Ok(env) => {
            for d in env.devices() {
                let hw = d.hardware_device();
                let vendor_id = unsafe { (ort::api().HardwareDevice_VendorId)(hw.ptr()) };
                let kv = |v: Vec<(String, String)>| v.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
                let meta = kv(pairs(unsafe { (ort::api().HardwareDevice_Metadata)(hw.ptr()) }));
                let ep_meta = kv(pairs(unsafe { (ort::api().EpDevice_EpMetadata)(d.ptr()) }));
                out.push(format!(
                    "device: {} ({}) on {:?} {} {vendor_id:04x}:{:04x} | {meta} | ep: {ep_meta}",
                    d.ep().unwrap_or("?"),
                    d.ep_vendor().unwrap_or("?"),
                    hw.ty(),
                    hw.vendor().unwrap_or("?"),
                    hw.id(),
                ));
            }
        }
        Err(e) => out.push(format!("onnx runtime didn't start: {e}")),
    }
    for (dev, probe) in [(Device::CoreMl, coreml_probe()), (Device::WebGpu, webgpu_probe(cfg))] {
        out.push(match probe {
            Ok((adapter, fp)) => format!("{}: {adapter} | {fp}", dev.name()),
            Err(e) => format!("{}: not here ({e})", dev.name()),
        });
    }
    out
}

/// The session's device failed during a run: skip it for this model from now on (remembered until the fingerprint
/// or the app's version changes). The caller opens again, which takes the next device.
pub fn failed(info: &DeviceInfo, reason: &str, cfg: &Config) {
    if info.device == Device::Cpu {
        return;
    }
    FAILED.lock().unwrap_or_else(|e| e.into_inner()).push((info.model.clone(), info.device));
    let m = Memory { ok: false, snr_db: None, reason: format!("it failed during a run: {reason}") };
    remember(cfg, &info.model, info.device, &info.sha, &info.fingerprint, &info.adapter, &m);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("accel-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn order_ends_with_the_cpu() {
        let mac = cfg!(target_os = "macos");
        assert_eq!(
            Device::Auto.order(),
            if mac { vec![Device::CoreMl, Device::WebGpu, Device::Cpu] } else { vec![Device::WebGpu, Device::Cpu] }
        );
        assert_eq!(Device::Cpu.order(), if mac { vec![Device::Cpu, Device::CoreMl, Device::WebGpu] } else { vec![Device::Cpu, Device::WebGpu] });
        assert_eq!(Device::WebGpu.order()[0], Device::WebGpu);
        assert_eq!(*Device::CoreMl.order().last().unwrap(), Device::Cpu);
        assert_eq!(Device::parse(" WebGPU "), Some(Device::WebGpu));
        assert_eq!(Device::parse("GPU"), Some(if mac { Device::CoreMl } else { Device::WebGpu }));
        assert_eq!(Device::parse("npu"), None);
    }

    /// Each model keeps its own compile: a new version of one model removes that model's old folder only.
    #[test]
    fn coreml_cache_per_model() {
        let root = temp("cache");
        let (a1, old) = coreml_cache(&root, "htdemucs", "aaaa");
        assert!(!old);
        let (b1, _) = coreml_cache(&root, "scformer", "bbbb");
        std::fs::write(a1.join("model.mlmodelc"), b"x").unwrap();
        assert!(a1.is_dir() && b1.is_dir());
        // the same bytes from anywhere: the same folder, kept
        assert_eq!(coreml_cache(&root, "htdemucs", "aaaa"), (a1.clone(), false));
        assert!(a1.join("model.mlmodelc").is_file());
        // a new htdemucs: its old compile goes, SC-Former's stays
        let (a2, old) = coreml_cache(&root, "htdemucs", "cccc");
        assert!(old && a2.is_dir() && !a1.exists() && b1.is_dir());
        assert_eq!(dir_bytes(&root), 0, "folders only");
        std::fs::write(b1.join("x"), b"12345").unwrap();
        assert_eq!(dir_bytes(&root), 5);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// macOS's copy as seen on 2026-12-17: an open that compiled is recorded; deleting the bundle's files (macOS's
    /// purge at low disk) or the whole bundle makes the next open say why it compiles again; a reuse says nothing.
    #[test]
    fn e5rt_purge_is_said() {
        let root = temp("e5rt");
        let e5 = root.join("26B131/A0603/8DB1E6.bundle/H13S.bundle");
        let whole = |p: &Path| {
            std::fs::create_dir_all(p.join("main/main_mps_graph.mpsgraphpackage")).unwrap();
            std::fs::write(p.join("H13S.e5"), b"e5").unwrap();
            std::fs::write(p.join("main/main_mps_graph.mpsgraphpackage/resources.bin"), b"w").unwrap();
        };
        let since = std::time::SystemTime::now() - std::time::Duration::from_secs(2);
        whole(&e5);
        // one being written by another open: never recorded
        std::fs::create_dir_all(root.join("26B131/A0603/77AA.tmp.123_456.bundle/H13S.bundle")).unwrap();
        let record = root.join("e5rt-app.txt");
        assert_eq!(e5rt_gone(&record), None, "nothing recorded yet");
        e5rt_record(&record, since, 236.4, std::slice::from_ref(&root));
        let text = std::fs::read_to_string(&record).unwrap();
        assert!(text.starts_with("secs 236\n") && text.contains("8DB1E6.bundle") && !text.contains(".tmp."), "{text}");
        assert_eq!(e5rt_gone(&record), None, "whole: reused");
        // a later open that reused it (no .e5 newer than its start) keeps the record
        e5rt_record(&record, std::time::SystemTime::now() + std::time::Duration::from_secs(60), 3.0, std::slice::from_ref(&root));
        assert_eq!(std::fs::read_to_string(&record).unwrap(), text);
        // macOS's purge: the files go, the folders stay
        std::fs::remove_file(e5.join("H13S.e5")).unwrap();
        std::fs::remove_file(e5.join("main/main_mps_graph.mpsgraphpackage/resources.bin")).unwrap();
        let said = e5rt_gone(&record).unwrap();
        assert!(said.contains("deleted its compiled copy") && said.contains("about 4 minutes"), "{said}");
        // gone altogether (a macOS update makes a new build folder)
        std::fs::remove_dir_all(root.join("26B131")).unwrap();
        assert!(e5rt_gone(&record).unwrap().contains("isn't there any more"));
        std::fs::write(&record, format!("secs 34\n{}\n", e5.parent().unwrap().display())).unwrap();
        assert!(e5rt_gone(&record).unwrap().contains("about 35 s"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn bundle_ids() {
        let p = "<dict>\n  <key>CFBundleIdentifier</key><string>party.puppi3.track-analyzer</string>\n</dict>";
        assert_eq!(bundle_id(p).as_deref(), Some("party.puppi3.track-analyzer"));
        assert_eq!(bundle_id("<key>CFBundleIdentifier</key>\n\t<string>../x</string>"), None);
        assert_eq!(bundle_id("<key>CFBundleIdentifier</key><string>a/b</string>"), None);
        assert_eq!(bundle_id("<key>CFBundleName</key><string>x</string>"), None);
    }

    #[test]
    fn adapter_names() {
        let mac = || "Apple M1 Pro".to_string();
        assert_eq!(adapter_name(Some("NVIDIA RTX 4070"), "NVIDIA", 0x10de, 0x2786, mac), "NVIDIA RTX 4070");
        assert_eq!(adapter_name(None, "Apple", 0x106b, 0, mac), "Apple M1 Pro");
        assert_eq!(adapter_name(Some(" "), "Intel", 0x8086, 0x46a6, mac), "Intel GPU");
        assert_eq!(adapter_name(None, "", 0x1414, 0x6, mac), "GPU 1414:0006");
        assert_eq!(adapter_name(Some(""), " ", 0x10005, 0, mac), "GPU 10005:0000");
    }

    #[test]
    fn snr() {
        let r = [1.0f32, -1.0, 0.5, 0.0];
        assert_eq!(snr_db(&r, &r), f64::INFINITY);
        let t = [1.001f32, -1.0, 0.5, 0.0];
        let db = snr_db(&r, &t);
        assert!((db - 10.0 * (2.25f64 / 1e-6).log10()).abs() < 0.01, "{db}");
        assert_eq!(snr_db(&r, &t[..3]), f64::NEG_INFINITY);
        assert!(snr_db(&r, &[f32::NAN, 0.0, 0.0, 0.0]).is_nan());
    }

    /// devices.json: an entry is used only while the model, the device's fingerprint and the app's version match.
    #[test]
    fn remembered_until_something_changes() {
        let d = temp("mem");
        let cfg = Config { devices_json: Some(d.join("devices.json")), app_version: "2.1.0".into(), ..Default::default() };
        let m = Memory { ok: true, snr_db: Some(73.34), reason: String::new() };
        remember(&cfg, "htdemucs", Device::CoreMl, "sha1", "fp1", "Apple M1 Pro", &m);
        let bad = Memory { ok: false, snr_db: None, reason: "it didn't open".into() };
        remember(&cfg, "htdemucs", Device::WebGpu, "sha1", "fp2", "Apple M1 Pro", &bad);
        assert_eq!(recall(&cfg, "htdemucs", Device::CoreMl, "sha1", "fp1"), Some(Memory { snr_db: Some(73.3), ..m }));
        assert_eq!(recall(&cfg, "htdemucs", Device::WebGpu, "sha1", "fp2"), Some(bad));
        assert_eq!(recall(&cfg, "htdemucs", Device::CoreMl, "sha2", "fp1"), None);
        assert_eq!(recall(&cfg, "htdemucs", Device::CoreMl, "sha1", "fp9"), None);
        assert_eq!(recall(&cfg, "scformer", Device::CoreMl, "sha1", "fp1"), None);
        let newer = Config { app_version: "2.1.1".into(), ..cfg.clone() };
        assert_eq!(recall(&newer, "htdemucs", Device::CoreMl, "sha1", "fp1"), None);
        // the page's reading: no fingerprint, a newer app's entry stale
        let r = remembered(&cfg, "htdemucs", Device::CoreMl).unwrap();
        assert_eq!((r.ok, r.snr_db, r.adapter.as_str(), r.stale), (true, Some(73.3), "Apple M1 Pro", false));
        assert!(remembered(&newer, "htdemucs", Device::WebGpu).is_some_and(|r| !r.ok && r.reason == "it didn't open" && r.stale));
        assert_eq!(remembered(&cfg, "scformer", Device::CoreMl), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
