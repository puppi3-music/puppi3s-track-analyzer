//! `stems-export` (2.1 stems, Phase 4; docs/notes/stems.md, "Exports"): tracks' stems written as files, by a profile
//! (four stems, every stem, an Ableton folder, DJ tools) and a format (crates/stems' `export`). A child of native.rs,
//! built with the decoder.
//! - Stems not in the cache yet are made first, as `stems-cache --make` makes them (the same checks and queue).
//! - Into the exports folder (the Setup tab's, else Music/Track Analyzer Stems in the user's home), a subfolder per
//!   profile; `--to` for one run.
//! - Each file gets the track's artist, title, genre, BPM, key and cover: the collection's BPM and key (Traktor's when
//!   it has them, as the list shows), the file's own artist and title.
//! - A file there already is replaced only when the app wrote it (it has the `TRACK_ANALYZER_STEM` tag); a track
//!   whose name is taken by any other file is skipped, so nothing of the user's is ever written over.
//! - Each run is kept in `stems-exports.json` (its files with their sizes and times, the folders it made): `--undo`
//!   deletes the last run's files that haven't changed since, then the folders it made once they're empty.

use super::stemcache::{self, fail, gb, number, save, setting};
use super::webread::{obj, s};
use super::*;
use ::stems::export::{self as ex, Track};
use library::colledit;

/// A line of the answer: on stdout, or in a page's job in its log.
macro_rules! say {
    ($($t:tt)*) => {{
        let m = format!($($t)*);
        if host::job_mode() { host::log(&m) } else { println!("{m}") }
    }};
}

/// settings.json's key: the exports folder the Setup tab sets
pub(super) const FOLDER: &str = "stems_export_folder";
/// The runs `--undo` takes back, the newest last
const RUNS: &str = "stems-exports.json";

/// Traktor's own stems asked for as a stem file: they are one already.
const TK_AS_STEM_FILE: &str = "Traktor's stems are a Traktor stem file already: for a stem file, pick Fast, Best or Best+ \
                               (or another profile for Traktor's stems).";

/// Now in UTC, ISO 8601 ("2026-12-19T12:00:00Z"), for a stem file's encoder JSON.
pub(super) fn utc_now() -> String {
    match library::localtime::gm(library::localtime::now()).map(|t| library::localtime::fields(&t)) {
        Some([y, mo, d, h, mi, se]) => format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{se:02}Z"),
        None => String::new(),
    }
}
const KEEP_RUNS: usize = 20;

/// Music/Track Analyzer Stems in the user's home (the data folder's when there's no home).
fn default_folder() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(host::home)
        .join("Music").join("Track Analyzer Stems")
}

/// The exports folder: the Setup tab's choice, else Music/Track Analyzer Stems.
pub(super) fn folder() -> PathBuf {
    match setting(FOLDER) {
        Some(Json::Str(p)) if !p.is_empty() => PathBuf::from(p),
        _ => default_folder(),
    }
}

/// Saves the exports folder (None: back to the default).
pub(super) fn set_folder(p: Option<&Path>) -> Result<(), Error> {
    save(FOLDER, p.map(|p| s(p.display().to_string())))
}

/// A folder as the page shows it: the user's home as "~" (macOS and Linux).
fn shown(p: &Path) -> String {
    match std::env::var_os("HOME").filter(|h| !h.is_empty() && !cfg!(windows)).map(PathBuf::from) {
        Some(h) if p.starts_with(&h) => format!("~/{}", p.strip_prefix(&h).unwrap_or(p).display()),
        _ => p.display().to_string(),
    }
}

/// A profile's subfolder in the exports folder.
fn subfolder(p: &ex::Profile) -> &'static str {
    match p.key {
        "four" => "Four stems",
        "full" => "Every stem",
        "ableton" => "Ableton",
        "traktor" => "Traktor stem files",
        _ => "DJ tools",
    }
}

/// The track's tags and name fields: artist and title from the file (else its name), genre, BPM and key from the
/// collection as the list shows them (Traktor's first; the file's genre when it has none), the file's cover.
pub(super) fn track_of(con: &mut Con, p: &str) -> Track {
    let path = Path::new(p);
    let f = tags::TagFile::open(path, true).ok().flatten();
    let tag = |k: &str| f.as_ref().and_then(|f| f.get(k)).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let row = colledit::track_row(con, p).ok().flatten().unwrap_or_default();
    let text = |v: Value| match v {
        Value::Text(t) if !t.trim().is_empty() => Some(t.trim().to_string()),
        _ => None,
    };
    let mut tags: Vec<(String, String)> = vec![];
    let mut fields: Vec<(String, String)> = vec![];
    if let Some(g) = text(row.or(&["my_genre", "genre"])).or_else(|| tag("genre")) {
        tags.push(("genre".into(), g));
    }
    for (k, v) in colledit::wanted(&row, &["bpm".into(), "key".into()], false).unwrap_or_default() {
        fields.push((if k == "initialkey" { "key" } else { k }.to_string(), v.clone()));
        tags.push((k.to_string(), v));
    }
    if let Some(c) = text(row.or(&["traktor_camelot", "cnn_camelot", "camelot"])) {
        fields.push(("camelot".into(), c));
    }
    Track {
        artist: tag("artist").unwrap_or_default(),
        title: tag("title").unwrap_or_else(|| path.file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned())),
        tags,
        fields,
        cover: tags::cover::cover(path).ok().flatten(),
    }
}

/// A file the app wrote (it has the stem's tag): one an export may replace.
fn ours(p: &Path) -> bool {
    ::stems::stemfile::is_ours(p) || tags::TagFile::open(p, true).ok().flatten().and_then(|f| f.get_custom(ex::STEM_TAG)).is_some()
}

/// `d` and those of its parents that aren't there, the deepest first: the folders writing into `d` makes.
fn missing_dirs(d: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    let mut cur = Some(d);
    while let Some(c) = cur.filter(|c| !c.as_os_str().is_empty() && !c.exists()) {
        v.push(c.to_path_buf());
        cur = c.parent();
    }
    v
}

/// The folders an export made for a track it then didn't write (`missing_dirs`' list) removed again: only empty ones.
fn unmake(dirs: &[PathBuf]) {
    for d in dirs {
        let _ = std::fs::remove_dir(d);
    }
}

/// A path as a drive that ignores case (macOS's, Windows') sees it: two that give the same are the same file there.
fn same_name(p: &Path) -> String {
    p.display().to_string().to_lowercase()
}

/// A file's modification time in ns since 1970 (0 when the drive doesn't say).
fn mtime_ns(p: &Path) -> i64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i64)
}

fn runs_path() -> PathBuf {
    host::home().join(RUNS)
}

/// One of stems-exports.json's lists.
fn saved_list(k: &str) -> Vec<Json> {
    let o = match std::fs::read_to_string(runs_path()).ok().and_then(|t| store::pyjson::loads(&t).ok()) {
        Some(Json::Object(o)) => o,
        _ => vec![],
    };
    match o.into_iter().find(|(n, _)| n == k) {
        Some((_, Json::List(l))) => l,
        _ => vec![],
    }
}

/// stems-exports.json's lists: the runs (the newest last) and the DJ-tools files (`DjTool`).
fn load_all() -> (Vec<Json>, Vec<Json>) {
    (saved_list("runs"), saved_list("dj_tools"))
}

/// Every folder an export wrote into (a profile's subfolder of the exports folder or of `--to`), for `scan_skips`:
/// the saved list, which keeps them after their runs are dropped (only the last KEEP_RUNS are kept), and `runs`'.
fn export_folders(runs: &[Json]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let saved = saved_list("folders");
    for f in saved.iter().chain(runs.iter().filter_map(|r| field(r, "folder"))) {
        if let Json::Str(f) = f
            && !out.contains(f)
        {
            out.push(f.clone());
        }
    }
    out
}

fn load_runs() -> Vec<Json> {
    load_all().0
}

fn save_all(runs: &[Json], dj: &[Json]) -> Result<(), Error> {
    let from = runs.len().saturating_sub(KEEP_RUNS);
    let folders = export_folders(runs).into_iter().map(s).collect();
    let j = obj(vec![("runs", Json::List(runs[from..].to_vec())), ("dj_tools", Json::List(dj.to_vec())),
                     ("folders", Json::List(folders))]);
    let p = runs_path();
    write_json(&p, &j).map_err(|e| fail(format!("{}: {e}", p.display())))
}

/// `j` into `p` through a temporary file of this writer's own (the page's server and a job can both write one of
/// these files: a shared temporary name would let one rename the other's half-written file, or fail).
pub(super) fn write_json(p: &Path, j: &Json) -> std::io::Result<()> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let tmp = p.with_extension(format!("json.{}-{n}.tmp", std::process::id()));
    let r = std::fs::write(&tmp, store::pyjson::dumps(j)).and_then(|_| std::fs::rename(&tmp, p));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

fn save_runs(runs: &[Json]) -> Result<(), Error> {
    save_all(runs, &load_all().1)
}

/// A file the DJ-tools profile wrote, for the sync's Stems step: the track it was made from, and how far the
/// track's beat grid moves in it (ms: the track's decoder offset taken off, the file's own put on; 0 for WAV, AIFF
/// and FLAC made from a WAV, AIFF or FLAC).
pub(super) struct DjTool {
    pub path: String,
    pub source: String,
    pub shift_ms: f64,
}

/// The DJ-tools files that are still there, oldest first.
pub(super) fn dj_tools() -> Vec<DjTool> {
    load_all().1.iter().filter_map(|d| {
        let (Some(Json::Str(path)), Some(Json::Str(source))) = (field(d, "path"), field(d, "source")) else { return None };
        let shift_ms = match field(d, "shift_ms") {
            Some(Json::Float(f)) => *f,
            Some(Json::Int(i)) => *i as f64,
            _ => 0.0,
        };
        // a Traktor stem file an earlier version remembered: left out (the track twice in the collection)
        (Path::new(path).is_file() && !path.to_lowercase().ends_with(".stem.mp4"))
            .then(|| DjTool { path: path.clone(), source: source.clone(), shift_ms })
    }).collect()
}

/// `files` written from `source` remembered (a file written again takes its new place in the list); files no
/// longer there forgotten.
fn remember_dj(source: &str, files: &[(PathBuf, f64)]) -> Result<(), Error> {
    let (runs, mut dj) = load_all();
    let new: Vec<String> = files.iter().map(|(p, _)| p.display().to_string()).collect();
    dj.retain(|d| matches!(field(d, "path"), Some(Json::Str(p)) if Path::new(p).is_file() && !new.contains(p)));
    for (p, shift) in files {
        dj.push(obj(vec![("path", s(p.display().to_string())), ("source", s(source)), ("shift_ms", Json::Float(*shift))]));
    }
    save_all(&runs, &dj)
}

/// The folders the scan leaves out: the exports folder's profile subfolders, and every folder an export wrote into
/// (one `--to` chose too, however many exports ago), so stems never become tracks of their own.
pub(super) fn scan_skips() -> Vec<String> {
    let root = folder();
    let mut out: Vec<String> = ex::PROFILES.iter().map(|p| root.join(subfolder(p)).display().to_string()).collect();
    for f in export_folders(&load_runs()) {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

/// How far a beat grid moves from the track to a file made from it (DjTool's shift_ms). Traktor's time is the
/// decoder's plus the file's offset (`grids::audio_offset`). The stems are in the track's decoded time, so the track's
/// offset comes off; the file's goes on, with what the decoder keeps in front of the file's audio (`decode_delay`:
/// AAC's lead-in, which the .m4a marks as before its start and Traktor leaves out, so for AAC the two cancel). The
/// click test set (`tests::click_set`) shows both: MP3 decoded at 1000 ms, Traktor at 1051.2; AAC decoded at 1023.2
/// ms, Traktor at 1000.
fn grid_shift(source: &str, source_rate: u32, file: &Path, rate: u32, codec: audio::Codec) -> f64 {
    let off = |p: &str| super::grids::audio_offset(p).unwrap_or(0) as f64;
    let own = off(&file.display().to_string()) + ex::decode_delay(codec) as f64;
    let shift = own / f64::from(rate.max(1)) - off(source) / f64::from(source_rate.max(1));
    (shift * 1e6).round() / 1e3
}

fn field<'a>(o: &'a Json, k: &str) -> Option<&'a Json> {
    match o {
        Json::Object(v) => v.iter().find(|(n, _)| n == k).map(|(_, v)| v),
        _ => None,
    }
}

fn int(o: &Json, k: &str) -> i64 {
    match field(o, k) {
        Some(Json::Int(i)) => *i,
        _ => 0,
    }
}

fn strs(o: &Json, k: &str) -> Vec<String> {
    match field(o, k) {
        Some(Json::List(l)) => l.iter().filter_map(|v| if let Json::Str(s) = v { Some(s.clone()) } else { None }).collect(),
        _ => vec![],
    }
}

/// "2026-12-18 01:06", local time.
fn when(secs: i64) -> String {
    library::localtime::local(secs).map_or(String::new(), |tm| {
        let [y, mo, d, h, mi, _] = library::localtime::fields(&tm);
        format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
    })
}

/// One run as stems-exports.json keeps it.
struct Run {
    at: i64,
    profile: &'static str,
    format: &'static str,
    folder: PathBuf,
    /// path, bytes, mtime in ns
    files: Vec<(PathBuf, u64, i64)>,
    dirs: Vec<PathBuf>,
}

impl Run {
    fn json(&self) -> Json {
        obj(vec![
            ("at", Json::Int(self.at)),
            ("profile", s(self.profile)),
            ("format", s(self.format)),
            ("folder", s(self.folder.display().to_string())),
            ("files", Json::List(self.files.iter().map(|(p, b, t)| obj(vec![("path", s(p.display().to_string())),
                ("bytes", Json::Int(*b as i64)), ("mtime_ns", Json::Int(*t))])).collect())),
            ("dirs", Json::List(self.dirs.iter().map(|d| s(d.display().to_string())).collect())),
        ])
    }
}

/// The last export, for the page: when, its profile and folder, how many files (None: no export to undo).
pub(super) fn last_run() -> Json {
    load_runs().last().map_or(Json::Null, |r| {
        let files = match field(r, "files") {
            Some(Json::List(l)) => l.len(),
            _ => 0,
        };
        obj(vec![("when", s(when(int(r, "at")))), ("profile", field(r, "profile").cloned().unwrap_or(Json::Null)),
                 ("folder", field(r, "folder").cloned().unwrap_or(Json::Null)), ("files", Json::Int(files as i64))])
    })
}

/// `--undo`: the last run's files that are as it wrote them are deleted (a file changed since, or replaced by a later
/// export, is kept), then the folders it made, once empty. One that can't be deleted (open in another app: Windows
/// won't delete an open file) stays in the record, so an undo again retries it.
fn undo(dry: bool) -> Result<(), Error> {
    let mut runs = load_runs();
    let Some(last) = runs.pop() else {
        say!("No export to undo.");
        return Ok(());
    };
    let (mut gone, mut kept, mut missing) = (0usize, 0usize, 0usize);
    let mut busy: Vec<Json> = vec![];
    if let Some(Json::List(files)) = field(&last, "files") {
        for f in files {
            let Some(Json::Str(p)) = field(f, "path") else { continue };
            let p = Path::new(p);
            match std::fs::metadata(p) {
                Err(_) => missing += 1,
                Ok(m) if m.len() as i64 == int(f, "bytes") && mtime_ns(p) == int(f, "mtime_ns") => {
                    if dry || std::fs::remove_file(p).is_ok() {
                        gone += 1;
                    } else {
                        busy.push(f.clone());
                    }
                }
                Ok(_) => kept += 1,
            }
        }
    }
    let mut dirs = strs(&last, "dirs");
    dirs.sort_by_key(|d| std::cmp::Reverse(Path::new(d).components().count()));
    let mut dirs_gone = 0;
    if !dry {
        for d in &dirs {
            if std::fs::remove_dir(d).is_ok() {  // only an empty one
                dirs_gone += 1;
            }
        }
        if !busy.is_empty() {
            let mut left = last.clone();
            if let Json::Object(o) = &mut left
                && let Some((_, v)) = o.iter_mut().find(|(k, _)| k == "files")
            {
                *v = Json::List(busy.clone());
            }
            runs.push(left);
        }
        save_runs(&runs)?;
    }
    let mut also = vec![];
    if kept > 0 {
        also.push(format!("{kept} changed since and kept"));
    }
    if missing > 0 {
        also.push(format!("{missing} already gone"));
    }
    if !busy.is_empty() {
        also.push(format!("{} couldn't be deleted (open in another app?): undo again to retry", busy.len()));
    }
    if dirs_gone > 0 {
        also.push(format!("{dirs_gone} empty folder{} it made removed", if dirs_gone == 1 { "" } else { "s" }));
    }
    say!("{}the export of {}: {gone} file{} deleted{}.", if dry { "Dry run, would undo " } else { "Undid " }, when(int(&last, "at")),
         if gone == 1 { "" } else { "s" }, if also.is_empty() { String::new() } else { format!(" ({})", also.join("; ")) });
    Ok(())
}

/// Simple's one other format per profile: smaller files at the default's kind.
fn smaller(p: &ex::Profile) -> &'static str {
    match p.key {
        "ableton" => "wav24",
        "dj-tools" => "aiff16",
        "traktor" => "stem",
        _ => "flac16",
    }
}

fn default_kbps(f: &ex::Format) -> Option<u32> {
    match f.codec {
        audio::Codec::Aac { kbps } | audio::Codec::Mp3 { kbps } | audio::Codec::Opus { kbps } => Some(kbps),
        _ => None,
    }
}

/// How the files are written, as asked: checked the same for the command and the page.
struct Asked {
    profile: &'static ex::Profile,
    format: &'static ex::Format,
    kbps: Option<u32>,
    rate: Option<u32>,
    template: String,
}

impl Asked {
    /// `names`: what the names' template is called where it was typed ("--template"; the dialog's "Names").
    fn check(profile: &str, format: &str, bitrate: Option<f64>, rate: &str, template: &str, names: &str) -> Result<Asked, Error> {
        let profile = ex::profile(if profile.is_empty() { "four" } else { profile })
            .ok_or_else(|| fail(format!("--profile takes four, full, ableton, dj-tools or traktor, not {profile:?}")))?;
        let format = ex::format(if format.is_empty() { profile.format } else { format })
            .ok_or_else(|| fail(format!("--format: no format {format:?}")))?;
        if !ex::fits(profile, format) {
            return Err(fail(if profile.key == "traktor" {
                format!("--profile traktor writes Traktor stem files only: leave --format out (or --format stem), not {}", format.key)
            } else {
                format!("--format stem is for --profile traktor (a Traktor stem file), not {}", profile.key)
            }));
        }
        let top = if format.key == "mp3" { 320.0 } else { 512.0 };
        let kbps = match bitrate {
            None => None,
            Some(_) if !format.lossy() => return Err(fail(format!("--bitrate is for aac, mp3 and opus, not {}", format.key))),
            Some(k) if (32.0..=top).contains(&k) => Some(k as u32),
            Some(k) => return Err(fail(format!("--bitrate for {} takes 32 to {top}, not {k}", format.key))),
        };
        let rate = match rate {
            "" | "source" => None,
            "44100" if format.key == "stem" => return Err(fail("--rate: a Traktor stem file keeps the track's own rate (48 kHz at most): leave --rate out")),
            "44100" => Some(44_100),
            r => return Err(fail(format!("--rate takes source or 44100, not {r:?}"))),
        };
        let template = if template.trim().is_empty() { ex::TEMPLATE.to_string() } else { template.to_string() };
        ex::name(&template, &Track::default(), "Drums", profile.key).map_err(|e| fail(format!("{names}: {e}")))?;
        Ok(Asked { profile, format, kbps, rate, template })
    }

    fn options(&self) -> ex::Options<'_> {
        ex::Options { profile: self.profile, format: self.format, kbps: self.kbps, rate: self.rate, template: &self.template, replace: true,
                      offset: 0, maker: "" }
    }
}

/// A track's entry before its stems are made: the model's stems at the file's rate and length (for the plan, the
/// names and the sizes; nothing is read but the header).
fn faux_entry(p: &str, picked: &stemcache::Picked) -> ::stems::Entry {
    let r = audio::Reader::open(Path::new(p)).map(|r| r.rate()).unwrap_or(44_100);
    let secs = audio::stated_seconds(Path::new(p)).ok().flatten().unwrap_or(0.0);
    let key = ::stems::Key { audio: String::new(), model: picked.sidecar.model.clone(), model_sha: picked.sha.clone(), overlap: 2, add_up: true };
    ::stems::Entry { id: String::new(), key, stems: picked.sidecar.stems.clone(), rate: r, samples: (secs * f64::from(r)) as usize, bytes: 0, made: 0 }
}

// ---- Traktor's stems (`--quality traktor`) -------------------------------------------------------------------

use super::stemcache::TRAKTOR;

/// Traktor's stem files (in its Browser.Dir.GeneratedStems): each collection entry's, by the name its AUDIO_ID gives
/// (library::stems; docs/notes/core.md, "Generated stems"), and the orphans no entry's ID names, by their tags.
pub(super) struct TkStems {
    root: Option<PathBuf>,
    /// the entries' paths (NFC) and their stem files' (shard folder, ID)
    ids: HashMap<String, (String, String)>,
    /// the orphans: their artist and title (grids::norm_name), length, file
    orphans: Vec<(String, String, Option<f64>, PathBuf)>,
    /// the entries (NFC) Traktor flags as having stems (library::stems::HAS_STEMS)
    flagged: std::collections::HashSet<String>,
}

/// How TkStems::find_how found the track's stem file, or why it found none (the player says which).
pub(super) enum TkFound {
    /// the one its AUDIO_ID names: Traktor's own link
    Linked(PathBuf),
    /// the one orphan with its artist, title and length: a link Traktor lost (Upkeep's Check and repair… links it back)
    Lost(PathBuf),
    /// more than one orphan fits (Check and repair… asks which)
    Several(usize),
    /// Traktor flags it as having stems, but no stem file is named for it or fits
    Gone,
    None,
}

fn nfc(p: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    p.nfc().collect()
}

/// Traktor's stem file for the track at `p` (TkStems::find), from a TkStems kept while the collection file stays as it
/// was: the page's player asks for each track it opens (reading the collection each time would take a second).
pub(super) fn traktor_stem(p: &str) -> Option<PathBuf> {
    kept_tk()?.find(p)
}

/// Who made Traktor's stem file `f`, and when, for the player's "made by" line. NUO Stems names itself, its version
/// and its algorithm in the file's encoder tag (JSON, with the time it made it); another app's encoder tag is given as
/// it is (FFmpeg's "Lavf…" named); ours names this app, its model and quality; a file with none (Traktor's own separation writes it with macOS's Core Media, no tags) is taken as Traktor's.
/// `when`: NUO's ISO time, else the file's (seconds since 1970).
pub(super) fn stem_maker(f: &Path) -> (String, Json) {
    let mtime = || std::fs::metadata(f).and_then(|m| m.modified()).ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(Json::Null, |d| Json::Int(d.as_secs() as i64));
    let too = tags::TagFile::open(f, false).ok().flatten().and_then(|t| t.raw_first("\u{a9}too").ok().flatten()).unwrap_or_default();
    let too = too.trim();
    if too.is_empty() {
        return ("Traktor (no maker recorded)".into(), mtime());
    }
    if let Ok(Json::Object(v)) = store::pyjson::loads(too) {
        let get = |k: &str| v.iter().find(|(n, _)| n == k).and_then(|(_, x)| if let Json::Str(t) = x { Some(t.clone()) } else { None });
        if let Some(ver) = get("nuoStemsVersion") {
            let how = get("algorithm").map_or(String::new(), |a| format!(" ({a})"));
            return (format!("NUO Stems {ver}{how}"), get("datetime").map_or_else(mtime, s));
        }
        if let Some(ver) = get("trackAnalyzerVersion") {  // ours (stems::stemfile::maker)
            let how: Vec<String> = ["model", "quality"].iter().filter_map(|k| get(k)).filter(|t| !t.is_empty()).collect();
            let how = if how.is_empty() { String::new() } else { format!(" ({})", how.join(", ")) };
            return (format!("Track Analyzer {ver}{how}"), get("datetime").map_or_else(mtime, s));
        }
    }
    let too: String = too.chars().take(60).collect();
    (if too.starts_with("Lavf") { format!("FFmpeg ({too})") } else { too }, mtime())
}

/// As traktor_stem, saying how it was found or why none was (TkStems::find_how).
pub(super) fn traktor_stem_how(p: &str) -> TkFound {
    kept_tk().map_or(TkFound::None, |t| t.find_how(p))
}

fn kept_tk() -> Option<std::sync::Arc<TkStems>> {
    type Stamp = (PathBuf, u64, Option<std::time::SystemTime>);
    static KEPT: std::sync::Mutex<Option<(Stamp, std::sync::Arc<TkStems>)>> = std::sync::Mutex::new(None);
    let coll = super::tk::find_collection(None).ok()?;
    let md = coll.metadata().ok()?;
    let stamp = (coll, md.len(), md.modified().ok());
    let tk = {
        let mut g = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_ref() {
            Some((s, t)) if *s == stamp => t.clone(),
            _ => {
                let t = std::sync::Arc::new(TkStems::load());
                *g = Some((stamp, t.clone()));
                t
            }
        }
    };
    Some(tk)
}

impl TkStems {
    pub(super) fn load() -> TkStems {
        let none = || TkStems { root: None, ids: HashMap::new(), orphans: vec![], flagged: Default::default() };
        let Ok(coll) = super::tk::find_collection(None) else { return none() };
        let Some(root) = super::stems::stems_dir(&coll).ok().flatten() else { return none() };
        let text = std::fs::read_to_string(&coll).unwrap_or_default();
        let entries = library::stems::read_entries(&text, &|n| n.to_string());
        let flagged = entries.iter().filter(|e| e.flags & library::stems::HAS_STEMS != 0).map(|e| nfc(&e.path)).collect();
        let ids: HashMap<String, (String, String)> = entries.into_iter().filter_map(|e| {
            let id = e.id?;
            Some((nfc(&e.path), (library::stems::shard_of_id(&id)?, id)))
        }).collect();
        let named: std::collections::HashSet<&str> = ids.values().map(|(_, id)| id.as_str()).collect();
        let mut orphans = vec![];
        for d in std::fs::read_dir(&root).into_iter().flatten().flatten().filter(|d| d.path().is_dir()) {
            for f in std::fs::read_dir(d.path()).into_iter().flatten().flatten() {
                let n = f.file_name().to_string_lossy().into_owned();
                let Some(id) = n.strip_suffix(library::stems::STEM_EXT) else { continue };
                if named.contains(id) {
                    continue;
                }
                if let Some((a, t)) = super::grids::stem_names(&f.path()) {
                    let len = audio::stated_seconds(&f.path()).ok().flatten();
                    orphans.push((super::grids::norm_name(&a), super::grids::norm_name(&t), len, f.path()));
                }
            }
        }
        TkStems { root: Some(root), ids, orphans, flagged }
    }

    /// The stem file made from the track at `p`: the one its AUDIO_ID names, else the one orphan with its artist,
    /// title and length (a link Traktor lost when the file changed and it read it again; the stem check's match).
    pub(super) fn find(&self, p: &str) -> Option<PathBuf> {
        match self.find_how(p) {
            TkFound::Linked(f) | TkFound::Lost(f) => Some(f),
            _ => None,
        }
    }

    /// As `find`, saying how the file was found, or why none was: several orphans fit, or Traktor flags the track
    /// as having stems and none is there.
    pub(super) fn find_how(&self, p: &str) -> TkFound {
        let Some(root) = self.root.as_ref() else { return TkFound::None };
        let key = nfc(p);
        if let Some((shard, id)) = self.ids.get(&key) {
            let f = root.join(shard).join(format!("{id}{}", library::stems::STEM_EXT));
            if f.is_file() {
                return TkFound::Linked(f);
            }
        }
        let none = || if self.flagged.contains(&key) { TkFound::Gone } else { TkFound::None };
        if self.orphans.is_empty() {
            return none();
        }
        let Ok(Some(t)) = tags::TagFile::open(Path::new(p), true) else { return none() };
        let (artist, title) = (super::grids::norm_name(&t.easy_first("artist").unwrap_or_default()),
                               super::grids::norm_name(&t.easy_first("title").unwrap_or_default()));
        if title.is_empty() {
            return none();
        }
        let Some(len) = audio::stated_seconds(Path::new(p)).ok().flatten() else { return none() };
        let mut fits: Vec<&PathBuf> = self.orphans.iter()
            .filter(|o| o.0 == artist && o.1 == title && o.2.is_some_and(|l| (l - len).abs() <= library::stems::LENGTH_SLACK))
            .map(|o| &o.3).collect();
        match fits.len() {
            0 => none(),
            1 => TkFound::Lost(fits.remove(0).clone()),
            n => TkFound::Several(n),
        }
    }
}

/// A stem file lined up with its track: `lead` samples of its start dropped (below 0: silence put first), at its
/// own `rate`, `samples` long (the track's length at that rate); `track_rate` the track file's.
pub(super) struct LinedUp {
    pub(super) lead: i64,
    pub(super) rate: u32,
    pub(super) samples: usize,
    pub(super) track_rate: u32,
}

/// What measuring a stem file against its track found.
enum Measured {
    Fits(LinedUp),
    /// why it can't be lined up (another version of the track, too short, drifting): kept (`unfit`), so it isn't
    /// measured again until either file changes
    Unfit(String),
}

/// Where a stem file's mix (stream 0) matches the track as the app decodes it: the best lag of a cross-correlation
/// at 30 % and at 60 % of the track (within 0.25 s), which must agree within 2 samples, and a match that's clear
/// (correlation 0.7 or more). A stem file can sit off its track (NUO Stems left an MP3's lead-in out of some;
/// docs/notes/cues-grids.md, "Stems"), so it's measured each time rather than taken from the decoders' offsets.
/// Err: a file couldn't be read.
fn line_up(p: &str, stem: &Path) -> Result<Measured, String> {
    let (m, sr) = crate::media::mono_native(Path::new(p))?;
    let track_rate = sr as u32;
    let mut r = audio::Reader::open_nth(stem, 0).map_err(|e| format!("{}: {e}", stem.display()))?;
    let rate = r.rate();
    let mut s: Vec<f32> = vec![];
    loop {
        let [l, rr] = r.read(1 << 16).map_err(|e| format!("{}: {e}", stem.display()))?;
        if l.is_empty() {
            break;
        }
        s.extend(l.iter().zip(&rr).map(|(a, b)| (a + b) * 0.5));
    }
    let m = if track_rate == rate {
        m
    } else {
        let rs = resample::ResampleFrac::new(track_rate, rate);
        let mut st = rs.stream();
        let mut o = st.push(&m);
        o.extend(st.finish());
        o
    };
    let fs = f64::from(rate);
    let (n, w) = (((6.0 * fs) as usize).min(m.len() / 5), (0.25 * fs) as usize);
    let mut lags = vec![];
    for at in [0.3, 0.6] {
        let a = (m.len() as f64 * at) as usize;
        if n < rate as usize || a < w || a + n + w > s.len() || a + n > m.len() {
            continue;
        }
        let lag = super::grids::best_lag(&s[a - w..a + n + w], &m[a..a + n]) as i64 - w as i64;
        let x = &s[(a as i64 + lag) as usize..][..n];
        let dot = |u: &[f32], v: &[f32]| u.iter().zip(v).map(|(a, b)| f64::from(*a) * f64::from(*b)).sum::<f64>();
        let c = dot(&m[a..a + n], x) / (dot(&m[a..a + n], &m[a..a + n]) * dot(x, x)).sqrt().max(1e-12);
        if c < 0.7 {
            return Ok(Measured::Unfit("its stem file doesn't match the track (another version of it?)".into()));
        }
        lags.push(lag);
    }
    if lags.len() < 2 {
        return Ok(Measured::Unfit("too short to line its stem file up".into()));
    }
    if (lags[0] - lags[1]).abs() > 2 {
        return Ok(Measured::Unfit("its stem file couldn't be lined up with the track (they drift apart)".into()));
    }
    Ok(Measured::Fits(LinedUp { lead: lags[0], rate, samples: m.len(), track_rate }))
}

/// traktor-stems.json (the data folder): each track's line-up with its stem file in Traktor (`line_up`), kept so the
/// player, loop parts and exports read Traktor's stems where they are, nothing copied (Make stems' **Traktor's**, or
/// an export of Traktor's, lines them up). With the stem file's size and modified time, and the track's audio id (the
/// stems cache's: its audio without the tags, remembered per modified time): when Traktor makes the stems again or
/// the track's audio changes, the line-up is forgotten until it's made again; a tag write or a touched date isn't a
/// change (the audio id is worked out again once). A stem file that can't be lined up is kept the same way, with why
/// (`unfit`), so the player says so at once instead of measuring it each time.
const LINED: &str = "traktor-stems.json";

/// A track's remembered line-up: its stem file in Traktor and how the two sit.
pub(super) struct Lined {
    pub(super) stem: PathBuf,
    pub(super) at: LinedUp,
}

pub(super) fn stamp(p: &Path) -> Option<(i64, i64)> {
    Some((std::fs::metadata(p).ok()?.len() as i64, mtime_ns(p)))
}

fn lined_all() -> Vec<(String, Json)> {
    match std::fs::read_to_string(host::home().join(LINED)).ok().and_then(|t| store::pyjson::loads(&t).ok()) {
        Some(Json::Object(o)) => o,
        _ => vec![],
    }
}

/// The track's remembered line-up, when its stem file is as it was and its audio is the same.
pub(super) fn lined(p: &str) -> Option<Lined> {
    let key = nfc(p);
    lined_check(p, &lined_all().into_iter().find(|(k, _)| *k == key)?.1, true)
}

/// What's kept for the track at `p` (a line-up or why it has none), when its stem file is as it was and the track is
/// there (`audio`: its audio id checked too): the stem file.
fn kept_still(p: &str, v: &[(String, Json)], audio: bool) -> Option<PathBuf> {
    let f = |k: &str| v.iter().find(|(n, _)| n == k).map(|x| &x.1);
    let int = |k: &str| match f(k) { Some(Json::Int(i)) => Some(*i), _ => None };
    let stem = PathBuf::from(match f("stem") { Some(Json::Str(x)) => x.as_str(), _ => return None });
    if stamp(&stem)? != (int("stem_size")?, int("stem_mtime")?) || !Path::new(p).is_file() {
        return None;
    }
    if audio && super::stemcache::cache().audio_id(Path::new(p)).ok().as_ref() != match f("audio") { Some(Json::Str(a)) => Some(a), _ => None } {
        return None;
    }
    Some(stem)
}

/// A kept line-up of the track at `p`, as `kept_still` (none when it was kept as `unfit`).
fn lined_check(p: &str, j: &Json, audio: bool) -> Option<Lined> {
    let Json::Object(v) = j else { return None };
    let int = |k: &str| match v.iter().find(|(n, _)| n == k).map(|x| &x.1) { Some(Json::Int(i)) => Some(*i), _ => None };
    let at = LinedUp { lead: int("lead")?, rate: int("rate")? as u32, samples: int("samples")? as usize, track_rate: int("track_rate")? as u32 };
    Some(Lined { stem: kept_still(p, v, audio)?, at })
}

/// Why the track's stem file `stem` can't be lined up, when that was found before and neither file has changed.
pub(super) fn unfit(p: &str, stem: &Path) -> Option<String> {
    let key = nfc(p);
    let (_, j) = lined_all().into_iter().find(|(k, _)| *k == key)?;
    let Json::Object(v) = &j else { return None };
    let Some((_, Json::Str(why))) = v.iter().find(|(n, _)| n == "unfit") else { return None };
    (kept_still(p, v, true)? == stem).then(|| why.clone())
}

/// The lag `line_up` finds when the stem file is in Traktor's time of its track, at the stem's rate: the track's
/// Traktor offset (`grids::audio_offset`), plus AAC's 2112 when the file states no lead-in (NUO Stems': Traktor drops
/// it, the reader doesn't; docs/notes/cues-grids.md "Stems").
pub(super) fn traktor_lag(p: &str, stem: &Path, l: &LinedUp) -> i64 {
    let off = super::grids::audio_offset(p).unwrap_or(0);
    let off = (off as f64 * f64::from(l.rate) / f64::from(l.track_rate.max(1))).round() as i64;
    off + if tags::mp4_lead_in(stem).is_some() { 0 } else { 2112 }
}

/// Every kept line-up, read once (for `kept_for`).
pub(super) fn kept_line_ups() -> Vec<(String, Json)> {
    lined_all()
}

/// What's kept for the track at `p` and its stem file `stem` in `all` (`kept_line_ups`): its line-up, or why it has
/// none; None when nothing is kept or either file changed since.
pub(super) fn kept_for(all: &[(String, Json)], p: &str, stem: &Path) -> Option<Result<LinedUp, String>> {
    let key = nfc(p);
    let (_, j) = all.iter().find(|(k, _)| *k == key)?;
    let Json::Object(v) = j else { return None };
    if kept_still(p, v, true)? != stem {
        return None;
    }
    if let Some((_, Json::Str(why))) = v.iter().find(|(n, _)| n == "unfit") {
        return Some(Err(why.clone()));
    }
    lined_check(p, j, false).map(|l| Ok(l.at))
}

/// How many tracks' line-ups are kept and still good (the Setup tab's Stems cache step).
pub(super) fn lined_count() -> usize {
    lined_all().iter().filter(|(k, v)| lined_check(k, v, false).is_some()).count()
}

/// Keeps what measuring the track's stem file found (replacing what was kept before): its line-up, or why it has none.
fn remember(p: &str, stem: &Path, found: &Measured) -> Result<(), String> {
    // one at a time in this process: the page's background check and its player both keep line-ups (5-6)
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let Some((ss, sm)) = stamp(stem) else { return Err(format!("{} isn't there any more", stem.display())) };
    let audio = super::stemcache::cache().audio_id(Path::new(p))?;
    let mut all = lined_all();
    let key = nfc(p);
    all.retain(|(k, _)| *k != key);
    let mut o = vec![("stem", s(stem.display().to_string())), ("stem_size", Json::Int(ss)), ("stem_mtime", Json::Int(sm)),
                     ("audio", s(audio))];
    match found {
        Measured::Fits(l) => o.extend([("lead", Json::Int(l.lead)), ("rate", Json::Int(l.rate as i64)),
                                       ("samples", Json::Int(l.samples as i64)), ("track_rate", Json::Int(l.track_rate as i64))]),
        Measured::Unfit(why) => o.push(("unfit", s(why.as_str()))),
    }
    all.push((key, obj(o)));
    let p = host::home().join(LINED);
    write_json(&p, &Json::Object(all)).map_err(|e| format!("{}: {e}", p.display()))
}

/// The track's line-up with `stem`: the remembered one when it's still good, else measured (`line_up`) and kept; Err
/// why not (kept too when it's the files, not a read, so it's said at once next time).
pub(super) fn lined_up(p: &str, stem: &Path) -> Result<LinedUp, String> {
    if let Some(l) = lined(p).filter(|l| l.stem == stem) {
        return Ok(l.at);
    }
    if let Some(why) = unfit(p, stem) {
        return Err(why);
    }
    let found = line_up(p, stem)?;
    remember(p, stem, &found)?;
    match found {
        Measured::Fits(l) => Ok(l),
        Measured::Unfit(why) => Err(why),
    }
}

/// The cache-like entry export reads a stem file through: four stems at the file's rate, the track's length.
fn tk_entry(stem: &Path, rate: u32, samples: usize) -> ::stems::Entry {
    let id = stem.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let key = ::stems::Key { audio: String::new(), model: "Traktor".into(), model_sha: String::new(), overlap: 0, add_up: false };
    ::stems::Entry { id, key, stems: ex::STEM_FILE_STEMS.iter().map(|s| s.to_string()).collect(), rate, samples, bytes: 0, made: 0 }
}

/// A stem file's entry before it's lined up (for the plan and a dry run: only headers read).
fn tk_faux(p: &str, stem: &Path) -> ::stems::Entry {
    let rate = audio::Reader::open_nth(stem, 0).map(|r| r.rate()).unwrap_or(44_100);
    let secs = audio::stated_seconds(Path::new(p)).ok().flatten().unwrap_or(0.0);
    tk_entry(stem, rate, (secs * f64::from(rate)) as usize)
}

/// POST /api/stems/traktor-stems {paths} or {all: true}: how many of these tracks (or of the scanned ones) have a stem
/// file in Traktor (the Make stems and Export stems dialogs' "Traktor's" choice).
pub(super) fn traktor_have(b: &[(String, Json)]) -> Result<Json, Error> {
    let paths: Vec<String> = match b.iter().find(|(n, _)| n == "paths").map(|(_, v)| v) {
        Some(Json::List(l)) => l.iter().filter_map(|v| if let Json::Str(p) = v { Some(p.clone()) } else { None }).collect(),
        _ if b.iter().any(|(n, v)| n == "all" && v.truthy()) => stemcache::scanned()?,
        _ => vec![],
    };
    let tk = TkStems::load();
    let have = paths.iter().filter(|p| tk.find(p).is_some()).count();
    Ok(obj(vec![("have", Json::Int(have as i64)), ("total", Json::Int(paths.len() as i64)),
                ("folder", tk.root.as_ref().map_or(Json::Null, |r| s(r.display().to_string())))]))
}

/// The page's export choices (/api/setup's `stems_exports`): the folder, the last export (Undo), the profiles with their
/// formats (the default and Simple's smaller one) and every format (lossy ones Full only).
pub(super) fn status() -> Json {
    let profiles = ex::PROFILES.iter().map(|p| obj(vec![("key", s(p.key)), ("label", s(p.label)), ("format", s(p.format)),
                                                         ("smaller", s(smaller(p))), ("folder", s(subfolder(p)))])).collect();
    let formats = ex::FORMATS.iter().map(|f| obj(vec![("key", s(f.key)), ("label", s(f.label)), ("lossy", Json::Bool(f.lossy())),
                                                      ("full_only", Json::Bool(f.full_only)),
                                                      ("kbps", default_kbps(f).map_or(Json::Null, |k| Json::Int(i64::from(k))))])).collect();
    let f = folder();
    obj(vec![("folder", s(f.display().to_string())), ("shown", s(shown(&f))), ("default_folder", Json::Bool(f == default_folder())),
             ("template", s(ex::TEMPLATE)), ("last", last_run()), ("profiles", Json::List(profiles)), ("formats", Json::List(formats))])
}

/// POST /api/stems/export-plan {paths, profile?, format?, bitrate?, rate?, template?, quality?, to?}: what an export
/// would write, before the job: the folder, the first track's file names, about how many bytes in all, and how many of
/// the tracks need their stems made first (with their minutes). Only headers are read: a track whose stems were made
/// is known by its remembered audio id (a file changed since is read once for it).
pub(super) fn plan_json(b: &[(String, Json)]) -> Result<Json, Error> {
    let get = |k: &str| b.iter().find(|(n, _)| n == k).map(|(_, v)| v);
    let st = |k: &str| match get(k) {
        Some(Json::Str(v)) => v.clone(),
        _ => String::new(),
    };
    let asked = Asked::check(&st("profile"), &st("format"), get("bitrate").and_then(number), &st("rate"), &st("template"), "Names")?;
    let paths: Vec<String> = match get("paths") {
        Some(Json::List(l)) => l.iter().filter_map(|v| if let Json::Str(p) = v { Some(p.clone()) } else { None }).collect(),
        _ => vec![],
    };
    if paths.is_empty() {
        return Err(fail("Pick the tracks to export."));
    }
    let o = asked.options();
    let to = st("to");
    if !to.is_empty() && !Path::new(&crate::py_path(&to)).is_absolute() {
        return Err(fail("Pick the folder to export into (a full path)."));  // as the job says (library::jobs)
    }
    let dir = if to.is_empty() { folder() } else { PathBuf::from(crate::py_path(&to)) }.join(subfolder(asked.profile));
    let mut con = super::db()?;
    let free = || host::free_bytes(&dir.ancestors().find(|a| a.exists()).unwrap_or(&dir).to_path_buf()).map_or(Json::Null, |f| Json::Int(f as i64));
    if st("quality") == TRAKTOR && asked.profile.key == "traktor" {
        return Err(fail(TK_AS_STEM_FILE));
    }
    if st("quality") == TRAKTOR {
        let tk = TkStems::load();
        let (mut bytes, mut names, mut taken, mut have) = (0u64, vec![], 0usize, 0usize);
        for p in &paths {
            let Some(stem) = tk.find(p) else { continue };
            let entry = tk_faux(p, &stem);
            let planned = ex::plan(&entry, &track_of(&mut con, p), &o, &dir).map_err(fail)?;
            bytes += ex::estimate_bytes(&entry, &o, planned.len());
            taken += planned.iter().filter(|f| f.path.exists()).count();
            if have == 0 {
                names = planned.iter().map(|f| s(f.path.strip_prefix(&dir).unwrap_or(&f.path).display().to_string())).collect();
            }
            have += 1;
        }
        return Ok(obj(vec![("folder", s(dir.display().to_string())), ("shown", s(shown(&dir))), ("names", Json::List(names)),
                           ("tracks", Json::Int(have as i64)), ("bytes", Json::Int(bytes as i64)), ("need", Json::Int(0)),
                           ("need_minutes", Json::Float(0.0)), ("there", Json::Int(taken as i64)),
                           ("no_traktor", Json::Int((paths.len() - have) as i64)), ("model", s("Traktor's stems")),
                           ("quality", s("Traktor's")), ("free", free())]));
    }
    let q = stemcache::quality(&st("quality"))?;
    let picked = stemcache::pick(q).map_err(fail)?;
    let c = stemcache::cache();
    let opt = separate::Options::default();
    let (mut bytes, mut need, mut need_secs, mut names, mut taken) = (0u64, 0usize, 0f64, vec![], 0usize);
    for (i, p) in paths.iter().enumerate() {
        let made = c.remembered_audio_id(Path::new(p)).and_then(|audio| {
            let key = ::stems::Key { audio, model: picked.sidecar.model.clone(), model_sha: picked.sha.clone(),
                                     overlap: opt.overlap.unwrap_or(picked.sidecar.overlap) as u32, add_up: opt.add_up };
            c.has(&key)
        });
        let entry = match made {
            Some(e) => e,
            None => {
                let e = faux_entry(p, &picked);
                need += 1;
                need_secs += e.samples as f64 / f64::from(e.rate.max(1));
                e
            }
        };
        let track = track_of(&mut con, p);
        let planned = ex::plan(&entry, &track, &o, &dir).map_err(fail)?;
        bytes += ex::estimate_bytes(&entry, &o, planned.len());
        taken += planned.iter().filter(|f| f.path.exists()).count();
        if i == 0 {
            names = planned.iter().map(|f| s(f.path.strip_prefix(&dir).unwrap_or(&f.path).display().to_string())).collect();
        }
    }
    Ok(obj(vec![("folder", s(dir.display().to_string())), ("shown", s(shown(&dir))), ("names", Json::List(names)), ("tracks", Json::Int(paths.len() as i64)),
                ("bytes", Json::Int(bytes as i64)), ("need", Json::Int(need as i64)), ("need_minutes", Json::Float(need_secs / 60.0)),
                ("there", Json::Int(taken as i64)), ("no_traktor", Json::Int(0)), ("model", s(picked.name)), ("quality", s(q.label())),
                ("free", free())]))
}

/// `stems-export`: the tracks asked for (files, `--playlist`, `--all`), their stems made first where missing, then
/// written by `--profile` and `--format`; `--undo` takes the last run back.
pub(super) fn command(ns: &Namespace) -> R {
    let dry = truthy(ns, "dry_run");
    if truthy(ns, "undo") {
        undo(dry)?;
        return Ok(Done::Code(ExitCode::SUCCESS));
    }
    let asked = Asked::check(text(ns, "profile"), text(ns, "format"), number(get(ns, "bitrate")), text(ns, "rate"), text(ns, "template"), "--template")?;
    let (profile, format, kbps) = (asked.profile, asked.format, asked.kbps);
    // a full path: the run's record (undo, the folders the scan leaves out) is read from any folder later
    let root = match text(ns, "to") {
        "" => folder(),
        t => {
            let t = PathBuf::from(crate::py_path(t));
            std::path::absolute(&t).unwrap_or(t)
        }
    };
    let dir = root.join(subfolder(profile));
    if text(ns, "quality") == TRAKTOR && profile.key == "traktor" {
        return Err(fail(TK_AS_STEM_FILE));
    }
    let (paths, missing) = stemcache::selection(ns)?;
    if missing > 0 {
        say!("{missing} of the tracks asked for aren't on disk; left out.");
    }
    if paths.is_empty() {
        return Err(fail("No tracks to export: pick tracks in the list, or a playlist."));
    }
    let c = stemcache::cache();
    // Traktor's stem files, or ours: made first where the cache hasn't got them
    let tk = (text(ns, "quality") == TRAKTOR).then(TkStems::load);
    let made = match tk {
        Some(_) => None,
        None => {
            let b = stemcache::new_batch(ns, paths.clone())?;
            let picked = stemcache::pick(b.quality).map_err(fail)?;
            let opt = separate::Options { add_up: b.add_up, overlap: b.overlap };
            Some((b, picked, opt))
        }
    };
    let entry_of = |p: &str| {
        let (_, picked, opt) = made.as_ref()?;
        ::stems::key(&c, Path::new(p), &picked.sidecar, &picked.sha, opt).ok().and_then(|k| c.has(&k))
    };
    say!("Exporting {} track{}{} as {} ({}{}) into {}.", paths.len(), if paths.len() == 1 { "" } else { "s" },
         if tk.is_some() { " from Traktor's stems" } else { "" }, profile.label,
         format.label, match kbps { Some(k) => format!(", {k} kbps"), None => String::new() }, dir.display());
    if format.key == "stem" {
        // a stem file is for Traktor's stem decks, AAC as Traktor's own: nothing to warn about
    } else if format.lossy() {
        say!("{} adds up to the track only approximately: for a remix or a DJ set, pick a lossless format.", format.label);
    } else if tk.is_some() {
        say!("Traktor's stems are AAC: they add up to the track only approximately, whatever the format.");
    }
    if let Some((b, _, _)) = &made {
        // the tracks that have their stems: marked used, so making the others' (which makes room under the cache's
        // limit, the least recently used first) doesn't take theirs
        let mut lacking = vec![];
        for p in &paths {
            match entry_of(p) {
                Some(e) if !dry => c.mark_used(&e),
                Some(_) => {}
                None => lacking.push(p.clone()),
            }
        }
        if !lacking.is_empty() {
            say!("{} of them {} no {} stems yet: making them first.", lacking.len(), if lacking.len() == 1 { "has" } else { "have" },
                 b.quality.label());
            stemcache::make(ns, b.clone().for_export(lacking))?;
        }
    }
    let o = asked.options();
    // a stem file's encoder JSON: the model and quality that made its stems, and this app's version
    let model_of = made.as_ref().map(|(b, picked, _)| (picked.sidecar.model.clone(), b.quality.label().to_string()));
    let version = super::webjobs::installed_version().unwrap_or_default();
    let mut con = super::db()?;
    let cancel = || crate::workers::stopped();
    crate::workers::STOP.store(false, std::sync::atomic::Ordering::SeqCst);
    crate::workers::catch_ctrl_c();
    let at = library::localtime::now();
    let mut runs = load_runs();
    let mut run = Run { at, profile: profile.key, format: format.key, folder: dir.clone(), files: vec![], dirs: vec![] };
    let (mut tracks, mut bytes, mut skipped) = (0usize, 0u64, vec![]);
    // the files this run writes (same_name), and whose
    let mut here: HashMap<String, String> = HashMap::new();
    let started = std::time::Instant::now();
    for (i, p) in paths.iter().enumerate() {
        if cancel() {
            break;
        }
        let name = library::write::path_name(p);
        let track = track_of(&mut con, p);
        // the entry, and for Traktor's: its stem file lined up (the track file's rate, for the grid shift)
        let (entry, stem_file, track_rate) = match (&tk, &made) {
            (Some(tk), _) => {
                let Some(f) = tk.find(p) else {
                    skipped.push((name, "it has no stems in Traktor (pick Fast or Best for it)".to_string()));
                    continue;
                };
                if dry {
                    (tk_faux(p, &f), None, 0)
                } else {
                    host::log(&format!("[{}/{}] {name}: lining up its stem file", i + 1, paths.len()));
                    match lined_up(p, &f) {
                        Ok(l) => (tk_entry(&f, l.rate, l.samples), Some((f, l.lead)), l.track_rate),
                        Err(e) => {
                            host::log(&format!("  {e}"));
                            skipped.push((name, e));
                            continue;
                        }
                    }
                }
            }
            (None, Some((_, picked, _))) => match entry_of(p) {
                Some(e) => {
                    let r = e.rate;
                    (e, None, r)
                }
                None if dry => (faux_entry(p, picked), None, 0), // not made in a dry run
                None => {
                    skipped.push((name, "its stems aren't in the cache: they couldn't be made, or the cache's size limit made room \
                                         for others (see above)".to_string()));
                    continue;
                }
            },
            (None, None) => unreachable!(),
        };
        let planned = ex::plan(&entry, &track, &o, &dir).map_err(|e| fail(format!("{name}: {e}")))?;
        // two tracks of this run named alike (the same artist, title, BPM and key): the second would replace the first's
        // files (any case: macOS and Windows drives don't tell "a" from "A")
        if let Some(other) = planned.iter().find_map(|f| here.get(&same_name(&f.path))) {
            skipped.push((name, format!("its files would have the same names as {other}'s: put more in the names \
                                         (Full view, Names; or --template), or export it apart")));
            continue;
        }
        if let Some(f) = planned.iter().find(|f| f.path.exists() && !ours(&f.path)) {
            skipped.push((name, format!("{} is there already, and the app didn't write it: left alone", library::write::path_name(&f.path.display().to_string()))));
            continue;
        }
        let replacing = planned.iter().filter(|f| f.path.exists()).count();
        if dry {
            let est = ex::estimate_bytes(&entry, &o, planned.len());
            say!("{name}: {} file{}, about {}{}", planned.len(), if planned.len() == 1 { "" } else { "s" }, gb(est),
                 if replacing > 0 { format!(" ({replacing} replacing an earlier export)") } else { String::new() });
            for f in &planned {
                say!("  {}", f.path.strip_prefix(&dir).unwrap_or(&f.path).display());
                here.insert(same_name(&f.path), name.to_string());
            }
            tracks += 1;
            bytes += est;
            continue;
        }
        let left = if tracks > 0 { started.elapsed().as_secs_f64() / tracks as f64 * (paths.len() - i) as f64 } else { 0.0 };
        host::progress(i, paths.len(), left);
        host::log(&format!("[{}/{}] {name}", i + 1, paths.len()));
        let made = planned[0].path.parent().map(missing_dirs).unwrap_or_default();
        let src = match &stem_file {
            Some((f, lead)) => ex::Source::StemFile { path: f, lead: *lead },
            None => ex::Source::Cache(&c),
        };
        // a stem file: in Traktor's time of the track, and who made it
        let maker = match &model_of {
            Some((model, quality)) if profile.key == "traktor" => ::stems::stemfile::maker(
                &version, model, quality, &utc_now(), None, entry.samples, entry.rate),
            _ => String::new(),
        };
        let offset = if profile.key == "traktor" { super::grids::audio_offset(p).unwrap_or(0) } else { 0 };
        let o = ex::Options { offset, maker: &maker, ..asked.options() };
        match ex::export_from(&src, &entry, &track, &o, &dir, &cancel) {
            Ok(x) => {
                let b: u64 = x.files.iter().map(|f| f.bytes).sum();
                host::log(&format!("  {} file{}, {}{}{}", x.files.len(), if x.files.len() == 1 { "" } else { "s" }, gb(b),
                                   if x.gain_db != 0.0 { format!(", {:.2} dB so nothing clips", x.gain_db) } else { String::new() },
                                   if replacing > 0 { format!(" ({replacing} replaced)") } else { String::new() }));
                if profile.key == "dj-tools" {
                    let shifted: Vec<(PathBuf, f64)> = x.files.iter().map(|f| (f.path.clone(), grid_shift(p, track_rate, &f.path, x.rate, format.codec))).collect();
                    remember_dj(p, &shifted)?;
                }
                // a Traktor stem file isn't given to the sync: as a track of its own it would be the track twice in
                // the collection (stems for Traktor go on the track itself: `stems --make`)
                for f in x.files {
                    here.insert(same_name(&f.path), name.to_string());
                    let t = mtime_ns(&f.path);
                    run.files.push((f.path, f.bytes, t));
                }
                for d in made {
                    if !run.dirs.contains(&d) {
                        run.dirs.push(d);
                    }
                }
                tracks += 1;
                bytes += b;
                // kept after each track, so a crash still leaves an undo
                let mut all = runs.clone();
                all.push(run.json());
                save_runs(&all)?;
            }
            // nothing written: the folders made for it go again (only empty ones; the deepest first), as no run lists them
            Err(e) if e == ex::STOPPED => {
                unmake(&made);
                break;
            }
            Err(e) => {
                unmake(&made);
                host::log(&format!("  couldn't export it: {e}"));
                skipped.push((name, e));
            }
        }
    }
    if !run.files.is_empty() {
        runs.push(run.json());
    }
    let skipped_line = |n: usize| if n == 0 { String::new() } else { format!("; {n} skipped: see above") };
    if dry {
        for (n, why) in &skipped {
            say!("{n}: skipped, {why}");
        }
        say!("Dry run: would write {tracks} {} files, about {}{}.", if tracks == 1 { "track's" } else { "tracks'" }, gb(bytes), skipped_line(skipped.len()));
        return Ok(Done::Code(ExitCode::SUCCESS));
    }
    for (n, why) in &skipped {
        say!("Skipped {n}: {why}");
    }
    if cancel() {
        say!("Stopped: {tracks} of {} tracks exported ({}); Undo last export takes them back.", paths.len(), gb(bytes));
        host::exit_interrupted();
    }
    if tracks == 0 && !skipped.is_empty() {
        let (n, why) = &skipped[0];
        return Err(fail(format!("Nothing was exported: {} of {} tracks couldn't be (the first, {n}: {why}).", skipped.len(), paths.len())));
    }
    host::progress(paths.len(), paths.len(), 0.0);
    let n = run.files.len();
    say!("Exported {tracks} track{} ({n} file{}, {}) into {} in {}{}. Undo last export takes {} back.", if tracks == 1 { "" } else { "s" },
         if n == 1 { "" } else { "s" }, gb(bytes), dir.display(), analysis::fmt_time(started.elapsed().as_secs_f64()), skipped_line(skipped.len()),
         if n == 1 { "it" } else { "them" });
    Ok(Done::Code(ExitCode::SUCCESS))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lossy-sync test set (2.1 stems, stage 4-6): one click track at 120 BPM, its first click at exactly 1.000 s,
    /// written as the exports write WAV, FLAC, MP3 and AAC, with a README saying where the analyzer expects Traktor
    /// to put that click in each (`grids::probe`: the decoder offsets the Stems sync step moves a grid by) and what
    /// to check in Traktor, Live and Rekordbox. Not run by default; writes into $CLICK_SET:
    /// `CLICK_SET=logs/stems21/click-set cargo test --profile release-test --features tf --bin dj-track-analyzer click_set -- --ignored`
    #[test]
    #[ignore]
    fn click_set() {
        let Some(dir) = std::env::var_os("CLICK_SET").map(PathBuf::from) else { panic!("set CLICK_SET to a folder") };
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 44100u32;
        let (lead, beat, beats) = (rate as usize, rate as usize / 2, 64usize); // 1 s, 120 BPM, 16 bars
        let n = lead + beat * beats + rate as usize;
        let mut x = vec![0f32; n];
        for b in 0..beats {
            let (f, amp) = if b % 4 == 0 { (2000.0, 0.8) } else { (1000.0, 0.5) };
            for i in 0..(rate as usize / 100) { // 10 ms, a sharp start
                let t = i as f64 / f64::from(rate);
                x[lead + b * beat + i] = (amp * (std::f64::consts::TAU * f * t).sin() * (-t * 400.0).exp()) as f32;
            }
        }
        // a sine's first sample is 0: the click starts at the next one
        let files = [("WAV", "wav", "wav", audio::Codec::Pcm { bits: 16, float: false, big_endian: false }),
                     ("FLAC", "flac", "flac", audio::Codec::Flac { bits: 16 }),
                     ("MP3 320", "mp3", "mp3", audio::Codec::Mp3 { kbps: 320 }),
                     ("AAC 256", "m4a", "ipod", audio::Codec::Aac { kbps: 256 })];
        let mut rows = vec![];
        for (label, ext, muxer, codec) in files {
            let p = dir.join(format!("Click test - {label}.{ext}"));
            let _ = std::fs::remove_file(&p);
            let mut e = audio::Encoder::create(&p, muxer, codec, rate).unwrap();
            e.push(&x, &x).unwrap();
            e.finish().unwrap();
            let mut f = tags::TagFile::open(&p, true).unwrap().unwrap();
            if !f.has_tags() {
                f.add_tags();
            }
            f.set("title", Some(&format!("Click test ({label})"))).unwrap();
            f.set("artist", Some("Track Analyzer")).unwrap();
            f.set("bpm", Some("120")).unwrap();
            f.save(&p).unwrap();
            let d = audio::decode(&p).unwrap();
            let first = d.stereo.iter().step_by(2).position(|v| v.abs() > 0.02).unwrap();
            let off = super::super::grids::probe(&p.display().to_string()).unwrap();
            let traktor = (first as f64 + off as f64) / f64::from(d.sample_rate) * 1000.0;
            rows.push(format!("{:<26} {:>9.1} ms  {:>+8.1} ms  {:>9.1} ms", p.file_name().unwrap().to_string_lossy(),
                              first as f64 / f64::from(d.sample_rate) * 1000.0, off as f64 / f64::from(d.sample_rate) * 1000.0, traktor));
        }
        let readme = format!("Click test: do lossy stems line up?\n\
            ===================================\n\n\
            The same click track (120 BPM, 16 bars) in four formats, written the way \"Export stems\" writes them.\n\
            In every file the first click is at exactly 1.000 s, a louder, higher click on each bar's first beat.\n\
            MP3 and AAC files start with a little extra silence (the encoder's delay); a player that reads the\n\
            file's note about it (MP3: the LAME header; AAC: the edit list) takes it off, one that doesn't plays\n\
            the click late. Late stems flam against the track or each other, and a beat grid copied from the\n\
            track sits off.\n\n\
            Where the analyzer finds the first click, and where it expects Traktor to show it:\n\n\
            {:<26} {:>12}  {:>11}  {:>12}\n{}\n\n\
            How to check (each takes a minute; a file added to an app can be removed again afterwards):\n\n\
            1. Ableton Live: drag all four into one Arrangement at the same bar, Warp off for each. Zoom in on\n   the first click: do all four start together? If one is later, read how much (switch the ruler to time).\n\
            2. Traktor: load a file, zoom the waveform all the way in, move the playhead onto the start of the\n   first click and read the time (or set a cue there, snap off, and read its position). Do this for all four.\n\
            3. Rekordbox: the same, with a memory cue on the first click; the cue list shows its time.\n\
            4. Any other app you use (Serato, Engine DJ, VirtualDJ): the same if it's quick.\n\n\
            Paste back what you saw, like this:\n\n\
            Live:      WAV 1000, FLAC 1000, MP3 ____, AAC ____\n\
            Traktor:   WAV ____, FLAC ____, MP3 ____, AAC ____\n\
            Rekordbox: WAV ____, FLAC ____, MP3 ____, AAC ____\n",
            "file", "decoded at", "its offset", "Traktor at", rows.join("\n"));
        std::fs::write(dir.join("README.txt"), &readme).unwrap();
        println!("{readme}");
    }
}
