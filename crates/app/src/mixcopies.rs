//! A mix's transcoded files (what's uploaded: `mixes --transcode`, or made elsewhere): which they are, and their measured levels. Kept in
//! `mix-copies.json` in the data folder, not in the analysis, which analysing the mix again replaces:
//! {"chosen": {recording: [file]}, "hidden": {recording: [file]}, "measured": {file: {size, mtime, lufs, db, true_db, clips,
//! again}}}; `again`: what transcode.rs recommends making an MP3 with that came out too high, as its job's options. "heard": {recording: {size,
//! mtime, ...}}: what transcode.rs measured of it.
//! Found by themselves: the FLAC and MP3 of the recording's name beside it, and transcode.rs's "<name> transcoded.*".

use super::webread::{self as wr, body, obj, s};
use super::webwrite::{self as ww, pystr, value_err};
use super::*;
use crate::web::Ctx;
use std::sync::Mutex;

type J = Result<Json, Error>;
type Body = [(String, Json)];
type Obj = Vec<(String, Json)>;

/// What transcode.rs adds to the name of a file that would have the recording's own (a WAV of a WAV).
pub(super) const ADDED: &str = " transcoded";

fn store_path() -> PathBuf {
    host::home().join("mix-copies.json")
}

fn key<'a>(o: &'a [(String, Json)], k: &str) -> Option<&'a Json> {
    o.iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

/// The object at `k`, made when it isn't there.
fn part<'a>(o: &'a mut Obj, k: &str) -> &'a mut Obj {
    if !matches!(key(o, k), Some(Json::Object(_))) {
        o.retain(|(n, _)| n != k);
        o.push((k.into(), Json::Object(vec![])));
    }
    match o.iter_mut().find(|(n, _)| n == k) {
        Some((_, Json::Object(x))) => x,
        _ => unreachable!(),
    }
}

fn set(o: &mut Obj, k: &str, v: Json) {
    match o.iter_mut().find(|(n, _)| n == k) {
        Some(x) => x.1 = v,
        None => o.push((k.into(), v)),
    }
}

/// Everything kept, read once for many mixes.
pub(super) struct Kept(Obj);

impl Kept {
    /// Nothing when there's no file yet, or it can't be read (`change` says so then).
    pub(super) fn read() -> Kept {
        Kept(match std::fs::read_to_string(store_path()).ok().and_then(|t| pyjson::loads(&t).ok()) {
            Some(Json::Object(o)) => o,
            _ => vec![],
        })
    }

    fn files(&self, what: &str, recording: &str) -> Vec<String> {
        match key(&self.0, what) {
            Some(Json::Object(o)) => match key(o, recording) {
                Some(Json::List(l)) => l.iter().filter_map(|x| match x { Json::Str(x) => Some(x.clone()), _ => None }).collect(),
                _ => vec![],
            },
            _ => vec![],
        }
    }

    /// The files chosen as a mix's, whichever mix.
    pub(super) fn all_chosen(&self) -> Vec<PathBuf> {
        match key(&self.0, "chosen") {
            Some(Json::Object(o)) => o.iter().flat_map(|(rec, _)| self.files("chosen", rec)).map(PathBuf::from).collect(),
            _ => vec![],
        }
    }

    fn measured(&self, file: &Path) -> Option<&Json> {
        match key(&self.0, "measured") {
            Some(Json::Object(o)) => key(o, &file.to_string_lossy()),
            _ => None,
        }
    }
}

fn change(f: impl FnOnce(&mut Obj)) -> Result<(), Error> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let p = store_path();
    let mut o = match std::fs::read_to_string(&p) {
        Ok(t) => match pyjson::loads(&t) {
            Ok(Json::Object(o)) => o,
            _ => return value_err(format!("{} can't be read: delete it to start it anew", p.display())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(e.into()),
    };
    f(&mut o);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension(format!("{}.tmp", std::process::id())); // the page and a job may both write
    std::fs::write(&tmp, pyjson::dumps_indent(&Json::Object(o), false))?;
    std::fs::rename(&tmp, &p)?;
    Ok(())
}

/// A file of this mix, and whether it's this recording's by choice (not by its name).
pub(super) struct Found {
    pub file: PathBuf,
    pub chosen: bool,
}

/// The same file, however it's written.
pub(super) fn same(a: &Path, b: &Path) -> bool {
    a == b || match (std::fs::canonicalize(a), std::fs::canonicalize(b)) { (Ok(a), Ok(b)) => a == b, _ => false }
}

/// Where a recording is: where the analysis says, else the file of that name in the DJ app's Recordings folder (it was moved).
pub(super) fn recording_at(recording: &str, folders: &[String]) -> Option<PathBuf> {
    let p = PathBuf::from(recording);
    if p.is_file() {
        return Some(p);
    }
    folders.iter().map(|d| Path::new(d).join(wr::path_name(recording))).find(|p| p.is_file())
}

/// The names looked for beside a recording.
fn names(recording: &str) -> Vec<String> {
    let name = wr::path_name(recording);
    let stem = wr::path_stem(name);
    let mut out = vec![format!("{stem}{ADDED}.wav"), format!("{stem}.flac"), format!("{stem}{ADDED}.flac"), format!("{stem}.mp3"), format!("{stem}{ADDED}.mp3")];
    out.retain(|n| !n.eq_ignore_ascii_case(name));
    out
}

pub(super) fn of(recording: &str, kept: &Kept, folders: &[String]) -> Vec<Found> {
    let at = recording_at(recording, folders).unwrap_or_else(|| PathBuf::from(recording));
    let dir = at.parent().unwrap_or(Path::new("")).to_path_buf();
    let (chosen, hidden) = (kept.files("chosen", recording), kept.files("hidden", recording));
    // a drive that isn't connected: what was measured there still shows
    let away = dir.as_os_str().is_empty() || !dir.is_dir();
    let mut out: Vec<Found> = names(recording).iter().map(|n| dir.join(n))
        .filter(|f| !hidden.iter().any(|h| Path::new(h) == f) && if away { kept.measured(f).is_some() } else { f.is_file() && !same(f, &at) })
        .map(|file| Found { file, chosen: false }).collect();
    for c in chosen {
        let file = PathBuf::from(c);
        if !out.iter().any(|f| same(&f.file, &file)) {
            out.push(Found { file, chosen: true });
        }
    }
    out
}

/// A file's size and date, as they're kept with its levels.
fn stamp(f: &Path) -> Option<(i64, i64)> {
    let m = std::fs::metadata(f).ok().filter(|m| m.is_file())?;
    Some((m.len() as i64, library::pathpy::mtime_parts(&m).ok()?.0))
}

/// The levels kept for a file: none when it changed since.
fn levels<'a>(f: &Path, kept: &'a Kept) -> Option<&'a Obj> {
    let Some(Json::Object(o)) = kept.measured(f) else { return None };
    let int = |k: &str| match key(o, k) { Some(Json::Int(i)) => Some(*i), _ => None };
    stamp(f).is_none_or(|(size, date)| int("size") == Some(size) && int("mtime") == Some(date)).then_some(o)
}

/// Whether it's there and not measured yet.
pub(super) fn to_measure(f: &Path, kept: &Kept) -> bool {
    f.is_file() && levels(f, kept).is_none()
}

pub(super) fn unmeasured(recording: &str, kept: &Kept, folders: &[String]) -> usize {
    of(recording, kept, folders).iter().filter(|f| to_measure(&f.file, kept)).count()
}

/// Measure one, and keep it (not in a dry run). What it is in words: "-14.0 LUFS, peak -1.9 dB".
#[cfg(feature = "ffmpeg")]
pub(super) fn measure(f: &Path, dry: bool) -> Result<String, String> {
    use analysis::np::py_round;
    let before = stamp(f);
    let d = audio::decode(f).map_err(|e| e.to_string())?;
    let sr = d.sample_rate as f64;
    let lufs = analysis::peaks::lufs(&d.stereo, sr).ok_or_else(|| format!("{}: no sound in it", f.display()))?;
    let p = analysis::peaks::peaks(&d.stereo, sr);
    let db = |x: f64| Json::Float(py_round(x, 1) + 0.0);
    let Some((size, date)) = before.filter(|b| stamp(f) == Some(*b)) else { return Err(format!("{} changed meanwhile", f.display())) };
    let o = vec![("size", Json::Int(size)), ("mtime", Json::Int(date)), ("lufs", db(lufs)), ("db", p.db.map_or(Json::Null, db)),
                 ("true_db", p.true_db.map_or(Json::Null, db)), ("clips", Json::Int(p.clipping.len() as i64))];
    if !dry {
        change(|all| set(part(all, "measured"), &f.to_string_lossy(), obj(o))).map_err(|e| webjobs::message(&e))?;
    }
    Ok(format!("{:.1} LUFS{}", py_round(lufs, 1) + 0.0, p.true_db.map_or(String::new(), |x| format!(", peak {:.1} dB", py_round(x, 1) + 0.0))))
}

pub(super) fn true_db(f: &Path) -> Option<f64> {
    match key(levels(f, &Kept::read())?, "true_db") { Some(Json::Float(x)) => Some(*x), Some(Json::Int(i)) => Some(*i as f64), _ => None }
}

/// What transcode.rs measured of a recording: none when that changed since.
pub(super) fn heard(rec: &Path) -> Option<Obj> {
    let all = Kept::read().0;
    let Some(Json::Object(o)) = key(&all, "heard").and_then(|x| match x { Json::Object(o) => key(o, &rec.to_string_lossy()), _ => None }) else { return None };
    let (size, date) = stamp(rec)?;
    (key(o, "size") == Some(&Json::Int(size)) && key(o, "mtime") == Some(&Json::Int(date))).then(|| o.clone())
}

pub(super) fn keep_heard(rec: &Path, mut o: Obj) -> Result<(), Error> {
    let Some((size, date)) = stamp(rec) else { return Ok(()) };
    o.extend([("size".into(), Json::Int(size)), ("mtime".into(), Json::Int(date))]);
    change(|all| set(part(all, "heard"), &rec.to_string_lossy(), Json::Object(o)))
}

/// What to make a measured file again with: gone when it's measured anew.
pub(super) fn keep_again(f: &Path, options: Json) -> Result<(), Error> {
    change(|all| set(part(part(all, "measured"), &f.to_string_lossy()), "again", options))
}

/// This file is this recording's from now on.
pub(super) fn choose(recording: &str, file: &Path, folders: &[String]) -> Result<(), Error> {
    let f = file.to_string_lossy().into_owned();
    let known = of(recording, &Kept(vec![]), folders).iter().any(|x| same(&x.file, file)); // by its name
    change(|all| {
        let hidden = part(all, "hidden");
        if let Some((_, Json::List(l))) = hidden.iter_mut().find(|(k, _)| k == recording) {
            l.retain(|x| !matches!(x, Json::Str(x) if same(Path::new(x), file)));
        }
        if known {
            return;
        }
        let chosen = part(all, "chosen");
        match chosen.iter_mut().find(|(k, _)| k == recording) {
            Some((_, Json::List(l))) => if !l.iter().any(|x| matches!(x, Json::Str(x) if same(Path::new(x), file))) { l.push(s(f)) },
            _ => set(chosen, recording, Json::List(vec![s(f)])),
        }
    })
}

/// ... and not any more; the file itself stays.
fn forget(recording: &str, file: &str, folders: &[String]) -> Result<(), Error> {
    let known = of(recording, &Kept::read(), folders).iter().any(|x| !x.chosen && x.file == Path::new(file));
    change(|all| {
        if let Some((_, Json::List(l))) = part(all, "chosen").iter_mut().find(|(k, _)| k == recording) {
            l.retain(|x| !matches!(x, Json::Str(x) if x == file));
        }
        if known {
            let hidden = part(all, "hidden");
            match hidden.iter_mut().find(|(k, _)| k == recording) {
                Some((_, Json::List(l))) => l.push(s(file)),
                _ => set(hidden, recording, Json::List(vec![s(file)])),
            }
        }
    })
}

/// "copies" of /api/saved-file: {files: [{file, kind, chosen, gone, lufs, true_db, clips}] (null: not measured), folder (the
/// recording's), there (whether it's there), dropped (it was a copy of a file dropped on the page, gone now), can_browse}.
pub(super) fn for_page(recording: &str) -> Result<Json, Error> {
    let (kept, folders) = (Kept::read(), wr::recording_folders()?);
    let files = of(recording, &kept, &folders).into_iter().map(|f| {
        let l = levels(&f.file, &kept);
        let level = |k: &str| l.and_then(|o| key(o, k)).cloned().unwrap_or(Json::Null);
        let path = f.file.to_string_lossy().into_owned();
        let kind = wr::path_suffix(wr::path_name(&path)).trim_start_matches('.').to_uppercase();
        obj(vec![("file", s(path)), ("kind", s(kind)), ("chosen", Json::Bool(f.chosen)), ("gone", Json::Bool(!f.file.is_file())),
                 ("lufs", level("lufs")), ("true_db", level("true_db")), ("clips", level("clips")), ("again", level("again"))])
    }).collect();
    let at = recording_at(recording, &folders);
    let folder = at.as_deref().unwrap_or(Path::new(recording)).parent().map(|p| p.display().to_string()).unwrap_or_default();
    let container = std::env::var("TRACK_ANALYZER_CONTAINER").as_deref() == Ok("1");
    Ok(obj(vec![("files", Json::List(files)), ("folder", s(folder)), ("there", Json::Bool(at.is_some())), ("dropped", Json::Bool(at.is_none() && webmedia::was_dropped(recording))), ("can_browse", Json::Bool(wr::can_browse(container)))]))
}

/// POST /api/mix-copies {id, do}: "choose" ({browse} or {path}) and "forget" ({file}) a file of the mix; "folder": the system's dialog
/// for where to transcode to; "plan" ({formats, folder}): what transcoding would make.
pub fn route(c: &Ctx, b: &Body) -> J {
    let data = wr::json_in(&wr::saved_path(&c.dirs, &pystr(body(b, "id")?))?)?;
    let rec = match &data {
        Some(d @ Json::Object(o)) if ww::dget(d, "type")? == Some(&s("dj_mix")) => match key(o, "file") { Some(Json::Str(f)) => f.clone(), _ => String::new() },
        _ => String::new(),
    };
    if rec.is_empty() {
        return value_err("not a mix analysis");
    }
    let folders = wr::recording_folders()?;
    let at = recording_at(&rec, &folders);
    let given = |k: &str| ww::get(b, k).filter(|v| v.truthy()).map(pystr).unwrap_or_default().trim().to_string();
    let start = || {
        let d = Some(PathBuf::from(given("folder"))).filter(|d| d.is_dir())
            .or_else(|| at.as_deref().and_then(Path::parent).map(Path::to_path_buf)).filter(|d| d.is_dir());
        d.unwrap_or_else(|| PathBuf::from(std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default()))
    };
    let cancelled = || Ok(obj(vec![("cancelled", Json::Bool(true))]));
    match given("do").as_str() {
        "choose" => {
            let path = if ww::get(b, "browse").is_some_and(|v| v.truthy()) {
                match ww::pick_audio(start(), "Choose this mix's transcoded file")? { Some(p) => p, None => return cancelled() }
            } else { given("path").trim_matches(['"', '\'']).to_string() };
            let f = PathBuf::from(&path);
            if path.is_empty() {
                return value_err("Give the file's path.");
            }
            if !f.is_absolute() || !f.is_file() {
                return value_err(format!("No such file: {path} (give the full path)"));
            }
            if !crate::media::AUDIO_EXTS.contains(&wr::path_suffix(wr::path_name(&path)).to_lowercase().as_str()) {
                return value_err(format!("{} isn't an audio file", wr::path_name(&path)));
            }
            if at.as_deref().is_some_and(|r| same(r, &f)) {
                return value_err("That's the recording itself.");
            }
            choose(&rec, &f, &folders)?;
        }
        "forget" => forget(&rec, &pystr(body(b, "file")?), &folders)?,
        "folder" => return match ww::pick_folder(start(), "Choose the folder to transcode into")? {
            Some(p) => Ok(obj(vec![("path", s(p))])),
            None => cancelled(),
        },
        "plan" => {
            let Some(at) = at else { return value_err(format!("the recording isn't at {rec} any more")) };
            let formats = transcode::formats(&given("formats")).map_err(|e| Error::Py(format!("ValueError: {e}")))?;
            let dir = transcode::folder(&given("folder"), &at).map_err(|e| Error::Py(format!("ValueError: {e}")))?;
            return Ok(obj(vec![("files", Json::List(formats.iter().map(|f| {
                let out = transcode::target(&at, &dir, f);
                obj(vec![("name", s(wr::path_name(&out.to_string_lossy()))), ("exists", Json::Bool(out.exists()))])
            }).collect()))]));
        }
        _ => return value_err("unknown request"),
    }
    for_page(&rec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_found_beside_the_recording() {
        let d = std::env::temp_dir().join(format!("djta-copies-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["a.wav", "a.flac", "a.mp3", "a transcoded.wav", "ab.mp3"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let found = |rec: &str, kept: &str| {
            let Json::Object(k) = pyjson::loads(kept).unwrap() else { panic!() };
            of(&d.join(rec).to_string_lossy(), &Kept(k), &[]).iter().map(|f| f.file.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>()
        };
        assert_eq!(found("a.wav", "{}"), ["a transcoded.wav", "a.flac", "a.mp3"]);
        assert_eq!(found("a.flac", "{}"), ["a transcoded.wav", "a.mp3"], "never the recording");
        let (rec, flac, other) = (d.join("a.wav"), d.join("a.flac"), d.join("ab.mp3"));
        let of_rec = |f: &Path| obj(vec![(rec.to_str().unwrap(), Json::List(vec![s(f.to_str().unwrap())]))]);
        let kept = pyjson::dumps(&obj(vec![("hidden", of_rec(&flac)), ("chosen", of_rec(&other))]));
        assert_eq!(found("a.wav", &kept), ["a transcoded.wav", "a.mp3", "ab.mp3"]);
        assert_eq!(recording_at("/nowhere/a.wav", &[d.display().to_string()]), Some(rec));
        // levels measured are only good for the file as it was
        let (size, date) = stamp(&flac).unwrap();
        let k = |size: i64| Kept(vec![("measured".into(), Json::Object(vec![(flac.to_string_lossy().into_owned(),
            obj(vec![("size", Json::Int(size)), ("mtime", Json::Int(date))]))]))]);
        assert_eq!((to_measure(&flac, &k(size)), to_measure(&flac, &k(size + 1)), to_measure(&flac, &Kept(vec![]))), (false, true, true));
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(found("a.wav", "{}"), [""; 0]);
    }
}
