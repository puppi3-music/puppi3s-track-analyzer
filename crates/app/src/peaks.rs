//! `mixes --peaks`: the highest peak of each saved mix's recording and where it clips, for mixes analysed before that
//! was measured with them. Saved in the analysis ("peak"); the recordings are only read.

use super::*;
use analysis::{fmt_time, np::py_round, peaks::Peaks};

/// "peak" in a mix's analysis: {db, true_db, at, clipping: [{start, end, ms}], at_limit}. The analysis writes the same (pipeline.rs).
#[cfg(feature = "ffmpeg")]
fn json(p: &Peaks) -> Json {
    let o = |v: Vec<(&str, Json)>| Json::Object(v.into_iter().map(|(k, x)| (k.to_string(), x)).collect());
    let (t, r) = (|x: f64| Json::Str(fmt_time(x)), |x: f64| Json::Float(py_round(x, 1) + 0.0));
    o(vec![("db", p.db.map_or(Json::Null, r)), ("true_db", p.true_db.map_or(Json::Null, r)), ("at", t(p.at)),
           ("clipping", Json::List(p.clipping.iter().map(|c| o(vec![("start", t(c.start)), ("end", t(c.end)), ("ms", r(c.cut_ms))])).collect())),
           ("at_limit", Json::Float(py_round(p.at_limit, 3)))])
}

/// A "peak" in words: "peak -0.4 dB, clips in 2 places, at the limit in 5% of its seconds".
pub(super) fn words(p: &Json) -> Option<String> {
    let Json::Object(o) = p else { return None };
    let get = |k: &str| o.iter().find(|(n, _)| n == k).map(|(_, v)| v);
    let db = match get("db")? { Json::Float(x) => *x, Json::Int(i) => *i as f64, _ => return None };
    let limit = match get("at_limit") {
        Some(Json::Float(x)) if *x > 0.0 => format!(", at the limit in {:.1}% of its seconds", x * 100.0),
        _ => String::new(),
    };
    let tp = match get("true_db") { Some(Json::Float(x)) => format!(" (true peak {x:+.1} dB)"), _ => String::new() };
    Some(format!("peak {db:.1} dB{tp}, {}{limit}", match get("clipping") {
        Some(Json::List(l)) if l.len() == 1 => "clips in 1 place".to_string(),
        Some(Json::List(l)) if !l.is_empty() => format!("clips in {} places", l.len()),
        _ => "no clipping".into(),
    }))
}

/// Whether an analysis has all that's measured here ("true_db" and "at_limit" came later).
pub(super) fn has(peak: Option<&Json>) -> bool {
    matches!(peak, Some(Json::Object(o)) if ["true_db", "at_limit"].iter().all(|x| o.iter().any(|(k, _)| k == x)))
}

pub(super) struct Mix {
    saved: PathBuf,
    pub recording: String,
    has_peak: bool,
}

/// The saved mix analyses in `dirs`, as the Mixes list finds them (a .txt: a run's output, its messages around the JSON).
pub(super) fn saved_mixes(dirs: &[String]) -> Vec<Mix> {
    let mut out = vec![];
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path())
            .filter(|f| f.extension().is_some_and(|x| x.eq_ignore_ascii_case("json") || x.eq_ignore_ascii_case("txt")) && f.is_file()).collect();
        files.sort();
        for f in files {
            let Ok(Some(Json::Object(o))) = webread::json_in(&f) else { continue };
            let get = |k: &str| o.iter().find(|(n, _)| n == k).map(|(_, v)| v);
            let (Some(Json::Str(kind)), Some(Json::Str(rec))) = (get("type"), get("file")) else { continue };
            if kind == "dj_mix" {
                out.push(Mix { has_peak: has(get("peak")), saved: f, recording: rec.clone() });
            }
        }
    }
    out
}

/// Whether a `--mix` name is this mix: its recording (with or without its folder and ending) or its saved analysis.
fn is(m: &Mix, n: &str) -> bool {
    let saved = m.saved.to_string_lossy();
    mixcopies::same(&m.saved, Path::new(n)) || [m.recording.as_str(), &saved].iter().any(|p| {
        let name = webread::path_name(p);
        *p == n || name == n || webread::path_stem(name) == n
    })
}

/// The first `--mix` name no saved mix has.
pub(super) fn missing<'a>(all: &[Mix], names: &'a [String]) -> Option<&'a String> {
    names.iter().find(|n| !all.iter().any(|m| is(m, n)))
}

/// Those `--mix` names (`is`); all when it names none.
pub(super) fn only<'a>(all: &'a [Mix], names: &[String]) -> Result<Vec<&'a Mix>, Error> {
    if let Some(n) = missing(all, names) {
        return Err(Error::Py(format!("SystemExit: No saved mix is called {n}")));
    }
    Ok(all.iter().filter(|m| names.is_empty() || names.iter().any(|n| is(m, n))).collect())
}

/// The measurement into its analysis, which keeps its date: the Mixes list goes by when a mix was analysed.
#[cfg(feature = "ffmpeg")]
fn save(f: &Path, peak: Json) -> Result<(), String> {
    let e = |e: std::io::Error| format!("{}: {e}", f.display());
    let modified = std::fs::metadata(f).and_then(|m| m.modified()).map_err(e)?;
    let text = std::fs::read_to_string(f).map_err(e)?;
    let Some((i, (Json::Object(mut o), end))) = text.find('{').and_then(|i| Some((i, store::pyjson::raw_decode_end(&text[i..]).ok()?))) else {
        return Err(format!("{} changed meanwhile", f.display()));
    };
    let around = [&text[..i], &text[i + end..]].map(|t| if t.trim().is_empty() { "" } else { t });
    match o.iter_mut().find(|(k, _)| k == "peak") {
        Some(x) => x.1 = peak,
        None => {
            let i = o.iter().position(|(k, _)| k == "loudness").map_or(o.len(), |i| i + 1);
            o.insert(i, ("peak".into(), peak));
        }
    }
    let mut body = store::pyjson::dumps_indent(&Json::Object(o), false);
    if WIN {
        body = body.replace('\n', "\r\n"); // as the analysis itself is written
    }
    let body = [around[0], &body, around[1]].concat();
    let tmp = PathBuf::from(format!("{}.tmp", f.display()));
    let written = std::fs::write(&tmp, body)
        .and_then(|()| std::fs::File::options().write(true).open(&tmp)?.set_modified(modified))
        .and_then(|()| std::fs::rename(&tmp, f));
    written.map_err(|x| {
        let _ = std::fs::remove_file(&tmp);
        e(x)
    })
}

/// What to do about recordings that aren't there: the drive to connect, when that's it.
pub(super) fn gone(missing: &[String], then: &str) -> String {
    let drive = missing.iter().find_map(|p| {
        let v = p.strip_prefix("/Volumes/")?.split('/').next()?;
        (cfg!(target_os = "macos") && !Path::new("/Volumes").join(v).exists()).then_some(v)
    });
    let n = missing.len();
    format!("{} found, e.g. {}. {}", if n == 1 { "1 recording wasn't".to_string() } else { format!("{n} recordings weren't") }, missing[0], match drive {
        Some(v) => format!("Connect the drive \"{v}\" and {then}."),
        None => format!("Put it back there and {then}."),
    })
}

#[cfg(not(feature = "ffmpeg"))]
pub(super) fn run(_: &Namespace, _: &[String]) -> R {
    not_built("FFmpeg")
}

#[cfg(feature = "ffmpeg")]
pub(super) fn run(ns: &Namespace, dirs: &[String]) -> R {
    let (all, names, again) = (saved_mixes(dirs), strings(ns, "mix"), truthy(ns, "again"));
    let (kept, folders) = (mixcopies::Kept::read(), webread::recording_folders()?);
    // each with its transcoded files to measure; a file of two analyses is measured once
    let mut seen = std::collections::HashSet::new();
    let todo: Vec<(&Mix, Vec<PathBuf>)> = only(&all, &names)?.into_iter().filter_map(|m| {
        let copies: Vec<PathBuf> = mixcopies::of(&m.recording, &kept, &folders).into_iter().map(|f| f.file)
            .filter(|f| if again { f.is_file() } else { mixcopies::to_measure(f, &kept) }).filter(|f| seen.insert(f.clone())).collect();
        (again || !m.has_peak || !copies.is_empty()).then_some((m, copies))
    }).collect();
    if todo.is_empty() {
        println!("{}", if all.is_empty() { "No analysed mixes yet." } else { "Every mix's peak level is already measured (--again measures them anew)." });
        return Ok(Done::Code(ExitCode::SUCCESS));
    }
    let dry = truthy(ns, "dry_run");
    let (mut done, mut missing, mut bad, mut folder) = (0, vec![], vec![], None);
    for (i, (m, copies)) in todo.iter().enumerate() {
        eprintln!("[{}/{}] {}", i + 1, todo.len(), webread::path_name(&m.recording));
        let mut any = false;
        for f in copies {
            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match mixcopies::measure(f, dry) {
                Ok(w) => {
                    eprintln!("  {name}: {w}");
                    any = true;
                }
                Err(e) => {
                    eprintln!("  {e}");
                    bad.push(e);
                }
            }
        }
        done += usize::from(any);
        if m.has_peak && !again {
            continue;
        }
        let rec = if Path::new(&m.recording).is_file() { Some(PathBuf::from(&m.recording)) } else {
            // moved: the file of that name in the DJ app's Recordings folder
            let files = match &folder {
                Some(f) => f,
                None => folder.insert(webread::recording_files()?),
            };
            files.iter().find(|f| f.file_name().is_some_and(|n| n.to_string_lossy() == webread::path_name(&m.recording))).cloned()
        };
        let Some(rec) = rec else {
            eprintln!("  not found");
            missing.push(m.recording.clone());
            continue;
        };
        let got = audio::decode(&rec).map_err(|e| e.to_string()).and_then(|d| {
            let p = json(&analysis::peaks::peaks(&d.stereo, d.sample_rate as f64));
            eprintln!("  {}", words(&p).unwrap_or_else(|| "silence".into()));
            if dry { Ok(()) } else { save(&m.saved, p) }
        });
        match got {
            Ok(()) => done += usize::from(!any),
            Err(e) => {
                eprintln!("  {e}");
                bad.push(e);
            }
        }
    }
    let mut said = vec![];
    if done > 0 {
        said.push(format!("Measured {done} {}{}.", if done == 1 { "mix" } else { "mixes" }, if dry { " (dry run: nothing saved)" } else { "" }));
    }
    if !missing.is_empty() {
        said.push(gone(&missing, "measure again"));
    }
    if let Some(e) = bad.first() {
        said.push(format!("{} couldn't be measured: {e}", bad.len()));
    }
    if done == 0 {
        return Err(Error::Py(format!("SystemExit: {}", said.join(" "))));
    }
    println!("{}", said.join("\n"));
    Ok(Done::Code(ExitCode::SUCCESS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peak_words() {
        let w = |t: &str| words(&store::pyjson::loads(t).unwrap());
        assert_eq!(w(r#"{"db": -0.4, "at": "1:00", "clipping": []}"#).unwrap(), "peak -0.4 dB, no clipping");
        assert_eq!(w(r#"{"db": 0.0, "clipping": [{}]}"#).unwrap(), "peak 0.0 dB, clips in 1 place");
        assert_eq!(w(r#"{"db": 0.0, "clipping": [{}, {}]}"#).unwrap(), "peak 0.0 dB, clips in 2 places");
        assert_eq!(w(r#"{"db": 0.0, "true_db": 0.6, "clipping": [], "at_limit": 0.125}"#).unwrap(), "peak 0.0 dB (true peak +0.6 dB), no clipping, at the limit in 12.5% of its seconds");
        assert_eq!((w(r#"{"db": null, "clipping": []}"#), w("null")), (None, None));
    }

    #[test]
    fn gone_says_where() {
        assert_eq!(gone(&["/nowhere/a.wav".into()], "measure again"), "1 recording wasn't found, e.g. /nowhere/a.wav. Put it back there and measure again.");
        let g = gone(&["/nowhere/a.wav".into(), "/Volumes/no such drive/b.wav".into()], "measure again");
        assert!(!cfg!(target_os = "macos") || g.ends_with("Connect the drive \"no such drive\" and measure again."), "{g}");
    }
}
