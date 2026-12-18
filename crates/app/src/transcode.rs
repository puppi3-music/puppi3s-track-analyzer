//! `mixes --transcode`: a mix's recording as files to upload (WAV, FLAC, MP3), at a set loudness and without the silence at its ends. The
//! recording is only read, and a file that's there stays unless `--replace`. FFmpeg does it in three goes: find the silence, measure
//! the loudness after that's cut off, then write every format at once, each through its own copy of the same filters. A
//! format is written as `.<name>.part` first and only named when all is well. The levels of what came out are measured
//! and kept (mixcopies.rs). MP3 raises the peaks a little: it can have levels of its own, and for one that came out over the ceiling
//! there's what to make it again with (`lower`), which the page asks about.

use super::webread as wr;
use super::*;
use std::ffi::OsString;

/// The formats, in the order they're made.
const FORMATS: [&str; 3] = ["wav", "flac", "mp3"];
/// The shortest gap that counts as silence, in seconds.
const SILENCE_MIN: &str = "0.1";
/// FFmpeg's limiter (loudnorm) goes over its ceiling a little: this much lower is asked for.
const UNDER: f64 = 0.5;
/// How much lower than it was over the ceiling an MP3 is to be made again, in dB.
const SPARE: f64 = 0.1;

fn exit<T>(m: String) -> Result<T, Error> {
    Err(Error::Py(format!("SystemExit: {m}")))
}

/// "a", "a and b", "a, b and c".
fn and(l: &[String]) -> String {
    match l {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => l.concat(),
    }
}

/// "flac, mp3" in FORMATS' order.
pub(super) fn formats(text: &str) -> Result<Vec<&'static str>, String> {
    let asked: Vec<String> = text.split([',', ' ']).filter(|x| !x.is_empty()).map(str::to_lowercase).collect();
    if let Some(x) = asked.iter().find(|x| !FORMATS.contains(&x.as_str())) {
        return Err(format!("{x} isn't a format it makes: wav, flac or mp3"));
    }
    if asked.is_empty() {
        return Err("Pick a format: wav, flac or mp3".into());
    }
    Ok(FORMATS.into_iter().filter(|f| asked.iter().any(|x| x == f)).collect())
}

/// The folder to write to: the recording's when none is given; one that isn't there yet is made (in one that is).
pub(super) fn folder(given: &str, recording: &Path) -> Result<PathBuf, String> {
    if given.is_empty() {
        return Ok(recording.parent().unwrap_or(Path::new(".")).to_path_buf());
    }
    let d = PathBuf::from(library::pathpy::expanduser(given, WIN).unwrap_or_else(|_| given.into()));
    if !d.is_absolute() {
        return Err(format!("{given}: give the folder's full path"));
    }
    if d.is_dir() || !d.exists() && d.parent().is_some_and(Path::is_dir) { Ok(d) } else { Err(format!("No such folder: {}", d.display())) }
}

/// The file a format is written to: the recording's name, with ADDED when that would be the recording's own.
pub(super) fn target(recording: &Path, dir: &Path, format: &str) -> PathBuf {
    let name = recording.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let own = wr::path_suffix(&name).eq_ignore_ascii_case(&format!(".{format}"));
    dir.join(format!("{}{}.{format}", wr::path_stem(&name), if own { mixcopies::ADDED } else { "" }))
}

#[derive(Debug, Clone)]
struct Want {
    lufs: Option<f64>,
    ceiling: f64,
    limit: bool,
    silence: Option<f64>,
    bitrate: i64,
}

/// Where the sound starts and ends, from silencedetect's log; the whole when it's all silence.
fn sound(log: &str, dur: f64) -> (f64, f64) {
    let after = |l: &str, k: &str| l.split_once(k).and_then(|(_, r)| r.split_whitespace().next()?.parse::<f64>().ok());
    let mut gaps: Vec<(f64, Option<f64>)> = vec![];
    for l in log.lines() {
        if let Some(a) = after(l, "silence_start:") {
            gaps.push((a, None));
        }
        if let (Some(b), Some(g)) = (after(l, "silence_end:"), gaps.last_mut()) {
            g.1 = Some(b);
        }
    }
    let (mut start, mut end) = (0.0, dur);
    if let Some((a, Some(b))) = gaps.first() && *a <= 0.01 {
        start = *b;
    }
    if let Some((a, b)) = gaps.last() && b.is_none_or(|b| b >= dur - 0.05) {
        end = *a;
    }
    if end <= start { (0.0, dur) } else { (start, end) }
}

/// loudnorm's measurement, in its own words.
#[derive(Debug, Clone, PartialEq)]
struct Loud {
    i: String,
    tp: String,
    lra: String,
    thresh: String,
    offset: String,
}

/// None: too quiet to measure.
fn loud(log: &str) -> Option<Loud> {
    let get = |k: &str| log.lines().rev().find_map(|l| l.trim().strip_prefix(&format!("\"{k}\""))?.split('"').nth(1)).map(str::to_string)
        .filter(|v| v.parse::<f64>().is_ok_and(f64::is_finite));
    Some(Loud { i: get("input_i")?, tp: get("input_tp")?, lra: get("input_lra")?, thresh: get("input_thresh")?, offset: get("target_offset")? })
}

/// The filters that bring it to the loudness, and what they do in words.
fn level(l: &Loud, want: &Want, target: f64, rate: &str) -> (Vec<String>, String) {
    let n = |x: &str| x.parse::<f64>().unwrap_or(0.0);
    // the gain to get there, and the most the ceiling leaves room for
    let (gain, room) = (format!("{:.2}", target - n(&l.i)), format!("{:.2}", want.ceiling - n(&l.tp)));
    if n(&gain) <= n(&room) {
        (vec![format!("volume={gain}dB")], format!("{} to {target} LUFS ({gain} dB, no limiting)", l.i))
    } else if want.limit {
        // loudnorm works at 192 kHz: back to the recording's rate after it
        (vec![format!("loudnorm=I={target}:TP={:.1}:LRA=20:measured_I={}:measured_TP={}:measured_LRA={}:measured_thresh={}:offset={}:linear=true",
                      want.ceiling - UNDER, l.i, l.tp, l.lra, l.thresh, l.offset), format!("aresample={rate}")],
         format!("{} to {target} LUFS ({gain} dB), peaks limited to {} dB", l.i, want.ceiling))
    } else {
        (vec![format!("volume={room}dB")], format!("{room} dB, up to peaks of {} dB: quieter than {target} LUFS", want.ceiling))
    }
}

/// The ceiling and loudness to make the MP3 again with, when its peaks came out `over` (dB) with these: limited lower, or, where it
/// wasn't limited, that much quieter (limiting it would change its sound throughout).
fn lower(l: &Loud, want: &Want, target: f64, over: f64) -> (f64, f64) {
    let less = |x: f64| ((x - over - SPARE) * 100.0).round() / 100.0;
    let plain = level(l, want, target, "").0[0].starts_with("volume=");
    (less(want.ceiling).max(-8.0), if plain { less(target).max(-70.0) } else { target })
}

/// A run of FFmpeg, its log; `what` it's doing, should it fail; `dur`: the seconds of audio it goes through, for the line that says how far it is.
fn ffmpeg(args: &[OsString], what: &str, dur: f64) -> Result<String, Error> {
    use std::io::{BufRead, Read};
    use std::process::{Command, Stdio};
    let mut child = Command::new(webwrite::ffmpeg()?).args(["-hide_banner", "-nostdin", "-nostats", "-progress", "pipe:1"]).args(args)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let mut err = child.stderr.take().unwrap();
    let log = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = err.read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    });
    let t0 = std::time::Instant::now();
    let mut said = t0;
    for line in std::io::BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        let Some(us) = line.strip_prefix("out_time_us=").and_then(|x| x.parse::<f64>().ok()) else { continue };
        let part = (us / 1e6 / dur).clamp(0.0, 1.0);
        if part > 0.01 && dur > 0.0 && said.elapsed().as_millis() > 700 {
            said = std::time::Instant::now();
            let left = t0.elapsed().as_secs_f64() * (1.0 - part) / part;
            eprint!("  {:.0}%, about {} left   \r", part * 100.0, analysis::fmt_time(left));
        }
    }
    let ok = child.wait()?.success();
    let log = log.join().unwrap_or_default();
    if stopped() {
        return Ok(log);
    }
    if !ok {
        let why: Vec<&str> = log.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        return exit(format!("ffmpeg stopped ({what}): {}", why[why.len().saturating_sub(2)..].join(" ")));
    }
    Ok(log)
}

fn stopped() -> bool {
    crate::workers::STOP.load(std::sync::atomic::Ordering::SeqCst)
}

fn probe(f: &Path, what: &[&str]) -> Result<String, Error> {
    let out = std::process::Command::new(webwrite::ffprobe()).args(["-v", "error"]).args(what).args(["-of", "default=nw=1:nk=1"]).arg(f).output()?;
    Ok(String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("").trim().to_string())
}

/// What was measured of a recording: where its sound starts and ends (when the silence is cut off), and its loudness from there.
#[derive(Debug, Clone, PartialEq)]
struct Heard {
    cut: Option<(f64, f64)>,
    loud: Loud,
}

impl Heard {
    /// What it was measured for, which must be the same to go by it: loudnorm's `offset` is for a loudness and a ceiling.
    fn of(want: &Want) -> Vec<(String, Json)> {
        let n = |x: Option<f64>| x.map_or(Json::Null, Json::Float);
        vec![("silence".into(), n(want.silence)), ("for_lufs".into(), n(want.lufs)), ("for_ceiling".into(), Json::Float(want.ceiling))]
    }

    fn kept(rec: &Path, want: &Want) -> Option<Heard> {
        let o = mixcopies::heard(rec)?;
        let at = |k: &str| o.iter().find(|x| x.0 == k).map(|x| &x.1);
        let text = |k: &str| match at(k) { Some(Json::Str(x)) => Some(x.clone()), _ => None };
        let cut = match (at("from"), at("to")) { (Some(Json::Float(a)), Some(Json::Float(b))) => Some((*a, *b)), _ => None };
        (Heard::of(want).iter().all(|(k, v)| at(k) == Some(v)) && cut.is_some() == want.silence.is_some()).then_some(())?;
        Some(Heard { cut, loud: Loud { i: text("i")?, tp: text("tp")?, lra: text("lra")?, thresh: text("thresh")?, offset: text("offset")? } })
    }

    fn keep(&self, rec: &Path, want: &Want) -> Result<(), Error> {
        let mut o = Heard::of(want);
        o.extend(self.cut.iter().flat_map(|c| [("from".to_string(), Json::Float(c.0)), ("to".into(), Json::Float(c.1))]));
        let l = &self.loud;
        o.extend([("i", &l.i), ("tp", &l.tp), ("lra", &l.lra), ("thresh", &l.thresh), ("offset", &l.offset)].map(|(k, v)| (k.to_string(), Json::Str(v.clone()))));
        mixcopies::keep_heard(rec, o)
    }
}

/// The files being written: gone when it doesn't end well.
struct Parts(Vec<PathBuf>);

impl Drop for Parts {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// One recording into `out` ((format, file)), the MP3 with levels of its own (`mp3`). What its loudness was, when that's changed.
fn make(rec: &Path, out: &[(&'static str, PathBuf)], want: &Want, mp3: &Want, known: Option<Heard>, step: &mut dyn FnMut(&str)) -> Result<Option<Loud>, Error> {
    let a = |v: &[&str]| v.iter().map(OsString::from).collect::<Vec<_>>();
    let dur: f64 = match probe(rec, &["-show_entries", "format=duration"])?.parse() {
        Ok(x) => x,
        Err(_) => return exit(format!("Couldn't read {}", rec.display())),
    };
    let listen = |af: &str| {
        let mut x = a(&["-i"]);
        x.push(rec.into());
        x.extend(a(&["-map", "0:a:0", "-af", af, "-f", "null", "-"]));
        x
    };
    // A 16-bit recording gives a 16-bit WAV and FLAC (24-bit ones are a third bigger, with nothing heard for it); others 24-bit.
    let sixteen = probe(rec, &["-select_streams", "a:0", "-show_entries", "stream=sample_fmt"])?.starts_with("s16");
    let (mut filters, mut length, mut measured) = (vec![], dur, None);
    let mut cut = None;
    if known.is_some() {
        eprintln!("  its silence and loudness are as measured before");
    }
    if let Some(db) = want.silence {
        let (from, to) = match known.as_ref().and_then(|k| k.cut) {
            Some(c) => c,
            None => {
                step("Finding the silence at its ends");
                sound(&ffmpeg(&listen(&format!("silencedetect=noise={db}dB:d={SILENCE_MIN}")), "finding the silence", dur)?, dur)
            }
        };
        cut = Some((from, to));
        eprintln!("  cut off: {from:.2} s at the start, {:.2} s at the end", dur - to);
        filters.extend([format!("atrim=start={from:.6}:end={to:.6}"), "asetpts=PTS-STARTPTS".into()]);
        length = to - from;
    }
    if stopped() {
        return Ok(None);
    }
    let mut own = None; // the MP3's filters
    if let Some(target) = want.lufs {
        let l = match known {
            Some(k) => Some(k.loud),
            None => {
                step("Measuring its loudness");
                let mut f = filters.clone();
                f.push(format!("loudnorm=I={target}:TP={}:LRA=20:print_format=json", want.ceiling));
                let l = loud(&ffmpeg(&listen(&f.join(",")), "measuring the loudness", length)?);
                if let (Some(l), false) = (&l, stopped()) {
                    Heard { cut, loud: l.clone() }.keep(rec, want)?;
                }
                l
            }
        };
        match l {
            Some(l) => {
                let rate = probe(rec, &["-select_streams", "a:0", "-show_entries", "stream=sample_rate"])?;
                let rate = if rate.is_empty() { "44100" } else { &rate };
                eprintln!("  measured: {} LUFS, true peak {} dB", l.i, l.tp);
                let (all, words) = level(&l, want, target, rate);
                if out.iter().any(|x| x.0 != "mp3") {
                    eprintln!("  loudness: {words}");
                }
                if out.iter().any(|x| x.0 == "mp3") {
                    let (f, words) = level(&l, mp3, mp3.lufs.unwrap_or(target), rate);
                    if f != all || out.len() == 1 {
                        eprintln!("  {}: {words}", if out.len() == 1 { "loudness" } else { "the MP3's" });
                    }
                    own = Some([filters.clone(), f].concat());
                }
                filters.extend(all);
                measured = Some(l);
            }
            None if stopped() => return Ok(None),
            None => eprintln!("  too quiet to measure: its loudness stays as it is"),
        }
    }
    let own = own.unwrap_or_else(|| filters.clone());
    let names = and(&out.iter().map(|x| x.0.to_uppercase()).collect::<Vec<_>>());
    step(&format!("Writing the {names}"));
    let mut args = a(&["-v", "error", "-y", "-i"]);
    args.push(rec.into());
    let parts = Parts(out.iter().map(|(_, f)| f.with_file_name(format!(".{}.part", f.file_name().unwrap_or_default().to_string_lossy()))).collect());
    for ((format, _), tmp) in out.iter().zip(&parts.0) {
        let mut filters = if *format == "mp3" { own.clone() } else { filters.clone() };
        // back to 16 bits after a gain: dithered, not just rounded (a plain cut stays the recording's samples)
        if sixteen && *format != "mp3" && filters.iter().any(|f| !f.starts_with("atrim") && !f.starts_with("asetpts")) {
            filters.push("aresample=osf=s16:dither_method=triangular".into());
        }
        args.extend(a(&["-map", "0:a", "-map_metadata", "0"]));
        if !filters.is_empty() {
            args.extend(a(&["-af", &filters.join(",")]));
        }
        args.extend(match (*format, sixteen) {
            ("mp3", _) => a(&["-c:a", "libmp3lame", "-b:a", &format!("{}k", want.bitrate), "-id3v2_version", "3"]),
            ("flac", true) => a(&["-c:a", "flac", "-compression_level", "8", "-sample_fmt", "s16"]),
            ("flac", false) => a(&["-c:a", "flac", "-compression_level", "8"]),
            (_, true) => a(&["-c:a", "pcm_s16le", "-rf64", "auto"]), // as fine as the FLAC
            (_, false) => a(&["-c:a", "pcm_s24le", "-rf64", "auto"]),
        });
        args.extend(a(&["-f", format]));
        args.push(tmp.into());
    }
    ffmpeg(&args, &format!("writing the {names}"), length)?;
    if stopped() {
        return Ok(None);
    }
    for ((_, f), tmp) in out.iter().zip(&parts.0) {
        std::fs::rename(tmp, f)?;
    }
    Ok(measured)
}

#[cfg(not(feature = "ffmpeg"))]
pub(super) fn run(_: &Namespace, _: &[String]) -> R {
    not_built("FFmpeg")
}

/// The recording `--recording` names, as `analyze` would write its path (media::resolve_audio): a file, else the file of that name in
/// the DJ app's Recordings folder, else (a name without its ending) the one Analyse a mix… lists under it: the analysed one, else the
/// lossless one, never a transcoded copy (webread::recording_picks).
#[cfg(feature = "ffmpeg")]
fn recording(given: &str, all: &[peaks::Mix], folders: &[String]) -> Result<PathBuf, Error> {
    let audio = |p: &Path| p.extension().is_some_and(|x| crate::media::AUDIO_EXTS.contains(&format!(".{}", x.to_string_lossy().to_lowercase()).as_str()));
    let path = PathBuf::from(library::pathpy::expanduser(given, WIN).unwrap_or_else(|_| given.into()));
    let found = if path.is_file() {
        Some(path)
    } else if path.is_absolute() || given.contains('/') || WIN && given.contains('\\') {
        return exit(format!("No such file: {given}"));
    } else {
        let done: Vec<(String, String)> = all.iter().map(|m| {
            let n = wr::path_name(&m.recording);
            (wr::path_stem(n).to_string(), n.to_string())
        }).collect();
        wr::recording_files()?.into_iter().find(|f| audio(f) && f.file_name().is_some_and(|n| n.to_string_lossy() == given))
            .or_else(|| wr::recording_picks(folders, &done).into_iter().find(|x| x.0 == given).map(|x| x.1))
    };
    let Some(f) = found else {
        return exit(if folders.is_empty() {
            format!("No such file: {given}. There's no Recordings folder to look for it in: give the recording's path.")
        } else {
            format!("No recording is called {given} in {}. Give its name as it's there, or its path.", folders.join(", "))
        });
    };
    if !audio(&f) {
        return exit(format!("{} isn't a recording: a WAV, AIFF, FLAC or MP3, for one.", f.display()));
    }
    crate::media::resolve_audio(&f.to_string_lossy()).map_err(Error::Py)
}

#[cfg(feature = "ffmpeg")]
pub(super) fn run(ns: &Namespace, dirs: &[String]) -> R {
    let wrong = |e: String| Error::Py(format!("SystemExit: {e}"));
    let asked = formats(&opt_str(ns, "transcode")?.unwrap_or_default()).map_err(wrong)?;
    let (dry, replace) = (truthy(ns, "dry_run"), truthy(ns, "replace"));
    let want = Want { lufs: (!truthy(ns, "no_loudness")).then(|| num(ns, "target_lufs")), ceiling: num(ns, "ceiling"), limit: !truthy(ns, "no_limit"),
                      silence: (!truthy(ns, "no_trim")).then(|| num(ns, "silence")), bitrate: num(ns, "bitrate") as i64 };
    let given = |k: &str| (!matches!(get(ns, k), Json::Null)).then(|| num(ns, k));
    let mp3 = Want { lufs: want.lufs.map(|x| given("mp3_lufs").unwrap_or(x)), ceiling: given("mp3_ceiling").unwrap_or(want.ceiling), ..want.clone() };
    // as far as FFmpeg's filters go
    if ![want.lufs, mp3.lufs].into_iter().flatten().all(|x| (-70.0..=-5.0).contains(&x)) {
        return exit("The loudness goes from -70 to -5 LUFS.".into());
    }
    if ![want.ceiling, mp3.ceiling].iter().all(|x| (-8.0..=0.0).contains(x)) {
        return exit("The highest peak goes from -8 to 0 dB.".into());
    }
    if !want.silence.is_none_or(|x| (-120.0..=-20.0).contains(&x)) {
        return exit("What counts as silence goes from -120 to -20 dB.".into());
    }
    if ![128, 160, 192, 224, 256, 320].contains(&want.bitrate) {
        return exit("The MP3's bitrate: 128, 160, 192, 224, 256 or 320.".into());
    }
    let (names, recs) = (strings(ns, "mix"), strings(ns, "recording"));
    if names.is_empty() && recs.is_empty() {
        return exit("Say which mix: --mix and its recording's name (--recording for a recording that isn't analysed yet).".into());
    }
    let all = peaks::saved_mixes(dirs);
    if let Some(n) = peaks::missing(&all, &names) {
        return exit(format!("No saved mix is called {n}{}", if host::job_mode() { "" } else { ". Not analysed yet? Name it with --recording instead." }));
    }
    let folders = webread::recording_folders()?;
    // each recording, all found before any is made, and what its files are kept under in mix-copies.json: its analysis' "file"
    let mut todo: Vec<(String, PathBuf)> = vec![];
    for m in if names.is_empty() { vec![] } else { peaks::only(&all, &names)? } {
        let Some(rec) = mixcopies::recording_at(&m.recording, &folders) else { return exit(peaks::gone(std::slice::from_ref(&m.recording), "try again")) };
        if !todo.iter().any(|x| mixcopies::same(&x.1, &rec)) {
            todo.push((m.recording.clone(), rec));
        }
    }
    for r in &recs {
        let rec = recording(r, &all, &folders)?;
        // one that was analysed after all goes under its analysis, else under its path as an analysis would have it
        let key = all.iter().find(|m| mixcopies::recording_at(&m.recording, &folders).is_some_and(|p| mixcopies::same(&p, &rec)))
            .map_or_else(|| rec.display().to_string(), |m| m.recording.clone());
        if !todo.iter().any(|x| mixcopies::same(&x.1, &rec)) {
            todo.push((key, rec));
        }
    }
    let bar = want.ceiling.max(mp3.ceiling); // one of its own that's lower is there to keep it under the rest's
    let (mut made, mut kept, mut unread, mut over) = (vec![], vec![], vec![], vec![]);
    for (key, rec) in &todo {
        let rec: &Path = rec;
        let dir = folder(&opt_str(ns, "to")?.unwrap_or_default(), rec).map_err(wrong)?;
        let mut out = vec![];
        for f in &asked {
            let t = target(&rec, &dir, f);
            if t.exists() && !replace {
                eprintln!("Already there, kept: {}", t.display());
                kept.push(t);
            } else if t.exists() && (!t.is_file() || all.iter().any(|x| mixcopies::same(Path::new(&x.recording), &t)) || mixcopies::same(&rec, &t)) {
                return exit(format!("{} is a recording you analysed: it isn't replaced. Pick another folder.", t.display()));
            } else {
                out.push((*f, t));
            }
        }
        if out.is_empty() {
            continue;
        }
        if dry {
            for (_, t) in &out {
                eprintln!("Would {} {}", if t.exists() { "replace" } else { "write" }, t.display());
                made.push(t.clone());
            }
            continue;
        }
        if !dir.is_dir() {
            std::fs::create_dir(&dir)?;
        }
        let known = want.lufs.and_then(|_| Heard::kept(&rec, &want));
        let total = out.len() + 1 + if known.is_some() { 0 } else { usize::from(want.silence.is_some()) + usize::from(want.lufs.is_some()) };
        let mut n = 0;
        let mut step = |what: &str| {
            n += 1;
            eprintln!("[{n}/{total}] {what}");
        };
        crate::workers::catch_ctrl_c(); // FFmpeg hears it too; what it was writing goes then
        let r = make(&rec, &out, &want, &mp3, known, &mut step);
        let stop = stopped();
        crate::workers::release_ctrl_c();
        if stop {
            host::exit_interrupted();
        }
        let measured = r?;
        for (f, t) in out {
            step(&format!("Measuring the {}", f.to_uppercase()));
            mixcopies::choose(key, &t, &folders)?;
            match mixcopies::measure(&t, false) {
                Ok(w) => eprintln!("  {}: {w}", f.to_uppercase()),
                Err(e) => {
                    eprintln!("  {e}");
                    unread.push(e);
                }
            }
            if let (Some(l), Some(target), Some(v)) = (measured.as_ref().filter(|_| f == "mp3"), mp3.lufs, mixcopies::true_db(&t)) && v > bar {
                let (ceiling, lufs) = lower(l, &mp3, target, v - bar);
                let flag = |k: &str, x: bool| (k.to_string(), Json::Bool(x));
                let mut again = vec![("formats".to_string(), Json::Str("mp3".into())), ("to".into(), Json::Str(dir.display().to_string())), ("bitrate".into(), Json::Int(want.bitrate)),
                                     ("lufs".into(), Json::Float(want.lufs.unwrap_or(target))), ("ceiling".into(), Json::Float(bar)), ("mp3_lufs".into(), Json::Float(lufs)),
                                     ("mp3_ceiling".into(), Json::Float(ceiling)), flag("no_limit", !want.limit), flag("no_trim", want.silence.is_none()), flag("replace", true)];
                again.extend(want.silence.map(|x| ("silence".to_string(), Json::Float(x))));
                mixcopies::keep_again(&t, Json::Object(again))?;
                eprintln!("  that's {:.1} dB over {bar} dB{}", v - bar, if host::job_mode() { String::new() } else {
                    format!(". To lower it, make it again with --transcode mp3 --replace --mp3-ceiling={ceiling} --mp3-lufs={lufs}")
                });
                over.push(t.clone());
            }
            made.push(t);
        }
    }
    if made.is_empty() {
        let l = and(&kept.iter().map(|f| wr::path_name(&f.to_string_lossy()).to_string()).collect::<Vec<_>>());
        return exit(format!("Nothing to do: {l} {} already there.{}", if kept.len() == 1 { "is" } else { "are" },
                            if host::job_mode() { " Tick \"Replace\" to make it again." } else { " --replace makes it again." }));
    }
    if host::job_mode() {
        let l = |v: &[PathBuf]| Json::List(v.iter().map(|f| Json::Str(f.display().to_string())).collect());
        print_json(&Json::Object(vec![("made".into(), l(&made)), ("kept".into(), l(&kept)), ("over".into(), l(&over))]));
    } else {
        println!("{}{}", if dry { "Dry run: nothing written." } else { "Done: " },
                 if dry { String::new() } else { made.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join(", ") });
    }
    Ok(Done::Code(ExitCode::SUCCESS))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want() -> Want {
        Want { lufs: Some(-14.0), ceiling: -1.0, limit: true, silence: Some(-60.0), bitrate: 320 }
    }

    #[test]
    fn silence_at_the_ends_only() {
        let log = |v: &[(f64, Option<f64>)]| v.iter().map(|(a, b)| format!("[silencedetect @ 0x1] silence_start: {a}\n{}",
            b.map_or(String::new(), |b| format!("[silencedetect @ 0x1] silence_end: {b} | silence_duration: {}\n", b - a)))).collect::<String>();
        assert_eq!(sound(&log(&[(0.0, Some(2.5)), (50.0, Some(51.0)), (98.0, Some(99.99))]), 100.0), (2.5, 98.0));
        assert_eq!(sound(&log(&[(-0.01, Some(2.5)), (98.0, None)]), 100.0), (2.5, 98.0));
        assert_eq!(sound(&log(&[(50.0, Some(51.0))]), 100.0), (0.0, 100.0));
        assert_eq!((sound("", 100.0), sound(&log(&[(0.0, None)]), 100.0), sound(&log(&[(0.0, Some(100.0))]), 100.0)), ((0.0, 100.0), (0.0, 100.0), (0.0, 100.0)));
    }

    fn l(i: &str, tp: &str) -> Loud {
        Loud { i: i.into(), tp: tp.into(), lra: "6.60".into(), thresh: "-20.30".into(), offset: "0.10".into() }
    }

    #[test]
    fn to_the_loudness() {
        let log = "x\n[Parsed_loudnorm_2 @ 0x1]\n{\n\t\"input_i\" : \"-10.20\",\n\t\"input_tp\" : \"1.80\",\n\t\"input_lra\" : \"6.60\",\n\t\"input_thresh\" : \"-20.30\",\n\t\"output_i\" : \"-14\",\n\t\"target_offset\" : \"0.10\"\n}\n";
        assert_eq!(loud(log), Some(l("-10.20", "1.80")));
        assert_eq!(loud(&log.replace("-10.20", "-inf")), None);
        let f = |x: &Loud, w: &Want| level(x, w, -14.0, "48000").0;
        assert_eq!(f(&l("-10.20", "1.80"), &want()), ["volume=-3.80dB"]);
        assert_eq!(f(&l("-18.00", "-5.00"), &want()), ["volume=4.00dB"]);
        assert_eq!(f(&l("-18.00", "-2.00"), &want()), ["loudnorm=I=-14:TP=-1.5:LRA=20:measured_I=-18.00:measured_TP=-2.00:measured_LRA=6.60:measured_thresh=-20.30:offset=0.10:linear=true", "aresample=48000"]);
        assert_eq!(f(&l("-18.00", "-2.00"), &Want { limit: false, ..want() }), ["volume=1.00dB"]);
    }

    #[test]
    fn what_lowers_a_hot_mp3() {
        // limited, 0.3 dB over: limited 0.4 dB lower, then more
        let hot = l("-13.50", "1.50");
        assert_eq!(lower(&hot, &want(), -14.0, 0.3), (-1.4, -14.0));
        let w = Want { ceiling: -1.4, ..want() };
        assert!(level(&hot, &w, -14.0, "48000").0[0].contains("TP=-1.9:"));
        assert_eq!(lower(&hot, &w, -14.0, 0.1), (-1.6, -14.0));
        assert_eq!(lower(&hot, &Want { ceiling: -7.0, ..want() }, -14.0, 3.0), (-8.0, -14.0)); // as far as it can be set
        // a plain gain, with room for it or (never limited) as far as there's room: that much quieter
        let again = |x: &Loud, w: Want, db: f64| {
            let (ceiling, target) = lower(x, &w, -14.0, db);
            level(x, &Want { ceiling, ..w }, target, "48000").0
        };
        assert_eq!(again(&l("-18.00", "-5.40"), want(), 0.2), ["volume=3.70dB"]);
        assert_eq!(again(&l("-18.00", "-5.40"), Want { limit: false, ..want() }, 0.2), ["volume=3.70dB"]);
        assert_eq!(again(&hot, Want { limit: false, ..want() }, 0.3), ["volume=-2.90dB"]);
    }

    #[test]
    fn never_the_recordings_own_name() {
        let t = |r: &str, f: &str| target(Path::new(r), Path::new("x"), f);
        assert_eq!(t("/r/a b.1.wav", "flac"), Path::new("x/a b.1.flac"));
        assert_eq!(t("/r/a.WAV", "wav"), Path::new("x/a transcoded.wav"));
        assert_eq!(t("/r/a.mp3", "mp3"), Path::new("x/a transcoded.mp3"));
        assert_eq!(formats("MP3, flac"), Ok(vec!["flac", "mp3"]));
        assert!(formats("ogg").is_err() && formats("").is_err());
        let d = std::env::temp_dir();
        assert_eq!(folder("", Path::new("/r/a.wav")), Ok(PathBuf::from("/r")));
        assert_eq!(folder(&d.display().to_string(), Path::new("/r/a.wav")), Ok(d.clone()));
        assert!(folder(&d.join("no such/folder").display().to_string(), Path::new("a")).is_err() && folder("relative", Path::new("a")).is_err());
    }
}
