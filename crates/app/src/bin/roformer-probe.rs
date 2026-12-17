//! One file through a separation model (crates/separate) on one device, measured (2.1 stems, stage 2-4). Built and run
//! by scripts/roformer-probe.sh; not shipped.
//!   roformer-probe MODEL.onnx FILE [auto|cpu|coreml|webgpu] [--start S] [--seconds N] [--overlap N] [--no-cpu]
//!                  [--keep DIR]
//! MODEL.onnx has its sidecar (.json, and SubRoformer's .frontend.bin) beside it. FILE is decoded as the app does, at
//! its own rate; --start and --seconds take a piece of it. Prints:
//! - the device, how it did against the CPU on the check chunk, and why any before it wasn't used
//! - the time, how many times faster than real time, and the peak memory, opening and running
//! - the null test, the add-up step off and on: what the stems' sum misses the mix by
//! - each stem's SDR against the same run on our CPU, the add-up step off and on (--no-cpu leaves it out: the CPU
//!   takes 20-35 s per minute of audio for SC-Former, 4 minutes for SubRoformer)
//!
//! Both ways come from one run. The stems wait in a temp folder for the CPU's (85 MB per minute of audio at 44.1 kHz,
//! twice), removed at the end; --keep DIR keeps them (DIR/off, DIR/on: <stem>.f32, left and right interleaved).
//! Nothing is remembered, so a GPU is checked against the CPU on every run; the WebGPU plugin is
//! TRACK_ANALYZER_WEBGPU_PLUGIN's.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use separate::measure::{Null, Sdr};
use separate::{Config, Device, Options, Separator, StemFiles, addup::AddUp};

type Block = Vec<[Vec<f32>; 2]>;
/// Takes a run's blocks as they come: without the add-up step, with it.
type Each<'a> = dyn FnMut(Option<&Block>, Option<&Block>) -> Result<(), String> + 'a;

const USAGE: &str = "usage: roformer-probe MODEL.onnx FILE [auto|cpu|coreml|webgpu] [--start S] [--seconds N] [--overlap N] [--no-cpu] [--keep DIR]";

fn stop(why: impl std::fmt::Display) -> ! {
    eprintln!("{why}");
    std::process::exit(1)
}

/// The process's memory now, in bytes: macOS' footprint (Activity Monitor's "Memory": with what is compressed or
/// swapped out and the GPU's buffers), elsewhere the resident memory (a graphics card's own isn't in it).
#[cfg(target_os = "macos")]
fn memory() -> u64 {
    // SAFETY: proc_pid_rusage fills the struct its flavour names; zeroed is a valid value of it (integers)
    unsafe {
        let mut r: libc::rusage_info_v4 = std::mem::zeroed();
        let p = (&raw mut r).cast::<libc::rusage_info_t>();
        if libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V4, p) == 0 { r.ri_phys_footprint } else { 0 }
    }
}

#[cfg(target_os = "linux")]
fn memory() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kb = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)).and_then(|v| v.trim().trim_end_matches(" kB").parse::<u64>().ok()).unwrap_or(0);
    (kb("VmRSS:") + kb("VmSwap:")) * 1024
}

#[cfg(windows)]
fn memory() -> u64 {
    #[repr(C)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quotas: [usize; 4],
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    // SAFETY: PROCESS_MEMORY_COUNTERS as psapi.h lays it out, and its size
    unsafe {
        let mut c: Counters = std::mem::zeroed();
        c.cb = size_of::<Counters>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) != 0 { c.working_set as u64 } else { 0 }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn memory() -> u64 {
    0
}

/// The most memory in use since the last `take`, read every 10 ms by a thread of its own.
struct Peak {
    max: Arc<AtomicU64>,
    end: Arc<AtomicBool>,
}

impl Peak {
    fn start() -> Peak {
        let p = Peak { max: Arc::new(AtomicU64::new(memory())), end: Arc::default() };
        let (max, end) = (p.max.clone(), p.end.clone());
        std::thread::spawn(move || {
            while !end.load(Ordering::Relaxed) {
                max.fetch_max(memory(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        p
    }

    /// In MB, and starts again from now.
    fn take(&self) -> f64 {
        let now = memory();
        self.max.swap(now, Ordering::Relaxed).max(now) as f64 / 1048576.0
    }
}

impl Drop for Peak {
    fn drop(&mut self) {
        self.end.store(true, Ordering::Relaxed);
    }
}

/// The stems' folder, removed at the end unless it's to be kept.
struct Work {
    dir: PathBuf,
    keep: bool,
}

impl Drop for Work {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

/// One run: the stems without the add-up step and with it, each block handed to `each` (off, on). The seconds taken,
/// without those spent in `each`, and the peak memory.
fn run(
    sep: &Separator,
    mix: &[Vec<f32>; 2],
    rate: u32,
    overlap: Option<usize>,
    peak: &Peak,
    each: &mut Each,
) -> Result<(f64, f64), String> {
    let mut add = AddUp::new(mix, sep.sidecar.stems.len());
    let mut aside = Duration::ZERO;
    peak.take();
    let t0 = Instant::now();
    let mut last = Instant::now();
    let mut put = |b: Block| {
        let t = Instant::now();
        each(Some(&b), None)?;
        aside += t.elapsed();
        let b = add.push(b);
        let t = Instant::now();
        if !b[0][0].is_empty() {
            each(None, Some(&b))?;
        }
        aside += t.elapsed();
        Ok(())
    };
    let mut progress = |d: usize, all: usize| {
        if d == all || last.elapsed().as_secs() >= 10 {
            last = Instant::now();
            let s = t0.elapsed().as_secs_f64();
            eprintln!("  chunk {d}/{all}, {s:.0} s, about {:.0} s left", s / d as f64 * (all - d) as f64);
        }
    };
    // the add-up step is done here, on the same stems, so that both ways come from one run
    sep.separate(mix, rate, &Options { add_up: false, overlap }, &mut put, &|| false, &mut progress)?;
    Ok(((t0.elapsed() - aside).as_secs_f64(), peak.take()))
}

fn speed(secs: f64, audio: f64) -> String {
    format!("{secs:.1} s for {audio:.1} s of audio: {:.2}x real time, {:.2} s per minute of audio", audio / secs, secs / audio * 60.0)
}

fn main() {
    let mut pos: Vec<String> = vec![];
    let (mut start, mut seconds, mut overlap, mut cpu, mut keep) = (0f64, None::<f64>, None::<usize>, true, None::<PathBuf>);
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        let mut val = || a.next().unwrap_or_else(|| stop(format!("{x} needs a value\n{USAGE}")));
        let num = |v: String| v.parse::<f64>().ok().filter(|n| *n >= 0.0).unwrap_or_else(|| stop(format!("{v:?} isn't a number of seconds\n{USAGE}")));
        match x.as_str() {
            "--start" => start = num(val()),
            "--seconds" => seconds = Some(num(val())),
            "--overlap" => overlap = Some(val().parse().ok().filter(|n| *n > 0).unwrap_or_else(|| stop(format!("--overlap takes 1, 2, 4 …\n{USAGE}")))),
            "--no-cpu" => cpu = false,
            "--keep" => keep = Some(val().into()),
            o if o.starts_with("--") => stop(format!("unknown option {o}\n{USAGE}")),
            _ => pos.push(x),
        }
    }
    let (model, file) = match &pos[..] {
        [m, f] | [m, f, _] => (Path::new(m), Path::new(f)),
        _ => stop(USAGE),
    };
    let device = pos.get(2).map_or(Device::Auto, |d| Device::parse(d).unwrap_or_else(|| stop(format!("unknown device {d:?}\n{USAGE}"))));

    let d = audio::decode(file).unwrap_or_else(|e| match e {
        audio::Error::NotFound(s) | audio::Error::Other(s) => stop(s),
    });
    let rate = d.sample_rate;
    let n = d.stereo.len() / 2;
    let i = ((start * rate as f64) as usize).min(n);
    let j = seconds.map_or(n, |s| (i + (s * rate as f64) as usize).min(n));
    let mix: [Vec<f32>; 2] = std::array::from_fn(|c| d.stereo[2 * i..2 * j].as_chunks::<2>().0.iter().map(|x| x[c]).collect());
    drop(d);
    let secs = (j - i) as f64 / rate as f64;
    if i == j {
        stop("no audio there");
    }
    println!("file: {secs:.1} s at {rate} Hz{}", if i > 0 || j < n { format!(", from {start:.1} s of {:.1}", n as f64 / rate as f64) } else { String::new() });

    let cfg = Config { app_version: env!("CARGO_PKG_VERSION").into(), ..Default::default() };
    let peak = Peak::start();
    let held = peak.take();
    let t = Instant::now();
    let sep = Separator::open(model, device, &cfg).unwrap_or_else(|e| stop(e));
    let (open, opening) = (t.elapsed().as_secs_f64(), peak.take());
    let info = sep.info();
    let sc = &sep.sidecar;
    println!(
        "model: {} at {} Hz, chunks of {:.1} s, overlap {}",
        sc.model,
        sc.sample_rate,
        sc.chunk as f64 / sc.sample_rate as f64,
        overlap.unwrap_or(sc.overlap)
    );
    println!("device: {}", info.summary());
    let stems = sc.stems.clone();

    let cpu = cpu && info.device != Device::Cpu;
    let work = Work { dir: keep.clone().unwrap_or_else(|| std::env::temp_dir().join(format!("roformer-probe-{}", std::process::id()))), keep: keep.is_some() };
    let mut files = (cpu || work.keep).then(|| ["off", "on"].map(|w| StemFiles::create(&work.dir.join(w), &stems).unwrap_or_else(|e| stop(e))));
    let mut null = [Null::default(), Null::default()];
    let (took, running) = run(&sep, &mix, rate, overlap, &peak, &mut |off, on| {
        for (w, b) in [off, on].into_iter().enumerate() {
            if let Some(b) = b {
                null[w].push(&mix, b);
                if let Some(f) = files.as_mut() {
                    f[w].put(b.clone())?;
                }
            }
        }
        Ok(())
    })
    .unwrap_or_else(|e| stop(e));
    let after = sep.info();
    if after.device != info.device {
        println!("the device changed during the run: {}", after.summary());
    }
    let paths = files.map(|f| f.map(|f| f.finish().unwrap_or_else(|e| stop(e))));
    assert!(null.iter().all(|n| n.samples() == mix[0].len()), "every sample of the track came back");
    println!("open: {open:.1} s");
    println!("run: {}", speed(took, secs));
    println!("peak memory: {opening:.0} MB opening, {running:.0} MB running ({held:.0} MB of it there before: the track)");
    println!("null test (the mix minus the stems' sum):");
    for (n, w) in null.iter().zip(["add-up off", "add-up on "]) {
        println!("  {w}  {:7.1} dBFS RMS, {:7.1} dBFS peak, {:7.1} dB against the mix", n.rms_db(), n.peak_db(), n.against_mix_db());
    }
    if info.device == Device::Cpu {
        println!("SDR against the CPU: this was the CPU");
    }
    if cpu {
        drop(sep);
        eprintln!("the same on the CPU:");
        let sep = Separator::open(model, Device::Cpu, &cfg).unwrap_or_else(|e| stop(e));
        let paths = paths.as_ref().expect("the stems were kept for this");
        let open = |p: &PathBuf| File::open(p).map(|f| BufReader::with_capacity(1 << 20, f)).unwrap_or_else(|e| stop(format!("{}: {e}", p.display())));
        let mut got: [Vec<BufReader<File>>; 2] = std::array::from_fn(|w| paths[w].iter().map(open).collect());
        let mut sdr: [Vec<Sdr>; 2] = std::array::from_fn(|_| vec![Sdr::default(); stems.len()]);
        let (took, running) = run(&sep, &mix, rate, overlap, &peak, &mut |off, on| {
            for (w, b) in [off, on].into_iter().enumerate() {
                for (k, s) in b.into_iter().flatten().enumerate() {
                    let mut bytes = vec![0u8; 8 * s[0].len()];
                    got[w][k].read_exact(&mut bytes).map_err(|e| e.to_string())?;
                    let est: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
                    let reference: Vec<f32> = s[0].iter().zip(&s[1]).flat_map(|(l, r)| [*l, *r]).collect();
                    sdr[w][k].push(&reference, &est);
                }
            }
            Ok(())
        })
        .unwrap_or_else(|e| stop(e));
        println!("CPU run: {}; {running:.0} MB", speed(took, secs));
        println!("SDR against the CPU's stems, dB:");
        println!("  {:8} {:>10} {:>10}", "", "add-up off", "add-up on");
        for (k, s) in stems.iter().enumerate() {
            println!("  {s:8} {:10.1} {:10.1}", sdr[0][k].db(), sdr[1][k].db());
        }
    }
    if work.keep {
        println!("stems kept in {}", work.dir.display());
    }
}
