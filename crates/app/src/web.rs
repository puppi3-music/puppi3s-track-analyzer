//! `web` (docs/RUST.md stage 14-4): web.py's server on axum and tokio. Each handler runs on tokio's blocking pool
//! (`spawn_blocking`, as Starlette's `run_in_threadpool`), with a cancel flag set when the browser drops the request
//! (Starlette's `until_gone`); `/api/doing` answers on the runtime itself, so it never waits for the pool. Errors come
//! back as web.py's `failed` writes them: `{error}` with 409 for a SystemExit, 400 for bad input or a missing file, 500
//! for anything else.
//!
//! The page's jobs run here too (webjobs.rs, stage 14-4d), so `web` is the binary's own; `DJTA_WEB_ROUTES=1` prints the
//! route table for the gate's coverage check.

use crate::argparse::Namespace;
use crate::{get, text, truthy};
use axum::body::Body;
use axum::http::{HeaderValue, Response, StatusCode, header};
use library::traktor::Error;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use store::pyjson::{self, Json};

pub type GetFn = fn(&Ctx, &Query) -> Result<Json, Error>;
pub type PostFn = fn(&Ctx, &[(String, Json)]) -> Result<Json, Error>;
pub type FileFn = fn(&Ctx, &Query) -> Result<PathBuf, Error>;
pub type WavFn = fn(&Ctx, &Query) -> Result<Vec<u8>, Error>;

/// analysis.Cancelled as an Error::Py's type: the work was stopped because the browser dropped the request.
pub const CANCELLED: &str = "Cancelled: ";

/// What a route does.
#[derive(Clone, Copy)]
pub enum Kind {
    /// GET (and HEAD): query → JSON.
    Get(GetFn),
    /// POST from this page: JSON object → JSON.
    Post(PostFn),
    /// GET: query → JSON, the work stopped once the browser drops the request (web.py's respond_until_gone: 499
    /// when it was).
    Gone(GetFn),
    /// GET: query → a file, sent as Starlette's FileResponse sends it (Range requests too).
    File(FileFn),
    /// GET: query → audio/wav bytes, not cached (web.py's loop_endpoint).
    Wav(WavFn),
    /// GET /api/art: a track's cover thumbnail.
    Art,
    /// POST /api/mix-upload: the body's bytes streamed into a file.
    Upload,
    Page,
    Doing,
    Export,
}

pub struct Route {
    pub path: &'static str,
    pub post: bool,
    pub kind: Kind,
}

/// The server's state: the `--logs` folders (web.py's log_dirs).
pub struct Ctx {
    pub dirs: Vec<PathBuf>,
    /// set once the browser drops the request (until_gone): the media routes stop on it
    pub cancel: Arc<AtomicBool>,
}

/// Starlette's QueryParams: `parse_qsl(keep_blank_values=True)`, the last value of a repeated key wins.
pub struct Query(pub Vec<(String, String)>);

impl Query {
    pub fn parse(qs: &str) -> Query {
        Query(qs.split('&').filter(|p| !p.is_empty()).map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (unquote_plus(k), unquote_plus(v))
        }).collect())
    }

    pub fn get(&self, k: &str) -> Option<&str> {
        self.0.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    /// `q[k]`: a KeyError when it's missing.
    pub fn need(&self, k: &str) -> Result<&str, Error> {
        self.get(k).ok_or_else(|| Error::Py(format!("KeyError: {}", py_repr(k))))
    }

    /// web.py's num(q, k, default): float(q[k]) unless missing or empty. NaN and infinity (float() takes both) are bad
    /// input: no reader means them, and they ended in a 500 or a panic further on (docs/notes/bugs.md).
    pub fn num(&self, k: &str, default: Option<f64>) -> Result<Option<f64>, Error> {
        match self.get(k) {
            None | Some("") => Ok(default),
            Some(s) => match py_float(s)? {
                x if x.is_finite() => Ok(Some(x)),
                _ => Err(Error::Py(format!("ValueError: {k}: not a number: {}", py_repr(s)))),
            },
        }
    }
}

/// urllib's unquote_plus: '+' is a space, %XX bytes decoded as UTF-8 with errors="replace".
pub fn unquote_plus(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match (hex(b[i + 1]), hex(b[i + 2])) {
                    (Some(h), Some(l)) => {
                        out.push(h * 16 + l);
                        i += 3;
                        continue;
                    }
                    _ => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

/// Python's repr() of a str (tags::util::py_repr_str: Python 3.11's printable table).
pub fn py_repr(s: &str) -> String {
    tags::util::py_repr_str(s)
}

/// float(s): surrounding whitespace allowed, "inf"/"nan" in any case; else ValueError as Python words it.
pub fn py_float(s: &str) -> Result<f64, Error> {
    let t = s.trim();
    let bad = || Error::Py(format!("ValueError: could not convert string to float: {}", py_repr(s)));
    let body = t.trim_start_matches(['+', '-']);
    if t.is_empty() || body.is_empty() || t.len() - body.len() > 1 {
        return Err(bad());
    }
    let l = body.to_ascii_lowercase();
    if matches!(l.as_str(), "inf" | "infinity" | "nan") {
        let v = if l == "nan" { f64::NAN } else { f64::INFINITY };
        return Ok(if t.starts_with('-') { -v } else { v });
    }
    if !body.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-')) {
        return Err(bad());
    }
    t.parse::<f64>().map_err(|_| bad())
}

/// int(x) for a float: NaN a ValueError, infinity an OverflowError.
pub fn py_int(x: f64) -> Result<i64, Error> {
    if x.is_nan() {
        return Err(Error::Py("ValueError: cannot convert float NaN to integer".into()));
    }
    if x.is_infinite() {
        return Err(Error::Py("OverflowError: cannot convert float infinity to integer".into()));
    }
    Ok(x.trunc() as i64)
}

// ---- what the server is working on (web.doing) -------------------------------------------------------------------

/// A step: its id, its name now, when that name began, and how often the log said it is still running.
struct Step(u64, String, std::time::Instant, u32);

static DOING: Mutex<Vec<Step>> = Mutex::new(Vec::new());
static DOING_ID: AtomicU64 = AtomicU64::new(1);

/// web.doing(text): the step named for the page's "Loading…" line while the guard lives.
pub struct Doing(u64);

impl Doing {
    pub fn new(text: &str) -> Doing {
        let i = DOING_ID.fetch_add(1, Ordering::Relaxed);
        DOING.lock().unwrap().push(Step(i, text.to_string(), std::time::Instant::now(), 0));
        Doing(i)
    }

    /// The yielded `say`: a new name for the step (not once it has finished).
    pub fn say(&self, text: &str) {
        say_id(self.0, text);
    }

    pub fn id(&self) -> u64 {
        self.0
    }
}

/// `say` from another thread (a timer's): a new name for step `id`, if it still runs.
pub fn say_id(id: u64, text: &str) {
    let mut ended = None;
    if let Some(e) = DOING.lock().unwrap().iter_mut().find(|e| e.0 == id) {
        ended = Some((std::mem::replace(&mut e.1, text.to_string()), e.2.elapsed()));
        (e.2, e.3) = (std::time::Instant::now(), 0);
    }
    if let Some((was, d)) = ended {
        crate::debuglog::step(&was, d); // the step that just ended, with its time (written outside the lock)
    }
}

/// Step `id` says how far it is: the same step, so its time goes on and nothing is logged.
pub fn rename(id: u64, text: &str) {
    if let Some(e) = DOING.lock().unwrap().iter_mut().find(|e| e.0 == id) {
        e.1 = text.to_string();
    }
}

/// The log's "still running" lines: a step that hasn't ended is said after a minute, after ten, then every half hour
/// (the server's own thread asks every few seconds). A step's line with its time comes only when it ends, which for a
/// stuck one is never.
fn note_long_steps() {
    let mut said = vec![];
    for e in DOING.lock().unwrap().iter_mut() {
        if e.2.elapsed() >= crate::debuglog::still_after(e.3) {
            e.3 += 1;
            said.push((e.1.clone(), e.2.elapsed()));
        }
    }
    for (text, d) in said {
        crate::debuglog::still_running(&text, d);
    }
}

impl Drop for Doing {
    fn drop(&mut self) {
        let mut d = DOING.lock().unwrap();
        let ended = d.iter().position(|e| e.0 == self.0).map(|i| d.remove(i));
        drop(d);
        if let Some(e) = ended {
            crate::debuglog::step(&e.1, e.2.elapsed());
        }
    }
}

/// web.doing_now(): the steps running now, each once, oldest first.
pub fn doing_now() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for Step(_, t, ..) in DOING.lock().unwrap().iter() {
        if !out.contains(t) {
            out.push(t.clone());
        }
    }
    out
}

/// web.ASKED: the slower answers, named on the page's line as "Getting …".
fn asked(path: &str) -> Option<&'static str> {
    Some(match path {
        "/api/libraries" => "the library list",
        "/api/stats" => "the overview numbers",
        "/api/tracks" => "the track list",
        "/api/hype" => "the hype list",
        "/api/colours/review" => "the colour review",
        "/api/colours/explain" => "your colour profile",
        "/api/mixes-report" => "the mixes report",
        "/api/update" => "the update check",
        _ => return None,
    })
}

// ---- answers -----------------------------------------------------------------------------------------------------

fn answer(status: u16, ctype: &str, body: Vec<u8>) -> Response<Body> {
    let mut r = Response::new(Body::from(body));
    *r.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_str(ctype).unwrap());
    r
}

fn plain(status: u16, text: &str) -> Response<Body> {
    answer(status, "text/plain; charset=utf-8", text.as_bytes().to_vec())
}

fn error_json(status: u16, fields: Vec<(String, Json)>) -> Response<Body> {
    json_answer(status, &Json::Object(fields))
}

/// JSONResponse: json.dumps(ensure_ascii=False, allow_nan=False, separators=(",", ":")).
fn json_answer(status: u16, v: &Json) -> Response<Body> {
    fn finite(v: &Json) -> bool {
        match v {
            Json::Float(f) => f.is_finite(),
            Json::List(l) => l.iter().all(finite),
            Json::Object(o) => o.iter().all(|(_, x)| finite(x)),
            _ => true,
        }
    }
    if !finite(v) {
        return failed(Error::Py("ValueError: Out of range float values are not JSON compliant".into()));
    }
    answer(status, "application/json", pyjson::dumps_web(v).into_bytes())
}

fn err(m: String) -> Vec<(String, Json)> {
    vec![("error".into(), Json::Str(m))]
}

/// The exception types web.py's failed() answers with 400 (bad input, a missing file), OSError's subclasses too.
const BAD_INPUT: &[&str] = &["ValueError", "OSError", "KeyError", "TypeError", "AttributeError", "JSONDecodeError",
    "UnicodeDecodeError", "UnicodeEncodeError", "FileNotFoundError", "PermissionError", "IsADirectoryError",
    "NotADirectoryError", "FileExistsError", "TimeoutError", "ConnectionError", "BrokenPipeError", "InterruptedError",
    "ChildProcessError", "ProcessLookupError", "BlockingIOError", "ConnectionRefusedError", "ConnectionResetError",
    "ConnectionAbortedError", "UnsupportedOperation", "ParseError"];

/// The types web._try turns into the tab's {error}: ValueError, OSError, KeyError and their subclasses.
pub fn caught_by_try(ty: &str) -> bool {
    BAD_INPUT.contains(&ty) && ty != "TypeError" && ty != "AttributeError"
}

/// web.py's failed(e).
pub fn failed(e: Error) -> Response<Body> {
    match e {
        Error::Py(m) => {
            if let Some((why, msg)) = m.strip_prefix(crate::tk::CONFIRM).and_then(|x| x.split_once('\u{1}')) {
                // can't see the DJ app (a container): the page asks whether it's closed
                return error_json(409, vec![("error".into(), Json::Str(msg.into())), ("confirm".into(), Json::Str("traktor_closed".into())),
                                            ("why".into(), Json::Str(why.into()))]);
            }
            if let Some(msg) = m.strip_prefix("SystemExit: ") {
                return error_json(409, err(msg.to_string()));
            }
            let ty = m.split(':').next().unwrap_or("");
            if BAD_INPUT.contains(&ty) {
                // a ValueError is a sentence of ours; the others say little without their name
                return error_json(400, err(m.strip_prefix("ValueError: ").map(str::to_string).unwrap_or(m)));
            }
            host_log_bug(&m);
            error_json(500, err(format!("{m} (a bug: the terminal running the page has the details)")))
        }
        Error::Io(e) => error_json(400, err(format!("{}: {e}", io_type(&e)))),
        Error::Decode(b, off) => error_json(400, err(crate::fail::decode_line(&b, off))),
        Error::Xml(m) => error_json(400, err(format!("ParseError: {m}"))),
        e @ (Error::Unsupported(_) | Error::Raised(_)) => match crate::fail::said(&e) {
            crate::fail::Said::Line(m) => failed(Error::Py(m)),
            crate::fail::Said::Exit(m) => error_json(409, err(m)),
            crate::fail::Said::Interrupted => error_json(409, err("Stopped.".into())),
        },
    }
}

fn host_log_bug(m: &str) {
    crate::host::log(&format!("web request failed\n{m}"));
}

/// json's JSONDecodeError text for one of pyjson's errors: "Expecting value: line 1 column 1 (char 0)".
pub fn json_error(text: &str, m: &str) -> String {
    let Some((what, at)) = m.rsplit_once(" at ") else { return m.to_string() };
    let Ok(at) = at.parse::<usize>() else { return m.to_string() };
    let msg = match what {
        "expected a value" => "Expecting value",
        "expected a key" => "Expecting property name enclosed in double quotes",
        "expected ':'" => "Expecting ':' delimiter",
        "expected ',' or ']'" | "expected ',' or '}'" => "Expecting ',' delimiter",
        "invalid control character" => "Invalid control character at",
        "invalid escape" => "Invalid \\escape",
        "invalid \\u escape" => "Invalid \\uXXXX escape",
        "unterminated string" => "Unterminated string starting at",
        "extra data" => "Extra data",
        _ => return m.to_string(),
    };
    let at = text.get(..at.min(text.len())).map_or(at, |t| t.chars().count());
    let before: String = text.chars().take(at).collect();
    let line = before.matches('\n').count() + 1;
    let col = match before.rfind('\n') { Some(i) => before[i + 1..].chars().count() + 1, None => at + 1 };
    format!("{msg}: line {line} column {col} (char {at})")
}

/// str(e) of an OSError as Python words it ("[Errno 2] No such file or directory: ...") without the path, which Rust's
/// error doesn't keep.
pub fn py_os_error(e: &std::io::Error) -> String {
    format!("{}: {e}", io_type(e))
}

/// The OSError subclass Python raises for an io error.
pub fn io_type(e: &std::io::Error) -> &'static str {
    if cfg!(windows) { // the class Python picks by the errno open() reports (fail::py_errno)
        if let Some((no, _)) = crate::fail::py_errno(e) {
            return match no { 2 => "FileNotFoundError", 13 => "PermissionError", 17 => "FileExistsError", 32 => "BrokenPipeError",
                              11 => "BlockingIOError", _ => "OSError" };
        }
    }
    match e.kind() {
        std::io::ErrorKind::NotFound => "FileNotFoundError",
        std::io::ErrorKind::PermissionDenied => "PermissionError",
        std::io::ErrorKind::IsADirectory => "IsADirectoryError",
        std::io::ErrorKind::NotADirectory => "NotADirectoryError",
        std::io::ErrorKind::AlreadyExists => "FileExistsError",
        _ => "OSError",
    }
}

// ---- the routes --------------------------------------------------------------------------------------------------

/// build_app's routes, in its order, with their bodies.
pub fn routes() -> Vec<Route> {
    use crate::native::webread as w;
    use crate::native::{webhistory as wh, webjobs as wj};
    use crate::native::webmedia as wm;
    use crate::native::webwrite as ww;
    use Kind::{Doing as D, Export as X, Get as G, Page as P, Post as S};
    let r = |path, post, kind| Route { path, post, kind };
    vec![
        r("/", false, P),
        r("/api/doing", false, D),
        r("/api/libraries", false, G(w::libraries)),
        r("/api/lexicon/missing", false, G(w::lexicon_missing)),
        r("/api/restamp", false, G(w::restamp_status)),
        r("/api/stats", false, G(w::stats)),
        r("/api/tracks", false, G(w::tracks)),
        r("/api/suggest", false, G(w::suggest)),
        r("/api/hype", false, G(w::hype)),
        r("/api/colours/review", false, G(w::colour_review)),
        r("/api/colours/explain", false, G(w::colour_explain)),
        r("/api/colours/kept", false, G(w::colour_kept)),
        r("/api/tempo/report", false, G(w::tempo_report)),
        r("/api/saved", false, G(w::saved)),
        r("/api/saved-file", false, G(w::saved_file)),
        r("/api/saved-file/delete", true, S(ww::delete_saved)),
        r("/api/mix-copies", true, S(crate::native::mixcopies::route)),
        r("/api/mixes-report", false, G(w::mixes_report)),
        r("/api/recordings", false, G(w::recordings)),
        r("/api/recordings/find", true, S(w::find_recording)),
        r("/api/mix-upload", true, Kind::Upload),
        r("/api/mix-upload/discard", true, S(wm::discard_upload)),
        r("/api/cues", false, G(w::track_cues)),
        r("/api/cues/parts", false, Kind::Gone(wm::loop_parts)),
        r("/api/wave", false, G(wm::wave)),
        r("/api/art", false, Kind::Art),
        r("/api/audio", false, Kind::File(wm::audio)),
        r("/api/mix-audio", false, Kind::File(wm::mix_audio)),
        r("/api/standalone/export", true, S(wm::export_piece)),
        r("/api/standalone/reveal", true, S(ww::reveal_piece)),
        r("/api/loop", false, Kind::Wav(wm::loop_wav)),
        r("/api/deck/stretch", false, Kind::Gone(wm::stretch)),
        r("/api/hold", true, S(ww::hold)),
        r("/api/track/edit", true, S(ww::edit_track)),
        r("/api/colours/accept", true, S(ww::accept_colours)),
        r("/api/colours/forget", true, S(ww::colour_forget)),
        r("/api/colours/mark", true, S(ww::colour_mark)),
        r("/api/genres/mark", true, S(ww::genre_mark)),
        r("/api/key/decide", true, S(ww::decide_key)),
        r("/api/cues/use", true, S(ww::cue_mode)),
        r("/api/cues/approve", true, S(ww::approve_cues)),
        r("/api/cues/slots", true, S(ww::cue_slots)),
        r("/api/cues/ignore", true, S(ww::cue_ignore)),
        r("/api/cues/rescan", true, S(ww::cue_rescan)),
        r("/api/cues/write", true, S(ww::write_cues)),
        r("/api/cues/undo", true, S(ww::undo_cues)),
        r("/api/grid", false, G(w::grid_info)),
        r("/api/grid/approve", true, S(ww::approve_grid)),
        r("/api/grid/ignore", true, S(ww::ignore_grid)),
        r("/api/grid/write", true, S(ww::write_grids)),
        r("/api/grid/undo", true, S(ww::undo_grids)),
        r("/api/setup", false, G(w::setup)),
        r("/api/app-running", false, G(w::app_running)),
        r("/api/traktor/collection", true, S(ww::set_collection)),
        r("/api/traktor/backups", true, S(crate::native::tidy::set_keep)),
        r("/api/dj-app", true, S(ww::set_dj_app)),
        r("/api/rekordbox/database", true, S(ww::set_rekordbox_database)),
        r("/api/to-learn", false, G(w::to_learn)),
        r("/api/genres/traktor", false, G(w::genres_traktor)),
        r("/api/genres/preview", false, G(w::genres_preview)),
        r("/api/genres/use", true, S(ww::genre_mode)),
        r("/api/bpm/use", true, S(ww::bpm_mode)),
        r("/api/genres/browse", true, S(ww::genre_browse)),
        r("/api/update", false, G(wj::update_route)),
        r("/api/update/settings", true, S(wj::update_settings)),
        r("/api/mode", true, S(wj::set_mode)),
        r("/api/debug-log", true, S(wj::set_debug_log)),
        r("/api/views", true, S(wj::set_views)),
        r("/api/next-step", true, S(wj::set_next_step)),
        r("/api/restart", true, S(wj::restart)),
        r("/api/quit", true, S(wj::quit)),
        r("/api/log", false, G(crate::native::report::log)),
        r("/api/report", false, G(crate::native::report::report)),
        r("/api/tray-icon", false, G(crate::native::trayicon::status)),
        r("/api/tray-icon/set", true, S(crate::native::trayicon::set)),
        r("/api/jobs", false, G(wj::jobs_state)),
        r("/api/history", false, G(wh::history)),
        r("/api/undo/preview", false, G(wh::undo_preview)),
        r("/api/jobs/start", true, S(wj::start_job)),
        r("/api/jobs/stop", true, S(wj::stop_job)),
        r("/api/samples/folders", false, G(w::sample_folders)),
        r("/api/samples/save", true, S(ww::save_loop)),
        r("/api/samples/reveal", true, S(ww::reveal_sample)),
        r("/export", false, X),
    ]
}

/// DJTA_WEB_ROUTES=1: [{path, methods, part}] (part "rust" once ported) for the gate's coverage check.
fn routes_json() -> String {
    let rows = routes().iter().map(|r| {
        let part = "rust";
        let methods: Vec<Json> = if r.post { vec![Json::Str("POST".into())] } else { vec![Json::Str("GET".into()), Json::Str("HEAD".into())] };
        Json::Object(vec![("path".into(), Json::Str(r.path.into())), ("methods".into(), Json::List(methods)),
                          ("part".into(), Json::Str(part.into()))])
    }).collect();
    pyjson::dumps_utf8(&Json::List(rows))
}

// ---- the page ----------------------------------------------------------------------------------------------------

/// web.page_html(): index.html with each `include:` line replaced by that file from web/, its last newline dropped.
/// Each read as Python's text mode reads it, "\r\n" and "\r" as "\n" (a CRLF copy's include lines matched no `$`).
pub fn page_html() -> Result<String, Error> {
    let dir = crate::host::resources().join("web");
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).map(|t| t.replace("\r\n", "\n").replace('\r', "\n"));
    let page = read("index.html")?;
    let re = regex::Regex::new(r"(?m)^(?:/\* include: (\S+) \*/|// include: (\S+))$").unwrap();
    let mut out = String::with_capacity(page.len() * 4);
    let mut last = 0;
    for c in re.captures_iter(&page) {
        let m = c.get(0).unwrap();
        let f = c.get(1).or_else(|| c.get(2)).unwrap().as_str();
        out.push_str(&page[last..m.start()]);
        let t = read(f)?;
        out.push_str(t.strip_suffix('\n').unwrap_or(&t));
        last = m.end();
    }
    out.push_str(&page[last..]);
    // how this copy was installed (core.js' INSTALL_KIND): how to start it again, said the way it starts
    Ok(out.replacen("/* install kind */ \"zip\"", &format!("\"{}\"", crate::native::webjobs::install_kind()), 1))
}

// ---- trusted hosts (TrustedHostMiddleware) -----------------------------------------------------------------------

const LOCAL_HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];

/// web.allowed_hosts(host).
pub fn allowed_hosts(host: &str) -> Vec<String> {
    let container = std::env::var("TRACK_ANALYZER_CONTAINER").as_deref() == Ok("1");
    if matches!(host, "0.0.0.0" | "::" | "") && !container {
        return vec!["*".into()];
    }
    let mut out: Vec<String> = LOCAL_HOSTS.iter().map(|s| s.to_string()).collect();
    if container {
        let extra = std::env::var("TRACK_ANALYZER_HOSTS").unwrap_or_default();
        let extra: Vec<String> = extra.split(',').map(|h| h.trim().to_string()).filter(|h| !h.is_empty()).collect();
        if extra.iter().any(|h| h == "*") {
            return vec!["*".into()];
        }
        out.extend(extra);
    } else {
        out.push(host.to_string());
    }
    out.sort();
    out.dedup();
    out
}

fn host_ok(allowed: &[String], h: &str) -> bool {
    if allowed.iter().any(|a| a == "*") {
        return true;
    }
    let h = h.split(':').next().unwrap_or("");
    allowed.iter().any(|a| a == h || (a.starts_with('*') && h.ends_with(&a[1..])))
}

// ---- handling one request ----------------------------------------------------------------------------------------

/// Sets the cancel flag when the request's future is dropped: the browser went away before the answer.
struct Gone(Arc<AtomicBool>);

impl Drop for Gone {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

struct Shared {
    dirs: Vec<PathBuf>,
    hosts: Vec<String>,
}

/// web.py's from_this_page: a JSON body, and an Origin (when sent) naming this host.
fn from_this_page(h: &axum::http::HeaderMap) -> bool {
    let hv = |k: &str| h.get(k).and_then(|v| v.to_str().ok());
    let ct = hv("content-type").unwrap_or("").split(';').next().unwrap_or("");
    let origin = hv("origin").unwrap_or("");
    ct == "application/json" && (origin.is_empty() || origin.split_once("://").map_or(origin, |x| x.1) == hv("host").unwrap_or(""))
}

/// /guide/… (webguide.rs).
async fn guide_answer(path: String) -> Response<Body> {
    use crate::native::webguide::{Guide, guide};
    let docs = crate::host::project().join("docs");
    match tokio::task::spawn_blocking(move || guide(&docs, &path)).await {
        Ok(Some(Guide::File(ctype, b))) => {
            let mut a = answer(200, ctype, b);
            a.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            a.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
            a
        }
        Ok(Some(Guide::Redirect(to))) => {
            let mut a = answer(307, "text/plain; charset=utf-8", vec![]);
            a.headers_mut().insert(header::LOCATION, HeaderValue::from_static(to));
            a
        }
        _ => plain(404, "Not Found"),
    }
}

/// Every answer says it may not be shown in another page's frame: that page could lay its own over this one's buttons
/// (a click on Write or Undo has this page's Origin, so `from_this_page` can't tell).
async fn handle(shared: Arc<Shared>, req: axum::extract::Request) -> Response<Body> {
    let (t, method, path) = (std::time::Instant::now(), req.method().as_str().to_string(), percent_decode_path(req.uri().path()));
    let mut a = respond(shared, req).await;
    crate::debuglog::request(&format!("{method} {path}"), &path, a.status().as_u16(), t.elapsed());
    a.headers_mut().insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    a.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("frame-ancestors 'none'"));
    a
}

/// A request's work on the blocking pool, under its name ("GET /api/setup") for the log's lines about the library lock.
fn work<T: Send + 'static>(label: &str, f: impl FnOnce() -> T + Send + 'static) -> tokio::task::JoinHandle<T> {
    let label = label.to_string();
    tokio::task::spawn_blocking(move || crate::debuglog::named(&label, f))
}

async fn respond(shared: Arc<Shared>, req: axum::extract::Request) -> Response<Body> {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    if !host_ok(&shared.hosts, &host) {
        return plain(400, "Invalid host header");
    }
    let path = percent_decode_path(req.uri().path());
    let method = req.method().as_str().to_string();
    let label = format!("{method} {path}");
    if path.starts_with("/guide") && (method == "GET" || method == "HEAD") {
        return guide_answer(path).await;
    }
    let Some(route) = routes().into_iter().find(|r| r.path == path) else { return plain(404, "Not Found") };
    let allowed = if route.post { method == "POST" } else { method == "GET" || method == "HEAD" };
    if !allowed {
        let mut r = plain(405, "Method Not Allowed");
        let allow = if route.post { "POST" } else { "GET, HEAD" };
        r.headers_mut().insert(header::ALLOW, HeaderValue::from_static(allow));
        return r;
    }
    let query = Query::parse(req.uri().query().unwrap_or(""));
    let headers = req.headers().clone();
    let head = method == "HEAD";
    let cancel = Arc::new(AtomicBool::new(false));
    let _gone = Gone(cancel.clone());
    let out = match route.kind {
        Kind::Doing => {
            let l = doing_now().into_iter().map(Json::Str).collect();
            json_answer(200, &Json::Object(vec![("doing".into(), Json::List(l))]))
        }
        Kind::Page => {
            let r = tokio::task::spawn_blocking(page_html).await.unwrap_or_else(|e| Err(Error::Py(format!("RuntimeError: {e}"))));
            match r {
                Ok(html) => {
                    let mut a = answer(200, "text/html; charset=utf-8", html.into_bytes());
                    a.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                    a
                }
                Err(e) => failed(e),
            }
        }
        Kind::Export => {
            let dirs = shared.dirs.clone();
            let r = tokio::task::spawn_blocking(move || crate::native::webread::snapshot(&dirs, &|m| crate::host::log(m))).await
                .unwrap_or_else(|e| Err(Error::Py(format!("RuntimeError: {e}"))));
            match r {
                Ok(html) => {
                    let mut a = answer(200, "text/html; charset=utf-8", html.into_bytes());
                    let name = format!("attachment; filename=\"track-analyzer-{}.html\"", local_date());
                    a.headers_mut().insert(header::CONTENT_DISPOSITION, HeaderValue::from_str(&name).unwrap());
                    a
                }
                Err(e) => failed(e),
            }
        }
        Kind::Get(f) => {
            let ctx = Ctx { dirs: shared.dirs.clone(), cancel: cancel.clone() };
            let what = asked(&path);
            let r = work(&label, move || {
                let _d = what.map(|w| Doing::new(&format!("Getting {w}")));
                f(&ctx, &query)
            }).await.unwrap_or_else(|e| Err(Error::Py(format!("RuntimeError: {e}"))));
            match r {
                Ok(v) => json_answer(200, &v),
                Err(e) => failed(e),
            }
        }
        Kind::Gone(f) => {
            let ctx = Ctx { dirs: shared.dirs.clone(), cancel: cancel.clone() };
            let r = work(&label, move || f(&ctx, &query)).await.unwrap_or_else(|e| Err(Error::Py(format!("RuntimeError: {e}"))));
            match r {
                Ok(v) => json_answer(200, &v),
                Err(e) => failed_or_gone(e),
            }
        }
        Kind::File(f) => {
            let ctx = Ctx { dirs: shared.dirs.clone(), cancel: cancel.clone() };
            let r = work(&label, move || f(&ctx, &query)).await.unwrap_or_else(|e| Err(Error::Py(format!("RuntimeError: {e}"))));
            match r {
                Ok(p) => file_answer(&p, &headers, head).await,
                Err(e) => failed_or_gone(e),
            }
        }
        Kind::Wav(f) => {
            let ctx = Ctx { dirs: shared.dirs.clone(), cancel: cancel.clone() };
            let r = work(&label, move || f(&ctx, &query)).await.unwrap_or_else(|e| Err(Error::Py(format!("RuntimeError: {e}"))));
            match r {
                Ok(b) => {
                    let mut a = answer(200, "audio/wav", b);
                    a.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                    a
                }
                Err(e) => failed_or_gone(e),
            }
        }
        Kind::Art => {
            use crate::native::webart::{Art, art};
            let ctx = Ctx { dirs: shared.dirs.clone(), cancel: cancel.clone() };
            let r = work(&label, move || art(&ctx, &query)).await.unwrap_or_else(|e| Err(Error::Py(format!("RuntimeError: {e}"))));
            let (mut a, keep) = match r {
                Ok(Art::Jpeg(b)) => (answer(200, "image/jpeg", b), "private, max-age=3600"),
                Ok(Art::None) => (answer(204, "image/jpeg", vec![]), "no-store"),
                Ok(Art::NotATrack) => (plain(404, "Not Found"), "no-store"),
                Err(e) => (failed(e), "no-store"),
            };
            a.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(keep));
            a.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
            a
        }
        Kind::Upload => upload(req, &query).await,
        Kind::Post(f) => {
            if !from_this_page(&headers) {
                return error_json(403, err("not allowed".into()));
            }
            let body = match axum::body::to_bytes(req.into_body(), usize::MAX).await {
                Ok(b) => b,
                Err(e) => return failed(Error::Py(format!("OSError: {e}"))),
            };
            let ctx = Ctx { dirs: shared.dirs.clone(), cancel: cancel.clone() };
            let r = work(&label, move || {
                let text = std::str::from_utf8(&body).map_err(|_| Error::Py("UnicodeDecodeError: the body isn't UTF-8".into()))?;
                match pyjson::loads(text) {
                    // web.answered: the page's answer to "Is Traktor closed?" (only asked where it can't be seen)
                    Ok(Json::Object(o)) => crate::tk::page_answer(o.iter().rev().find(|x| x.0 == "traktor_closed")
                        .is_some_and(|x| x.1 == Json::Bool(true)), || f(&ctx, &o)),
                    Ok(_) => Err(Error::Py("ValueError: the body must be a JSON object".into())),
                    Err(m) => Err(Error::Py(format!("JSONDecodeError: {}", json_error(text, &m)))),
                }
            }).await.unwrap_or_else(|e| Err(Error::Py(format!("RuntimeError: {e}"))));
            match r {
                Ok(v) => json_answer(200, &v),
                Err(e) => failed(e),
            }
        }
    };
    if head {
        let (parts, _) = out.into_parts();
        return Response::from_parts(parts, Body::empty());
    }
    out
}

fn percent_decode_path(p: &str) -> String {
    let b = p.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push(h * 16 + l);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// time.strftime('%Y-%m-%d') in local time.
pub fn local_date() -> String {
    local_stamp(now_secs())[..10].to_string()
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// time.strftime("%Y-%m-%d %H:%M", time.localtime(t)).
pub fn local_stamp(t: i64) -> String {
    let [y, mo, d, h, mi, _] = library::localtime::local(t).as_ref().map_or([1900, 1, 0, 0, 0, 0], library::localtime::fields);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
}

/// time.strftime("%Y-%m-%d %H:%M") now.
pub fn local_now() -> String {
    local_stamp(now_secs())
}

// ---- the command ---------------------------------------------------------------------------------------------------

/// The `--logs` folders as web.py resolves them (expanded, absolute), else host::logs() (stage 15b).
fn log_dirs(ns: &Namespace) -> Vec<PathBuf> {
    match get(ns, "logs") {
        Json::List(l) if !l.is_empty() => l.iter().filter_map(|d| match d {
            Json::Str(s) => {
                let p = PathBuf::from(crate::py_path(s));
                let p = if p.is_absolute() { p } else { std::env::current_dir().unwrap_or_default().join(p) };
                Some(library::pathpy::canonical(&p).unwrap_or(p))
            }
            _ => None,
        }).collect(),
        _ => vec![crate::host::logs()],
    }
}

/// `web`, the binary's own since stage 14-4d (None is never returned now: kept for main's hand-off shape).
pub fn run(ns: &Namespace) -> Option<ExitCode> {
    if std::env::var("DJTA_WEB_ROUTES").as_deref() == Ok("1") {
        println!("{}", routes_json());
        return Some(ExitCode::SUCCESS);
    }
    let dirs = log_dirs(ns);
    if let Json::Str(out) = get(ns, "export") {
        return Some(export_file(out, &dirs));
    }
    if truthy(ns, "debug") {
        crate::debuglog::flag();
    }
    let host = text(ns, "host").to_string();
    let port = match get(ns, "port") { Json::Int(p) => *p, _ => 8766 };
    Some(serve(&host, port, dirs, !truthy(ns, "no_open")))
}

/// web.export_file(out, logs).
fn export_file(out: &str, dirs: &[PathBuf]) -> ExitCode {
    let path = PathBuf::from(crate::py_path(out));
    let r = crate::native::webread::snapshot(dirs, &|m| crate::host::log(m)).and_then(|html| {
        std::fs::write(&path, html)?;
        Ok(std::fs::metadata(&path)?.len())
    });
    match r {
        Ok(n) => {
            crate::host::log(&format!("Snapshot saved: {} ({:.1} MB). Opens in any browser, read-only.", path.display(), n as f64 / 1e6));
            ExitCode::SUCCESS
        }
        Err(Error::Py(m)) if m.starts_with("SystemExit: ") => {
            crate::host::log(&m["SystemExit: ".len()..]);
            ExitCode::from(1)
        }
        Err(e) => {
            crate::host::log(&format!("{e:?}"));
            ExitCode::from(1)
        }
    }
}

/// web.serve(host, port, logs, open_browser).
fn serve(host: &str, port: i64, dirs: Vec<PathBuf>, open_browser: bool) -> ExitCode {
    if let Some(code) = crate::native::webjobs::setup_at_start(&format!("{host}:{port}"), open_browser) {
        return code; // a Windows update's setup was waiting: it installs and starts the app again
    }
    let url = format!("http://{host}:{port}/");
    crate::debuglog::start_server();
    library::ondisk::keep_slow();
    crate::host::log(&format!("Puppi3's Track Analyzer web page on {url}  (Ctrl-C to stop)"));
    crate::native::webjobs::settle_mode();
    crate::native::webjobs::note_running_version();
    let shared = Arc::new(Shared { dirs, hosts: allowed_hosts(host) });
    let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().max_blocking_threads(40).build() {
        Ok(rt) => rt,
        Err(e) => {
            crate::host::log(&format!("{e}"));
            return ExitCode::from(1);
        }
    };
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(5));
        note_long_steps();
        crate::native::webjobs::note_job();
    });
    std::thread::spawn(crate::native::webread::start_facts); // the log's first lines: what this run works with
    std::thread::spawn(crate::native::webread::correction_counts_start); // counting proposed cue corrections now
    let addr = format!("{host}:{port}");
    let code = rt.block_on(async move {
        let listener = match tokio::net::TcpListener::bind(&addr).await {
            Ok(l) => l,
            Err(e) => {
                crate::host::log(&format!("ERROR:    [Errno {}] {e}", e.raw_os_error().unwrap_or(0)));
                return ExitCode::from(1);
            }
        };
        crate::debuglog::keep();
        tokio::spawn(crate::debuglog::window_closed());
        if open_browser {
            let u = url.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                let opener = if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" };
                let _ = std::process::Command::new(opener).arg(u).spawn();
            });
        }
        let app = axum::Router::new().fallback(move |req: axum::extract::Request| handle(shared.clone(), req));
        let (told, stopping) = tokio::sync::oneshot::channel::<()>();
        let stop = async move {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = SHUTDOWN.notified() => {}
            }
            let _ = told.send(());
        };
        // uvicorn's timeout_graceful_shutdown=1: an open audio stream doesn't hold the stop up
        tokio::select! {
            _ = axum::serve(listener, app).with_graceful_shutdown(stop) => {}
            _ = async { if stopping.await.is_ok() { tokio::time::sleep(std::time::Duration::from_secs(1)).await } else { std::future::pending::<()>().await } } => {}
        }
        ExitCode::SUCCESS
    });
    wind_down(rt, &WRITES, std::time::Duration::from_secs(2));
    if code != ExitCode::SUCCESS {
        return code; // couldn't listen: uvicorn's SystemExit, before anything ran
    }
    // a scan the page started stops as Ctrl-C would stop it (it continues next time)
    crate::native::webjobs::stop_on_exit();
    if crate::native::webjobs::restart_asked() {
        crate::debuglog::restarts();
        return crate::native::webjobs::start_again();
    }
    crate::host::log(crate::debuglog::STOPPED);
    code
}

/// The runtime's end: the writes into the DJ app finish, whatever they take, and every other request still on the
/// blocking pool gets `limit`. Dropping the runtime would wait for all of them: one asking a network share that stopped
/// answering kept the process alive minutes after Quit (2026-12-24). Those requests' pages are gone; their threads end
/// with the process.
fn wind_down(rt: tokio::runtime::Runtime, writes: &Writes, limit: std::time::Duration) {
    writes.stop(|| crate::host::log("Finishing a write into your DJ app before stopping…"));
    rt.shutdown_timeout(limit);
}

/// The writes into the DJ app that run in this process, on the blocking pool (jobs are processes of their own): cues,
/// grids, their undo and a track edited by hand. `wind_down` waits for them, as one cut off halfway leaves Rekordbox's
/// master.db written and its analysis files not.
pub struct Writes {
    /// (how many are running, whether the server is stopping)
    state: Mutex<(usize, bool)>,
    ended: std::sync::Condvar,
}

/// A write that is running, until it's dropped.
pub struct Writing<'a>(&'a Writes);

impl Writes {
    const fn new() -> Writes {
        Writes { state: Mutex::new((0, false)), ended: std::sync::Condvar::new() }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, (usize, bool)> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A write that begins now; None once the server is stopping.
    fn start(&self) -> Option<Writing<'_>> {
        let mut s = self.state();
        if s.1 {
            return None;
        }
        s.0 += 1;
        Some(Writing(self))
    }

    /// No write begins from here on; returns once the running ones have ended (`waits` is called first if there are any).
    fn stop(&self, waits: impl FnOnce()) {
        let mut s = self.state();
        s.1 = true;
        if s.0 > 0 {
            drop(s);
            waits();
            s = self.state();
        }
        while s.0 > 0 {
            s = self.ended.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Drop for Writing<'_> {
    fn drop(&mut self) {
        self.0.state().0 -= 1;
        self.0.ended.notify_all();
    }
}

static WRITES: Writes = Writes::new();

/// Held by a request while it writes into the DJ app, until its Recent changes row is there too; an error when the
/// server is stopping. A request that takes the library's lock takes that first: one waiting there behind a stuck
/// request would hold Quit up.
pub fn writing() -> Result<Writing<'static>, Error> {
    let Some(w) = WRITES.start() else {
        return Err(Error::Py("ValueError: The analyzer is stopping, so nothing was written.".into()));
    };
    crate::native::stand_in_slow_write();
    Ok(w)
}

/// Set by /api/restart: the server stops (web.restart's `should_exit`).
pub static SHUTDOWN: std::sync::LazyLock<tokio::sync::Notify> = std::sync::LazyLock::new(tokio::sync::Notify::new);

// ---- the media answers (stage 14-4c) ---------------------------------------------------------------------------

/// web.py's gone() for analysis.Cancelled (the page left the track), else failed(e).
fn failed_or_gone(e: Error) -> Response<Body> {
    match &e {
        Error::Py(m) if m.starts_with(CANCELLED) => error_json(499, err("cancelled: the page no longer wanted it".into())),
        _ => failed(e),
    }
}

/// A file's bytes [start, end) as the body, read on the runtime in FileResponse's 64 KiB chunks.
struct Chunks(tokio::sync::mpsc::Receiver<std::io::Result<axum::body::Bytes>>);

impl futures_core::Stream for Chunks {
    type Item = std::io::Result<axum::body::Bytes>;
    fn poll_next(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

/// The body: each piece either bytes of its own or a range of the file, sent in order.
enum Piece {
    Bytes(Vec<u8>),
    File(u64, u64),
}

fn file_body(path: PathBuf, pieces: Vec<Piece>) -> Body {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let (tx, rx) = tokio::sync::mpsc::channel(4);
    tokio::spawn(async move {
        let mut f = None;
        for p in pieces {
            match p {
                Piece::Bytes(b) => {
                    if tx.send(Ok(b.into())).await.is_err() {
                        return;
                    }
                }
                Piece::File(mut a, z) => {
                    if f.is_none() {
                        match tokio::fs::File::open(&path).await {
                            Ok(x) => f = Some(x),
                            Err(e) => {
                                let _ = tx.send(Err(e)).await;
                                return;
                            }
                        }
                    }
                    let file = f.as_mut().unwrap();
                    if let Err(e) = file.seek(std::io::SeekFrom::Start(a)).await {
                        let _ = tx.send(Err(e)).await;
                        return;
                    }
                    while a < z {
                        let mut buf = vec![0u8; (z - a).min(64 * 1024) as usize];
                        match file.read(&mut buf).await {
                            Ok(0) => return, // shorter than it was: the answer ends early, as Starlette's would
                            Ok(n) => {
                                buf.truncate(n);
                                a += n as u64;
                                if tx.send(Ok(buf.into())).await.is_err() {
                                    return; // the browser went away
                                }
                            }
                            Err(e) => {
                                let _ = tx.send(Err(e)).await;
                                return;
                            }
                        }
                    }
                }
            }
        }
    });
    Body::from_stream(Chunks(rx))
}

/// Starlette's MalformedRangeHeader / RangeNotSatisfiable.
enum RangeErr {
    Malformed(&'static str),
    Unsatisfiable,
}

/// int(s) of a str, as Python reads it: surrounding whitespace, a sign, digits with single underscores between them.
fn py_int_str(s: &str) -> Option<i64> {
    let t = s.trim_matches(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c));
    let (neg, d) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    if d.is_empty() || d.starts_with('_') || d.ends_with('_') || d.contains("__") {
        return None;
    }
    let mut v: i64 = 0;
    for c in d.chars() {
        if c == '_' {
            continue;
        }
        v = v.checked_mul(10)?.checked_add(c.to_digit(10)? as i64)?;
    }
    Some(if neg { -v } else { v })
}

/// FileResponse._parse_range_header(http_range, file_size): the byte ranges [start, end), merged when several.
fn parse_range(http_range: &str, size: i64) -> Result<Vec<(i64, i64)>, RangeErr> {
    let Some((units, range)) = http_range.split_once('=') else { return Err(RangeErr::Malformed("Malformed range header.")) };
    if units.trim().to_lowercase() != "bytes" {
        return Err(RangeErr::Malformed("Only support bytes range"));
    }
    if range.matches(',').count() + 1 > 100 {
        return Ok(vec![]);
    }
    let mut ranges = vec![];
    for part in range.split(',') {
        let part = part.trim();
        if part.is_empty() || part == "-" || !part.contains('-') {
            continue;
        }
        let (a, b) = part.split_once('-').unwrap();
        let (a, b) = (a.trim(), b.trim());
        // start = int(a) if a else max(size - int(b), 0); end = int(b) + 1 if a and b and int(b) < size else size
        let start = if a.is_empty() {
            match py_int_str(b) {
                Some(v) => (size - v).max(0),
                None => continue,
            }
        } else {
            match py_int_str(a) {
                Some(v) => v,
                None => continue,
            }
        };
        let end = if !a.is_empty() && !b.is_empty() {
            match py_int_str(b) {
                Some(v) if v < size => v + 1,
                Some(_) => size,
                None => continue,
            }
        } else {
            size
        };
        ranges.push((start, end));
    }
    if ranges.is_empty() {
        return Err(RangeErr::Malformed("Range header: range must be requested"));
    }
    if ranges.iter().any(|(a, _)| !(0 <= *a && *a < size)) {
        return Err(RangeErr::Unsatisfiable);
    }
    if ranges.iter().any(|(a, b)| a >= b) {
        return Err(RangeErr::Malformed("Range header: start must be less than end"));
    }
    if ranges.len() == 1 {
        return Ok(ranges);
    }
    ranges.sort();
    let mut out = vec![ranges[0]];
    for &(a, b) in &ranges[1..] {
        let last = out.last_mut().unwrap();
        if a <= last.1 {
            last.1 = last.1.max(b);
        } else {
            out.push((a, b));
        }
    }
    Ok(out)
}

/// Starlette's multipart boundary, token_hex(13): 26 hex digits, new for each answer. From std's randomly seeded
/// hasher, on every system (it read /dev/urandom and ignored the error, so on Windows it was always 26 zeros).
fn boundary() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::with_capacity(26);
    for k in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(k);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out.truncate(26);
    out
}

/// email.utils.formatdate(t, usegmt=True).
pub fn http_date(t: f64) -> String {
    let secs = t.floor() as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // days since 1970-01-01 to a civil date (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize];
    let mon = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m - 1) as usize];
    format!("{wd}, {d:02} {mon} {y:04} {:02}:{:02}:{:02} GMT", rem / 3600, rem / 60 % 60, rem % 60)
}

/// MD5 of the bytes, as hex (FileResponse's ETag).
pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32).collect();
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_le_bytes());
    for chunk in msg.chunks(64) {
        let w: Vec<u32> = chunk.chunks(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(w[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    [a0, b0, c0, d0].iter().flat_map(|v| v.to_le_bytes()).map(|b| format!("{b:02x}")).collect()
}

/// mimetypes.guess_type(path)[0]: Python's own table, then the system's mime.types files it reads (later ones win),
/// the extension as written, else lowercased.
pub fn guess_type(path: &str) -> Option<String> {
    static TABLE: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        // the audio part of Python 3.11's _types_map_default (.flac, .m4a and .ogg come from the system's files)
        let mut m: Vec<(String, String)> = [(".mp3", "audio/mpeg"), (".wav", "audio/x-wav"), (".aif", "audio/x-aiff"),
            (".aiff", "audio/x-aiff"), (".aifc", "audio/x-aiff"), (".opus", "audio/opus"), (".mp2", "audio/mpeg")]
            .iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        if !cfg!(windows) {
            for f in ["/etc/mime.types", "/etc/httpd/mime.types", "/etc/httpd/conf/mime.types", "/etc/apache/mime.types",
                      "/etc/apache2/mime.types", "/usr/local/etc/httpd/conf/mime.types", "/usr/local/lib/netscape/mime.types",
                      "/usr/local/etc/httpd/conf/mime.types", "/usr/local/etc/mime.types"] {
                let Ok(text) = std::fs::read_to_string(f) else { continue };
                for line in text.lines() {
                    let mut words: Vec<&str> = line.split_whitespace().collect();
                    if let Some(i) = words.iter().position(|w| w.starts_with('#')) {
                        words.truncate(i);
                    }
                    let Some((ty, exts)) = words.split_first() else { continue };
                    for e in exts {
                        let e = format!(".{e}");
                        match m.iter_mut().find(|x| x.0 == e) {
                            Some(x) => x.1 = ty.to_string(),
                            None => m.push((e, ty.to_string())),
                        }
                    }
                }
            }
        }
        m
    });
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = name.trim_start_matches('.');
    let ext = &stem[stem.rfind('.')?..];
    let find = |e: &str| t.iter().find(|x| x.0 == e).map(|x| x.1.clone());
    find(ext).or_else(|| find(&ext.to_lowercase()))
}

/// Starlette's FileResponse(path): Content-Type from the name, Accept-Ranges, Content-Length, Last-Modified and an
/// ETag from the file's time and size; a Range (with If-Range matching either) answered 206, several as
/// multipart/byteranges; a bad one 400 or 416.
async fn file_answer(p: &std::path::Path, h: &axum::http::HeaderMap, head: bool) -> Response<Body> {
    let meta = match std::fs::metadata(p) {
        Ok(m) if m.is_file() => m,
        _ => {
            host_log_bug(&format!("RuntimeError: File at path {} is not a file or does not exist.", p.display()));
            return plain(500, "Internal Server Error");
        }
    };
    let size = meta.len() as i64;
    let mtime = library::pathpy::st_mtime(&meta).unwrap_or(0.0);
    let ctype = guess_type(&p.to_string_lossy()).unwrap_or_else(|| "application/octet-stream".into());
    let last_modified = http_date(mtime);
    let etag = format!("\"{}\"", md5_hex(format!("{}-{size}", pyjson::float_repr(mtime)).as_bytes()));
    let hv = |k: &str| h.get(k).and_then(|v| v.to_str().ok());
    let mut r = Response::new(Body::empty());
    let set = |r: &mut Response<Body>, k: &'static str, v: &str| {
        r.headers_mut().insert(k, HeaderValue::from_str(v).unwrap_or(HeaderValue::from_static("")));
    };
    set(&mut r, "content-type", &ctype);
    set(&mut r, "accept-ranges", "bytes");
    set(&mut r, "content-length", &size.to_string());
    set(&mut r, "last-modified", &last_modified);
    set(&mut r, "etag", &etag);
    let range = hv("range");
    let use_range = match (range, hv("if-range")) {
        (None, _) => false,
        (Some(_), None) => true,
        (Some(_), Some(ir)) => !ir.starts_with("W/") && (ir == last_modified || ir == etag),
    };
    let ranges = if use_range {
        match parse_range(range.unwrap(), size) {
            Ok(x) => x,
            Err(RangeErr::Malformed(m)) => return plain(400, m),
            Err(RangeErr::Unsatisfiable) => {
                let mut a = plain(416, "");
                set(&mut a, "content-range", &format!("bytes */{size}"));
                return a;
            }
        }
    } else {
        vec![]
    };
    let pieces = match ranges.len() {
        0 => vec![Piece::File(0, size as u64)],
        1 => {
            let (a, z) = ranges[0];
            *r.status_mut() = StatusCode::PARTIAL_CONTENT;
            set(&mut r, "content-range", &format!("bytes {a}-{}/{size}", z - 1));
            set(&mut r, "content-length", &(z - a).to_string());
            vec![Piece::File(a as u64, z as u64)]
        }
        _ => {
            let boundary = boundary();
            let mut pieces = vec![];
            let mut len = 0i64;
            for &(a, z) in &ranges {
                let head = format!("--{boundary}\r\nContent-Type: {ctype}\r\nContent-Range: bytes {a}-{}/{size}\r\n\r\n", z - 1);
                len += head.len() as i64 + (z - a) + 2;
                pieces.push(Piece::Bytes(head.into_bytes()));
                pieces.push(Piece::File(a as u64, z as u64));
                pieces.push(Piece::Bytes(b"\r\n".to_vec()));
            }
            let tail = format!("--{boundary}--");
            len += tail.len() as i64;
            pieces.push(Piece::Bytes(tail.into_bytes()));
            *r.status_mut() = StatusCode::PARTIAL_CONTENT;
            set(&mut r, "content-type", &format!("multipart/byteranges; boundary={boundary}"));
            set(&mut r, "content-length", &len.to_string());
            pieces
        }
    };
    if !head {
        *r.body_mut() = file_body(p.to_path_buf(), pieces);
    }
    r
}

/// An upload's file until it's whole: removed when the upload fails, or its connection goes (which drops upload()'s future).
struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        if std::fs::remove_file(&self.0).is_ok()
            && let Some(d) = self.0.parent()
        {
            let _ = std::fs::remove_dir(d); // only when it's empty
        }
    }
}

/// POST /api/mix-upload: web.mix_upload: a dropped mix's bytes streamed to UPLOADS. Not JSON, so the custom header
/// stands in for from_this_page's content type (another site can't send it without a CORS preflight).
async fn upload(req: axum::extract::Request, q: &Query) -> Response<Body> {
    use tokio::io::AsyncWriteExt;
    let h = req.headers();
    let hv = |k: &str| h.get(k).and_then(|v| v.to_str().ok());
    let origin = hv("origin").unwrap_or("");
    if hv("x-track-analyzer") != Some("upload")
        || (!origin.is_empty() && origin.split_once("://").map_or(origin, |x| x.1) != hv("host").unwrap_or("")) {
        return error_json(403, err("not allowed".into()));
    }
    // refused (busy, not audio): UPLOADS left alone, a running job may be reading it
    let dest = match crate::native::webmedia::upload_name(q.get("name").unwrap_or("")) {
        Ok(d) => d,
        Err(e) => return failed(e),
    };
    let part = Part(PathBuf::from(format!("{}.part", dest.display())));
    let mut stream = req.into_body().into_data_stream();
    let r: Result<(), Error> = async {
        let mut f = tokio::fs::File::create(&part.0).await?;
        while let Some(chunk) = std::future::poll_fn(|cx| futures_core::Stream::poll_next(std::pin::Pin::new(&mut stream), cx)).await {
            let chunk = chunk.map_err(|e| Error::Py(format!("ClientDisconnect: {e}")))?;
            f.write_all(&chunk).await?;
        }
        f.flush().await?;
        drop(f);
        tokio::fs::rename(&part.0, &dest).await?;
        Ok(())
    }.await;
    match r {
        Ok(()) => json_answer(200, &Json::Object(vec![("path".into(), Json::Str(dest.display().to_string()))])),
        Err(e) => failed(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Quit during a write: it ends first, however short the limit for the rest, and none begins after it.
    #[test]
    fn stopping_waits_for_a_write_and_refuses_the_next() {
        let rt = tokio::runtime::Builder::new_multi_thread().build().unwrap();
        let writes: &'static Writes = Box::leak(Box::new(Writes::new()));
        let done = Arc::new(AtomicBool::new(false));
        let (told, started) = std::sync::mpsc::channel();
        let d = done.clone();
        rt.spawn_blocking(move || {
            let _w = writes.start().unwrap();
            told.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(600));
            d.store(true, Ordering::SeqCst);
        });
        started.recv().unwrap();
        wind_down(rt, writes, Duration::from_millis(1));
        assert!(done.load(Ordering::SeqCst), "the write was cut off");
        assert!(writes.start().is_none(), "a write began while stopping");
    }

    /// A write that fails or panics doesn't keep Quit waiting.
    #[test]
    fn a_write_that_panics_has_ended() {
        let writes = Writes::new();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _w = writes.start().unwrap();
            panic!("a write that failed");
        }));
        assert!(r.is_err());
        writes.stop(|| panic!("waited for a write that is over"));
    }

    /// A request stuck on a share that stopped answering isn't waited for.
    #[test]
    fn stopping_leaves_a_stuck_request() {
        let rt = tokio::runtime::Builder::new_multi_thread().build().unwrap();
        let (told, started) = std::sync::mpsc::channel();
        let (_end, stuck) = std::sync::mpsc::channel::<()>();
        rt.spawn_blocking(move || {
            told.send(()).unwrap();
            let _ = stuck.recv(); // until the test is over
        });
        started.recv().unwrap();
        let (t, writes) = (Instant::now(), Writes::new());
        wind_down(rt, &writes, Duration::from_millis(100));
        assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
    }

    #[test]
    fn multipart_boundaries_are_random_hex() {
        let (a, b) = (boundary(), boundary());
        assert!(a.len() == 26 && a.bytes().all(|c| c.is_ascii_hexdigit()), "{a}");
        assert_ne!(a, b);
        assert_ne!(a, "0".repeat(26));
    }

    #[test]
    fn query_as_starlette_reads_it() {
        let q = Query::parse("a=1&b=x+y%2Fz&a=2&c&d=%E2%82%AC&e=%zz");
        assert_eq!(q.get("a"), Some("2"));
        assert_eq!(q.get("b"), Some("x y/z"));
        assert_eq!(q.get("c"), Some(""));
        assert_eq!(q.get("d"), Some("€"));
        assert_eq!(q.get("e"), Some("%zz"));
        assert!(matches!(q.need("zz"), Err(Error::Py(m)) if m == "KeyError: 'zz'"));
    }

    #[test]
    fn floats_as_python_reads_them() {
        assert_eq!(py_float(" 4.5 ").unwrap(), 4.5);
        assert!(py_float("-InF").unwrap().is_infinite());
        assert!(matches!(py_float("x1"), Err(Error::Py(m)) if m == "ValueError: could not convert string to float: 'x1'"));
        assert!(matches!(py_int(f64::NAN), Err(Error::Py(m)) if m.starts_with("ValueError")));
    }

    #[test]
    fn json_errors_as_python_words_them() {
        let e = |t: &str| json_error(t, &pyjson::loads(t).unwrap_err());
        assert_eq!(e("{not json"), "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)");
        assert_eq!(e(""), "Expecting value: line 1 column 1 (char 0)");
        assert_eq!(e("[1,\n 2"), "Expecting ',' delimiter: line 2 column 3 (char 6)");
    }

    /// test_doing.py's steps_show_while_they_run_and_go_after and a_failed_step_is_cleared (other tests in this
    /// binary may name steps of their own meanwhile: only this test's are looked at).
    #[test]
    fn steps_show_while_they_run_and_go_after() {
        let mine = |t: &[&str]| doing_now().into_iter().filter(|x| t.contains(&x.as_str())).collect::<Vec<_>>();
        let (a, b) = ("Reading your cues (doing test)", "Counting proposed corrections of your cues: 3 of 10 tracks (doing test)");
        assert!(mine(&[a, b]).is_empty());
        {
            let say = Doing::new(a);
            {
                let _twice = Doing::new(a); // two requests waiting on the same step: named once
                assert_eq!(mine(&[a, b]), [a]);
            }
            say.say(b);
            assert_eq!(mine(&[a, b]), [b]);
        }
        assert!(mine(&[a, b]).is_empty());
        let c = "Reading your colours (doing test)";
        let failed = || -> Result<(), std::io::Error> {
            let _d = Doing::new(c);
            Err(std::io::Error::other("gone"))
        };
        assert!(failed().is_err());
        assert!(mine(&[c]).is_empty());
        let r = std::panic::catch_unwind(|| {
            let _d = Doing::new(c);
            panic!("gone");
        });
        assert!(r.is_err());
        assert!(mine(&[c]).is_empty());
    }

    #[test]
    fn hosts() {
        assert_eq!(allowed_hosts("127.0.0.1"), vec!["127.0.0.1", "localhost"]);
        assert!(host_ok(&allowed_hosts("127.0.0.1"), "localhost:8766"));
        assert!(!host_ok(&allowed_hosts("127.0.0.1"), "evil.example:8766"));
        assert!(host_ok(&allowed_hosts("0.0.0.0"), "anything"));
    }
}
