//! web.py's read-only routes (docs/RUST.md stage 14-4a), each as its function in web.py does it. A child of native.rs:
//! its helpers (db, view_db, the colour and hype bodies) are used as they are. `library(lib)`'s swap of
//! collection.DB is a connection to the view's database here, under the same lock.

use super::*;
use crate::web::{Ctx, Doing, Query, py_float, py_int, py_repr};
use std::sync::Mutex;
use library::pathpy::WIN;

#[path = "webfindings.rs"]
mod findings;

type J = Result<Json, Error>;

/// web._lock: one request at a time works in a library.
static LIB: Mutex<()> = Mutex::new(());

pub(super) fn lib_lock() -> std::sync::MutexGuard<'static, ()> {
    let g = match LIB.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            // taken: who has it and how long this one waited go in the log (a slow answer holds every other one up)
            let (t, behind) = (std::time::Instant::now(), crate::debuglog::holder());
            let g = LIB.lock().unwrap_or_else(|e| e.into_inner());
            crate::debuglog::waited(t.elapsed(), &behind);
            g
        }
    };
    crate::debuglog::holds();
    g
}

/// The log's first lines, whatever the debug log's switch says: the version, the system, the data folder, and the DJ
/// app's library with how many of its tracks are on each disk or share (a mapped drive with its share: a track there
/// costs a network round trip each time it's asked about). No track's file is looked at and the library lock isn't
/// taken: a stuck request may hold it, and slow files are what the log is asked about.
pub fn start_facts() {
    use crate::debuglog::{count, root_of, say};
    say(&format!("Version {}, {} {}, data folder {}", super::webjobs::installed_version().unwrap_or_else(|_| "?".into()),
                 std::env::consts::OS, std::env::consts::ARCH, host::home().display()));
    let read = || -> Result<(&'static str, String, Vec<String>), Error> {
        if tk::app()? == "rekordbox" {
            let db = rbsync::find(None)?;
            let files = rb_rows(&db)?.tracks.iter().map(|t| rbsync::norm(&rb_text(t, "path"))).filter(|p| !p.is_empty()).collect();
            return Ok(("Rekordbox", db.display().to_string(), files));
        }
        let nml = tk::find_collection(None)?;
        let text = library::traktor::read_text(&nml)?;
        let (c0, c1) = (text.find("<COLLECTION").unwrap_or(0), text.find("</COLLECTION>").unwrap_or(text.len()));
        let files = library::traktor::findall_tags(text.get(c0..c1).unwrap_or(""), "LOCATION").into_iter()
            .map(|loc| library::traktor::location_file(&library::traktor::attrs(loc))).collect();
        Ok(("Traktor", nml.display().to_string(), files))
    };
    match read() {
        Ok((app, lib, files)) => {
            let mut roots: Vec<(String, usize)> = vec![];
            for f in &files {
                let r = root_of(f);
                match roots.iter_mut().find(|x| x.0 == r) {
                    Some(x) => x.1 += 1,
                    None => roots.push((r, 1)),
                }
            }
            roots.sort_by(|a, b| b.1.cmp(&a.1));
            let on = roots.iter().map(|(r, n)| match library::pathpy::drive_share(r) {
                Some(share) => format!("{} on {r}, the network share {share}", count(*n)),
                None => format!("{} on {r}", count(*n)),
            }).collect::<Vec<_>>().join("; ");
            let on = if on.is_empty() { on } else { format!(" ({on})") };
            say(&format!("{app}'s library {lib}: {} tracks{on}", count(files.len())));
        }
        Err(e) => say(&format!("The DJ app's library wasn't read: {}", err_text(&e))),
    }
}

pub(super) fn obj(v: Vec<(&str, Json)>) -> Json {
    Json::Object(v.into_iter().map(|(k, x)| (k.to_string(), x)).collect())
}

pub(super) fn s(x: impl Into<String>) -> Json {
    Json::Str(x.into())
}

fn opt_s(x: Option<String>) -> Json {
    x.map_or(Json::Null, Json::Str)
}

/// q.get("lib", "native").
fn q_lib(q: &Query) -> String {
    q.get("lib").unwrap_or("native").to_string()
}

fn is_view(lib: &str) -> bool {
    !lib.is_empty() && lib != "native"
}

/// Whether there is a tempo view at `bpm`. Asked before `view_db`, which makes the folder of one that isn't there.
fn view_there(bpm: f64) -> bool {
    bpm.is_finite() && bpm > 0.0 && view_home(bpm).join("collection.db").exists()
}

fn no_tempo_view<T>(bpm: f64) -> Result<T, Error> {
    tk::exit(format!("No {} BPM tempo view yet: scan it on the Setup tab (Tempo view step).", tt::fmt_g(bpm)))
}

/// web.library(lib)'s database: the normal one, or the view's (made ready as tempo.view_db makes it). A view that isn't
/// there is refused: any ?lib= made an empty data/at-<n>, listed as a library from then on (docs/notes/bugs.md).
fn lib_con(lib: &str) -> Result<Con, Error> {
    if !is_view(lib) {
        return db();
    }
    let bpm = py_float(lib.strip_prefix("at-").unwrap_or(lib))?;
    if view_there(bpm) { view_db(bpm) } else { no_tempo_view(bpm) }
}

/// json.loads(path.read_text()) where the file exists, else None.
fn read_state(p: &Path) -> Result<Option<Json>, Error> {
    if !p.exists() {
        return Ok(None);
    }
    let t = std::fs::read_to_string(p)?;
    pyjson::loads(&t).map(Some).map_err(|m| Error::Py(format!("JSONDecodeError: {m}")))
}

fn jfield<'a>(v: &'a Option<Json>, k: &str) -> Option<&'a Json> {
    match v {
        Some(Json::Object(o)) => o.iter().find(|(n, _)| n == k).map(|(_, x)| x),
        _ => None,
    }
}

fn truthy_opt(v: &Option<Json>) -> bool {
    v.as_ref().is_some_and(|x| x.truthy())
}

/// lexicon.LIBRARY.
pub(crate) fn lexicon_library() -> PathBuf {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    if cfg!(windows) {
        let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| home.join("AppData").join("Roaming"));
        base.join("lexicon").join("main.db")
    } else {
        home.join("Library/Application Support/lexicon/main.db")
    }
}

/// library.APPS.get(app, "Traktor").
fn app_label(app: Option<&Json>) -> &'static str {
    match app {
        Some(Json::Str(a)) if a == "rekordbox" => "Rekordbox",
        _ => "Traktor",
    }
}

/// tempo.status().
pub(super) fn tempo_status_json() -> J {
    let home = host::home();
    let mut out = vec![("loaded_in_traktor".into(), Json::Str(state_line(&home.join(tk::TEMPO_STATE))?)),
                       ("loaded_in_lexicon".into(), Json::Str(state_line(&home.join(LEXICON_STATE))?))];
    // HOME.glob("at-*"): nothing where the data folder isn't there yet (a fresh install's first page load)
    let names: Vec<String> = at_dirs()?.into_iter().map(|(n, _)| n).collect();
    let mut views = vec![];
    for n in names {
        let d = home.join(&n);
        let db = d.join("collection.db");
        let rest = &n[3..];
        let num = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let ok = match rest.split_once('.') { Some((a, b)) => num(a) && num(b), None => num(rest) };
        if !db.exists() || !ok {
            continue;
        }
        let r = Con::open(&db).map_err(sql)?.query("SELECT COUNT(*) FROM tracks", &[]).map_err(sql)?;
        let Some(Value::Int(c)) = r.first().and_then(|r| r.first()).cloned() else { return bad_value() };
        views.push((n.clone(), Json::Object(vec![("tracks".into(), Json::Int(c)), ("folder".into(), Json::Str(d.display().to_string()))])));
    }
    out.push(("views".into(), Json::Object(views)));
    Ok(Json::Object(out))
}

/// The at-* folders of HOME, sorted as sorted(HOME.glob("at-*")).
fn at_dirs() -> Result<Vec<(String, PathBuf)>, Error> {
    let home = host::home();
    let Ok(rd) = std::fs::read_dir(&home) else { return Ok(vec![]) };
    let mut v: Vec<(String, PathBuf)> = rd.filter_map(|e| e.ok()).filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("at-")).map(|n| (n.clone(), home.join(&n))).collect();
    v.sort();
    Ok(v)
}

// ---- /api/libraries, /api/lexicon/missing -------------------------------------------------------------------------

/// web.libraries().
pub fn libraries(_: &Ctx, _: &Query) -> J {
    let mut libs = vec![obj(vec![("id", s("native")), ("label", s("Normal (each track at its own tempo)")), ("bpm", Json::Null)])];
    for (name, d) in at_dirs()? {
        let Ok(bpm) = py_float(&name[3..]) else { continue };
        if !view_there(bpm) || view_home(bpm) != d {
            continue; // "at-145.0" isn't the folder the 145 view is read from
        }
        libs.push(obj(vec![("id", s(name.clone())), ("label", s(format!("{} BPM tempo view", tt::fmt_g(bpm)))),
                           ("bpm", Json::Float(bpm))]));
    }
    let home = host::home();
    let st = read_state(&home.join(tk::TEMPO_STATE))?;
    let lx = read_state(&home.join(LEXICON_STATE))?;
    let status = tempo_status_json()?;
    let app = tk::app()?;
    Ok(obj(vec![
        ("libraries", Json::List(libs)),
        ("loaded_view", if truthy_opt(&st) { jfield(&st, "bpm").cloned().unwrap_or(Json::Null) } else { Json::Null }),
        ("status", status),
        ("lexicon", Json::Bool(lx.is_some() || lexicon_library().exists())),
        ("lexicon_view", if truthy_opt(&lx) { jfield(&lx, "bpm").cloned().unwrap_or(Json::Null) } else { Json::Null }),
        ("loaded_app", if truthy_opt(&st) { s(app_label(jfield(&st, "app"))) } else { Json::Null }),
        ("home", s(home.display().to_string())),
        ("colours", Json::List(COLOR_NAMES.iter().map(|c| s(*c)).collect())),
        ("app", s(app.clone())),
        ("app_name", s(if app == "rekordbox" { "Rekordbox" } else { "Traktor" })),
        ("mode", s(super::webjobs::page_mode()?)),
        ("views", Json::List(super::webjobs::views()?)),
    ]))
}

/// The header's file-times warning: Traktor tracks whose file a sync tool (Syncthing) touched since Traktor read it,
/// so a deck load re-reads its tags and brings back the file's genre and comment; and, with a tempo view loaded,
/// tracks that already lost the view's values that way. What `traktor --restamp` would fix (its preview, no write).
/// `why`: how many of `moved` by reason, `tracks`: the first 30 ({name, why}; `tt::RestampPass::stamped_tracks`).
pub fn restamp_status(_: &Ctx, _: &Query) -> J {
    let none = || Ok(obj(vec![("moved", Json::Int(0)), ("view_back", Json::Int(0))]));
    if tk::app()? != "traktor" {
        return none();
    }
    let Ok(path) = tk::find_collection(None) else { return none() };
    // each file whose date isn't Traktor's is opened for its tags. On a slow disk that takes minutes, and every load of
    // the page asked again while the last one still ran: one at a time, and its answer kept while nothing changed
    type Last = Option<((Option<u64>, String), Json)>;
    static LAST: Mutex<Last> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let text = library::traktor::read_text(&path)?;
    let _seen = look_at(collection_paths(&text), &mut |_, _, _| {});
    let state = std::fs::read(host::home().join(tk::TEMPO_STATE)).unwrap_or_default();
    let now = (library::ondisk::kept_version(), super::grids::sha1(&format!("{}|{}|{text}", path.display(), String::from_utf8_lossy(&state))));
    if let Some((_, v)) = last.as_ref().filter(|(k, _)| now.0.is_some() && *k == now) {
        return Ok(v.clone());
    }
    let p = super::restamp_text(&path, &text)?;
    let view = tk::tempo_view_in(&path)?.and_then(|st| jget(&st, "bpm").cloned()).unwrap_or(Json::Null);
    let count = |why: &str| Json::Int(p.stamped_tracks.iter().filter(|t| t.1 == why).count() as i64);
    let tracks = p.stamped_tracks.iter().take(30)
        .map(|(name, why)| obj(vec![("name", Json::Str(name.clone())), ("why", Json::Str((*why).into()))])).collect();
    let out = obj(vec![("moved", Json::Int(p.stamped)), ("view_back", Json::Int(p.view_back.len() as i64)),
                ("why", obj(vec![("file", count("file")), ("traktor", count("traktor")), ("none", count("none"))])),
                ("tracks", Json::List(tracks)),
                ("examples", Json::List(p.view_back.iter().take(3).cloned().map(Json::Str).collect())), ("view", view)]);
    *last = Some((now, out.clone()));
    Ok(out)
}

/// web.lexicon_missing().
pub fn lexicon_missing(_: &Ctx, _: &Query) -> J {
    if tk::app()? != "traktor" || !lexicon_library().exists() {
        return Ok(obj(vec![("missing", Json::List(vec![])), ("count", Json::Int(0))]));
    }
    let _seen = look_at_tracks();
    let r = (|| -> Result<(Vec<String>, usize), Error> {
        let mut rec: Vec<String> = library::find::recording_dirs(&tk::settings(), None,
            &["Browser.Dir.Recordings".into(), "Browser.Dir.Loops".into()])?.into_iter().map(|d| sep_end(&d)).collect();
        rec.extend(rbsync::own()?.all().iter().map(|d| sep_end(d))); // Rekordbox's own files too, as the scan
        let mut exts: Vec<String> = crate::media::AUDIO_EXTS.iter().map(|s| s.to_string()).collect();
        exts.sort();
        let (files, _) = library::traktor::collection_tracks(&tk::find_collection(None)?, &exts)?;
        let mut files: Vec<String> = files.iter().map(|f| library::pathpy::path_str(f, WIN)).collect::<Result<_, _>>()?;
        library::collection::sort_paths(&mut files, WIN)?;
        let own = tk::recording_files(None);
        let files: Vec<String> = files.into_iter().filter(|f| !rec.iter().any(|d| f.starts_with(d.as_str())) && !own.contains(f)).collect();
        let known = lexicon_known(&lexicon_library())?;
        let miss: Vec<String> = files.into_iter().filter(|f| !known.contains(&library::text::nfc(f))).collect();
        Ok((miss.iter().take(5).map(|m| library::pathpy::basename(m, WIN).to_string()).collect(), miss.len()))
    })();
    match r {
        Ok((miss, n)) => {
            let lx = read_state(&host::home().join(LEXICON_STATE))?;
            let view = if truthy_opt(&lx) { jfield(&lx, "bpm").cloned().unwrap_or(Json::Null) } else { Json::Null };
            Ok(obj(vec![("missing", Json::List(miss.into_iter().map(s).collect())), ("count", Json::Int(n as i64)),
                        ("lexicon_view", view)]))
        }
        Err(e) if system_exit(&e).is_some() || matches!(e, Error::Io(_) | Error::Raised(_)) =>
            Ok(obj(vec![("missing", Json::List(vec![])), ("count", Json::Int(0))])),
        Err(e) => Err(e),
    }
}

/// os.path.join(d, ""): the folder with one separator at its end (none after a bare Windows drive).
fn sep_end(d: &str) -> String {
    library::pathpy::os_join(d, &[""], WIN)
}

/// lexicon.known_paths(db): every file Lexicon's library holds, as our databases write paths (read-only).
fn lexicon_known(db: &Path) -> Result<std::collections::HashSet<String>, Error> {
    let c = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|e| Error::Raised(e.into()))?;
    let mut con = Con(c);
    let mut out = std::collections::HashSet::new();
    for r in con.query("SELECT location FROM Track", &[]).map_err(sql)? {
        let loc = match &r[0] { Value::Text(t) => Some(t.as_str()), Value::Null => None, _ => return bad_value() };
        out.extend(library::lexicon::paths(loc));
    }
    Ok(out)
}

// ---- /api/stats, /api/suggest, /api/hype ---------------------------------------------------------------------------

/// The tracks with no colour in the DJ app and one suggested here: none picked yet, and their colour not held. The page's
/// `colour:suggested` (query.js).
fn uncoloured() -> Result<Vec<String>, Error> {
    let read = || -> Result<Vec<String>, Error> {
        let mut con = Con::open(&db_path()).map_err(sql)?;
        let rows = con.query("SELECT path FROM tracks WHERE type = 'track' AND color IS NOT NULL AND traktor_color IS NULL", &[]).map_err(sql)?;
        Ok(rows.into_iter().filter_map(|mut r| match r.swap_remove(0) { Value::Text(p) => Some(p), _ => None }).collect())
    };
    if read()?.is_empty() {
        return Ok(vec![]);
    }
    if let Err(e) = colour_sync() { // some may have one by now
        host::log(&format!("Colours not read for the count: {}", err_text(&e)));
    }
    let mut hc = hold_db()?;
    let mut not: std::collections::HashSet<String> = colledit::held(&mut hc, "colour")?.into_iter()
        .filter_map(|v| match v { Value::Text(p) => Some(p), _ => None }).collect();
    hc.commit().map_err(sql)?;
    not.extend(colors::picks()?.into_iter().map(|x| x.0));
    Ok(read()?.into_iter().filter(|p| !not.contains(p)).collect())
}

/// web.colour_sync(): colors.sync_traktor_colours(), named for the page.
pub(super) fn colour_sync() -> Result<(), Error> {
    let name = if tk::app()? == "rekordbox" { "Rekordbox" } else { "Traktor" };
    let _d = Doing::new(&format!("Reading your colours from {name}"));
    colors::sync_traktor_colours(None)
}

/// tempo.view_colours(con): your colour per track moved by the view's shift (a held colour stays yours).
fn view_colours(view: &mut Con) -> Result<HashMap<String, String>, Error> {
    let mut native = db()?;
    let mut yours: HashMap<String, String> = HashMap::new();
    for r in native.query("SELECT path, traktor_color FROM tracks WHERE traktor_color IS NOT NULL", &[]).map_err(sql)? {
        if let (Value::Text(p), Value::Text(c)) = (&r[0], &r[1]) {
            yours.insert(p.clone(), c.clone());
        }
    }
    let mut hc = hold_db()?; // collection.held("colour"): the normal library's table, made if not there yet
    let held: std::collections::HashSet<String> = colledit::held(&mut hc, "colour")?.into_iter()
        .filter_map(|v| if let Value::Text(p) = v { Some(p) } else { None }).collect();
    hc.commit().map_err(sql)?;
    drop(native);
    let mut out = HashMap::new();
    for r in view.query("SELECT path, color_position, native_color_position FROM tracks", &[]).map_err(sql)? {
        let Value::Text(p) = &r[0] else { continue };
        let Some(y) = yours.get(p) else { continue };
        let at = if held.contains(p) { None } else {
            tt::shifted_colour(tt::colour_index(Some(y)), vnum(&r[1])?, vnum(&r[2])?).map_err(Error::Py)?
        };
        out.insert(p.clone(), match at { Some(i) if i >= 1 => COLOR_NAMES[(i - 1) as usize].to_string(), _ => y.clone() });
    }
    Ok(out)
}

/// web.stats(lib).
pub fn stats(_: &Ctx, q: &Query) -> J {
    let lib = q_lib(q);
    colour_sync()?;
    let _l = lib_lock();
    let mut con = lib_con(&lib)?;
    let mut out = colledit::summary(&mut con, &colors())?;
    let keys = colledit::camelot_counts(&mut con)?;
    if let Json::Object(o) = &mut out {
        tk::put(o, "camelot_keys", keys); // every key, for the Overview's fold
    }
    if is_view(&lib) {
        let vc = view_colours(&mut con)?;
        let mut n: HashMap<String, i64> = HashMap::new();
        for r in con.query("SELECT path, color FROM tracks", &[]).map_err(sql)? {
            let c = match (&r[0], &r[1]) {
                (Value::Text(p), c) => vc.get(p).cloned().or_else(|| if let Value::Text(c) = c { Some(c.clone()) } else { None }),
                _ => None,
            };
            if let Some(c) = c {
                *n.entry(c).or_default() += 1;
            }
        }
        let cols = Json::Object(COLOR_NAMES.iter().filter(|c| n.get(**c).copied().unwrap_or(0) > 0)
            .map(|c| (c.to_string(), Json::Int(n[*c]))).collect());
        if let Json::Object(o) = &mut out {
            tk::put(o, "colours", cols);
        }
    }
    let found = findings::all(&lib, &mut con)?;
    if let Json::Object(o) = &mut out {
        tk::put(o, "findings", Json::List(found));
    }
    Ok(out)
}

/// web.suggest(lib, path, tolerance, same_genre, limit); key (list just that one) and keys=1 (count every key) for the panel's wheel.
pub fn suggest(_: &Ctx, q: &Query) -> J {
    let lib = q_lib(q);
    let path = q.need("path")?.to_string();
    let tol = q.num("tolerance", Some(4.0))?.unwrap_or(4.0);
    let same = q.get("same_genre").unwrap_or("1") == "1";
    let limit = py_int(q.num("limit", Some(30.0))?.unwrap_or(30.0))?;
    let _l = lib_lock();
    let mut con = lib_con(&lib)?;
    colledit::mix_wheel(&mut con, &path, tol, same, limit, &colors(), q.get("key"), q.get("keys") == Some("1"))
}

/// web.hype(lib, **filters): hype.find(rescore=False, colours=the library's own).
pub fn hype(_: &Ctx, q: &Query) -> J {
    let lib = q_lib(q);
    let a = HypeArgs {
        nml: None,
        least: q.get("least") == Some("1"),
        colour: q.get("colour").filter(|c| !c.is_empty()).map(String::from),
        bpm: q.num("bpm", None)?,
        tol: q.num("tolerance", Some(4.0))?.unwrap_or(4.0),
        key: q.get("key").filter(|c| !c.is_empty()).map(String::from),
        gems: q.get("gems") == Some("1"),
        limit: match q.num("limit", None)? { Some(n) => py_int(n)?, None => i64::MAX }, // the page: every track
    };
    let _l = lib_lock();
    let mut con = lib_con(&lib)?;
    let colours = if is_view(&lib) { view_colours(&mut con)? } else {
        let mut m = HashMap::new();
        for r in con.query("SELECT path, traktor_color FROM tracks WHERE traktor_color IS NOT NULL", &[]).map_err(sql)? {
            if let (Value::Text(p), Value::Text(c)) = (&r[0], &r[1]) {
                m.insert(p.clone(), c.clone());
            }
        }
        m
    };
    hype_find_with(&mut con, &a, false, Some(&colours))
}

// ---- colours -----------------------------------------------------------------------------------------------------

/// The colour bodies' own checks before they run (colors(): no database: Python's).
fn colour_checks() -> Result<(), Error> {
    if !db_path().exists() {
        return bad_value();
    }
    Ok(())
}

/// web.colour_review(limit).
pub fn colour_review(_: &Ctx, q: &Query) -> J {
    let limit = py_int(q.num("limit", Some(200.0))?.unwrap_or(200.0))?;
    let _seen = look_at_tracks(); // before the lock, as `colour_explain`
    let _l = lib_lock();
    colour_checks()?;
    let b = colors::review_bundle()?;
    let mut out = colors::review(&b, colors::ReviewOpts { apply: false, dry: false, min_gap: 2.5, min_conf: 0.75, nml: None, ask: false,
                                                          only: None, planned: false, limit })?;
    add_names(&mut out, "tracks")?;
    // which tracks have a colour picked on the Tracks tab (most aren't in the review's list)
    let picks = colors::picks()?;
    if let Json::Object(o) = &mut out && !picks.is_empty() {
        o.push(("picked_paths".into(), Json::List(picks.into_iter().map(|x| s(x.0)).collect())));
    }
    Ok(out)
}

/// The Colours tab's lists name each track by its file; the page shows title and artist as Tracks does
/// (docs/UX.md L4): `artist`/`title` from collection.db, an empty one filled from the DJ app as `tracks` fills it
/// (`dj_meta`, `names::usable`). Rows without a name get neither field, and the page falls back to the file.
pub(super) fn add_names(out: &mut Json, key: &str) -> Result<(), Error> {
    let Json::Object(o) = out else { return Ok(()) };
    let Some((_, Json::List(rows))) = o.iter_mut().find(|(k, _)| k == key) else { return Ok(()) };
    if rows.is_empty() {
        return Ok(());
    }
    let text = |v: &Value| match v { Value::Text(t) if !t.trim().is_empty() => Some(t.clone()), _ => None };
    let mut names: HashMap<String, [Option<String>; 2]> = HashMap::new();
    for r in db()?.query("SELECT path, artist, title FROM tracks", &[]).map_err(sql)? {
        if let Value::Text(p) = &r[0] {
            names.insert(p.clone(), [text(&r[1]), text(&r[2])]);
        }
    }
    let mut meta = None; // read only when a name is missing
    for row in rows.iter_mut() {
        let Json::Object(t) = row else { continue };
        let Some(p) = t.iter().find_map(|(k, v)| match v { Json::Str(p) if k == "path" => Some(p.clone()), _ => None }) else { continue };
        let [mut artist, mut title] = names.remove(&p).unwrap_or_default();
        if artist.is_none() || title.is_none() {
            if meta.is_none() {
                meta = Some(dj_meta()?);
            }
            if let Some(dj) = meta.as_ref().and_then(|m| m.get(&p)) {
                let field = |k: &str| match jkey(dj, k) { Some(Json::Str(x)) => Some(x.as_str()), _ => None };
                for (k, v) in library::names::usable(&p, &[("artist", field("artist")), ("title", field("title"))])? {
                    match k {
                        "artist" if artist.is_none() => artist = Some(v),
                        "title" if title.is_none() => title = Some(v),
                        _ => {}
                    }
                }
            }
        }
        for (k, v) in [("artist", artist), ("title", title)] {
            if let Some(v) = v {
                tk::put(t, k, s(v));
            }
        }
    }
    Ok(())
}

/// web.colour_explain(): colors.explain(extract=False).
pub fn colour_explain(_: &Ctx, _: &Query) -> J {
    let _seen = look_at_tracks(); // before the lock: each coloured track's cache key needs its size and date
    let _l = lib_lock();
    colour_checks()?;
    colors::explain_json(None)
}

/// web.colour_kept().
pub fn colour_kept(_: &Ctx, _: &Query) -> J {
    let _l = lib_lock();
    colour_checks()?;
    let mut out = colors::kept(None, None, None)?;
    add_names(&mut out, "always_kept")?;
    Ok(out)
}

// ---- /api/tempo/report -------------------------------------------------------------------------------------------

/// web.tempo_report(bpm, limit).
pub fn tempo_report(_: &Ctx, q: &Query) -> J {
    let bpm = q.num("bpm", Some(145.0))?.unwrap_or(145.0);
    let limit = py_int(q.num("limit", Some(25.0))?.unwrap_or(25.0))?;
    if !view_there(bpm) {
        return no_tempo_view(bpm);
    }
    let _l = lib_lock();
    let mut con = view_db(bpm)?;
    let rows = joined_rows(&mut con)?;
    let c = tt::compare(bpm, &rows).map_err(Error::Unsupported)?;
    let Some(r) = tt::report(&c, limit.max(0) as usize).map_err(Error::Unsupported)? else { return no_view(&tt::fmt_g(bpm)) };
    let mut out = report_json(&Json::Float(bpm), &r);
    let in_view = con.query("SELECT path FROM tracks", &[]).map_err(sql)?.into_iter()
        .filter_map(|r| if let Value::Text(p) = &r[0] { Some(p.clone()) } else { None }).collect();
    if let Json::Object(o) = &mut out {
        o.push(("view_missing".into(), Json::Int(not_in_view(&in_view)?)));
    }
    Ok(out)
}

// ---- saved files and recordings ----------------------------------------------------------------------------------

/// os.stat's st_mtime as Python's float.
fn mtime(m: &std::fs::Metadata) -> f64 {
    library::pathpy::st_mtime(m).unwrap_or(0.0)
}

/// web._json_in(path): the JSON object in a saved run output.
pub(super) fn json_in(p: &Path) -> Result<Option<Json>, Error> {
    let text = String::from_utf8_lossy(&std::fs::read(p)?).into_owned();
    let Some(i) = text.find('{') else { return Ok(None) };
    Ok(pyjson::raw_decode(&text[i..]).ok())
}

/// Path(x).name on this system.
pub(super) fn path_name(x: &str) -> &str {
    library::write::path_name(x)
}

/// Path(x).stem.
pub(super) fn path_stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

pub(super) fn path_suffix(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i..].to_string(),
        _ => String::new(),
    }
}

/// sorted(d.glob("*")): the folder's entries (hidden ones too), sorted by path.
fn entries(d: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(d) else { return vec![] };
    let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    v.sort();
    v
}

/// web.saved_files(dirs).
/// `strips`: the library's tracks (`Played`), for each mix's strip (docs/UX.md A8), and its tracks for the page's search;
/// None leaves both out.
fn saved_files(dirs: &[PathBuf], strips: Option<&Played>) -> Result<Vec<Json>, Error> {
    let mut out: Vec<(f64, Json)> = vec![];
    let (kept, folders) = (mixcopies::Kept::read(), std::cell::LazyCell::new(|| recording_folders().unwrap_or_default()));
    for (n, d) in dirs.iter().enumerate() {
        for f in entries(d) {
            let name = f.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            let suf = path_suffix(&name).to_lowercase();
            if !(suf == ".json" || suf == ".txt") || !f.is_file() {
                continue;
            }
            let Some(Json::Object(data)) = json_in(&f)? else { continue };
            let get = |k: &str| data.iter().find(|(n, _)| n == k).map(|(_, v)| v);
            let kind = if get("type") == Some(&s("dj_mix")) { "mix" }
                else if get("bpm").is_some() && get("dj_genre").is_some() { "track" }
                else if get("cue_points_cross_validated").is_some() { "cue model" } else if get("trained_on").is_some() { "colour model" } else { "other" };
            let m = mtime(&std::fs::metadata(&f)?);
            let rec = match get("file") {
                Some(v) if v.truthy() => match v {
                    Json::Str(x) => s(path_name(x)),
                    _ => return Err(Error::Py("TypeError: expected str, bytes or os.PathLike object".into())),
                },
                _ => Json::Null,
            };
            let mut row = vec![("id", s(format!("{n}/{name}"))), ("name", s(name.clone())), ("folder", s(d.display().to_string())),
                               ("kind", s(kind)), ("modified", Json::Float(m)), ("duration", get("duration").cloned().unwrap_or(Json::Null)),
                               ("recording", rec)];
            if kind == "mix" {
                // true: measured (peaks.rs); false: it can be; "gone": its recording isn't there
                let file = match get("file") { Some(Json::Str(p)) => p.as_str(), _ => "" };
                let there = || !file.is_empty() && mixcopies::recording_at(file, &folders).is_some();
                row.push(("peak", if peaks::has(get("peak")) { Json::Bool(true) } else if there() { Json::Bool(false) } else { s("gone") }));
                // its transcoded files not measured yet
                row.push(("unmeasured", Json::Int(if file.is_empty() || strips.is_none() { 0 } else { mixcopies::unmeasured(file, &kept, &folders) as i64 })));
                // why it has no tracklist, for the list's line under the strip (mixes.js skippedText)
                if get("tracklist_skipped").is_some_and(|v| v.truthy()) {
                    for k in ["tracklist_skipped", "tracklist_skipped_kind", "recording_start"] {
                        if let Some(v) = get(k) {
                            row.push((k, v.clone()));
                        }
                    }
                }
            }
            if kind == "mix"
                && let Some(lib) = strips
            {
                if let Some(x) = mix_strip(get("timeline"), get("tracklist"), lib) {
                    row.push(("strip", x));
                }
                if let Some(x) = mix_tracks(get("tracklist")) {
                    row.push(("tracks", x));
                }
            }
            out.push((m, obj(row)));
        }
    }
    out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    Ok(out.into_iter().map(|x| x.1).collect())
}

/// /api/saved.
pub fn saved(c: &Ctx, _: &Query) -> J {
    Ok(obj(vec![("files", Json::List(saved_files(&c.dirs, Some(&strips_library()?))?)),
                ("folders", Json::List(c.dirs.iter().map(|d| s(d.display().to_string())).collect()))]))
}

/// web._saved_path(dirs, ident).
pub(super) fn saved_path(dirs: &[PathBuf], ident: &str) -> Result<PathBuf, Error> {
    let unknown = || Error::Py("ValueError: unknown file".into());
    let (i, name) = ident.split_once('/').unwrap_or((ident, ""));
    if i.is_empty() || !i.bytes().all(|b| b.is_ascii_digit()) {
        return Err(unknown());
    }
    let i: usize = i.parse().map_err(|_| unknown())?;
    if i >= dirs.len() || path_name(name) != name || name.contains('\\') || name.starts_with('.') {
        return Err(unknown());
    }
    let f = dirs[i].join(name);
    if !f.is_file() {
        return Err(unknown());
    }
    Ok(f)
}

/// The normal library's tracks as a mix's tracklist finds them: by path, else artist + title (lower-cased).
#[derive(Default)]
struct Played {
    rows: Vec<Vec<Value>>,
    by_path: HashMap<String, usize>,
    by_name: HashMap<(String, String), usize>,
}

impl Played {
    fn read() -> Result<Played, Error> {
        let db = db_path();
        let mut p = Played::default();
        if !db.exists() {
            return Ok(p);
        }
        let mut con = Con::open(&db).map_err(sql)?;
        p.rows = con.query("SELECT path, lower(coalesce(artist, '')), lower(coalesce(title, '')), hype, traktor_color, color FROM tracks", &[]).map_err(sql)?;
        for (i, r) in p.rows.iter().enumerate() {
            p.by_path.insert(Self::text(&r[0]), i);
            p.by_name.insert((Self::text(&r[1]), Self::text(&r[2])), i);
        }
        Ok(p)
    }

    fn text(v: &Value) -> String {
        if let Value::Text(t) = v { t.clone() } else { String::new() }
    }

    /// A tracklist entry's (hype, colour, guessed); None: not in the library, or with neither hype nor a colour.
    fn find(&self, t: &Json) -> Option<(Json, Json, bool)> {
        let g = |k: &str| match jkey(t, k) { Some(Json::Str(x)) => x.clone(), _ => String::new() };
        let hit = self.by_path.get(&g("path")).or_else(|| self.by_name.get(&(py_lower(&g("artist")), py_lower(&g("title")))));
        let r = &self.rows[*hit?];
        let set = |v: &Value| *v != Value::Null && !Self::text(v).is_empty();
        let yours = set(&r[4]);
        (r[3] != Value::Null || yours || set(&r[5]))
            .then(|| (value_json(&r[3]), if yours { value_json(&r[4]) } else { value_json(&r[5]) }, !yours))
    }
}

/// The library for the mixes' strips, with your colours as they are in the DJ app now. The list opens without them
/// when they can't be read (e.g. the app is saving its library).
fn strips_library() -> Result<Played, Error> {
    mix_colours();
    Played::read()
}

fn mix_colours() {
    if db_path().exists()
        && let Err(e) = colour_sync()
    {
        host::log(&format!("The mixes use the colours read last: {}", err_text(&e)));
    }
}

/// A saved mix's strip in the Mixes list (docs/UX.md A8): {at: each segment's start in seconds, end, hype, colour}, or
/// {at, end, lufs} when nothing of what was played has a hype. `hype`: the tracks' mean, by time; `colour`: that of the
/// track there longest, 1 (Red) to 7 (Magenta), below 0 for the model's guess, 0 for none. As the page's segmentPlays
/// (mixes.js) works them out for the timeline. None: no timeline, or one that can't be read.
fn mix_strip(timeline: Option<&Json>, tracklist: Option<&Json>, lib: &Played) -> Option<Json> {
    let secs = |v: &Json, k: &str| library::mixtools::secs(jkey(v, k)?).ok().filter(|x| x.is_finite());
    let Some(Json::List(tl)) = timeline else { return None };
    let segs = tl.iter().map(|g| Some((secs(g, "start")?, secs(g, "end")?))).collect::<Option<Vec<_>>>()?;
    let end = segs.last()?.1;
    let tracks = match tracklist.and_then(|t| jkey(t, "tracks")) { Some(Json::List(t)) => t.as_slice(), _ => &[] };
    let lag = tracklist.and_then(|t| jkey(t, "keylock")).and_then(|k| jkey(k, "blend_lag_seconds")).and_then(jnum).unwrap_or(0.0);
    let starts = tracks.iter().map(|t| Some(secs(t, "start")? + lag)).collect::<Option<Vec<_>>>()?;
    let spans: Vec<_> = tracks.iter().enumerate()
        .filter_map(|(i, t)| Some((starts[i], starts.get(i + 1).copied().unwrap_or(f64::INFINITY), lib.find(t)?))).collect();
    let round1 = |x: f64| Json::Float((x * 10.0).round() / 10.0);
    let (mut hype, mut colour) = (vec![], vec![]);
    for (a, b) in &segs {
        let (mut w, mut sum, mut longest) = (0.0, 0.0, (0.0, 0));
        for (x, y, (h, c, guessed)) in &spans {
            let o = b.min(*y) - a.max(*x);
            if o <= 0.0 {
                continue;
            }
            if let Some(h) = jnum(h) {
                w += o;
                sum += o * h;
            }
            if o > longest.0 {
                let n = match c { Json::Str(c) => COLOR_NAMES.iter().position(|n| n == c).map_or(0, |i| i as i64 + 1), _ => 0 };
                longest = (o, if *guessed { -n } else { n });
            }
        }
        hype.push(if w > 0.0 { round1(sum / w) } else { Json::Null });
        colour.push(Json::Int(longest.1));
    }
    let mut o = vec![("at", Json::List(segs.iter().map(|g| Json::Int(g.0 as i64)).collect())), ("end", Json::Int(end as i64))];
    if hype.iter().any(|h| *h != Json::Null) {
        o.push(("hype", Json::List(hype)));
        o.push(("colour", Json::List(colour)));
    } else {
        o.push(("lufs", Json::List(tl.iter().map(|g| jkey(g, "lufs").and_then(jnum).map_or(Json::Null, round1)).collect())));
    }
    Some(obj(o))
}

/// A saved mix's tracks, for the page's search (js/mixfind.js): [{n, start, title, artist}], a track without a title by
/// its file's name. None: no tracklist check.
fn mix_tracks(tracklist: Option<&Json>) -> Option<Json> {
    let Some(Json::List(ts)) = jkey(tracklist?, "tracks") else { return None };
    let text = |t: &Json, k: &str| match jkey(t, k) { Some(Json::Str(x)) if !x.is_empty() => Some(x.clone()), _ => None };
    Some(Json::List(ts.iter().filter_map(|t| {
        let title = text(t, "title").or_else(|| text(t, "path").map(|p| path_name(&p).to_string()))?;
        Some(obj(vec![("n", jkey(t, "n")?.clone()), ("start", s(text(t, "start")?)), ("title", s(title)),
                      ("artist", text(t, "artist").map_or(Json::Null, s))]))
    }).collect()))
}

/// web.played_tracks(tracks): {track number: {hype, colour, guessed}} from the normal library; a track with none of
/// hype or a colour is left out.
fn played_tracks(tracks: &Json) -> J {
    let lib = Played::read()?;
    let Json::List(ts) = tracks else { return bad_value() };
    let mut out: Vec<(String, Json)> = vec![];
    for t in ts {
        let Some((hype, colour, guessed)) = lib.find(t) else { continue };
        let n = match jkey(t, "n") { Some(Json::Int(n)) => n.to_string(), Some(Json::Str(n)) => n.clone(), _ => return bad_value() };
        tk::put(&mut out, &n, obj(vec![("hype", hype), ("colour", colour), ("guessed", Json::Bool(guessed))]));
    }
    Ok(Json::Object(out))
}

/// web.saved_file(dirs, ident).
pub fn saved_file(c: &Ctx, q: &Query) -> J {
    let f = saved_path(&c.dirs, q.need("id")?)?;
    let mut data = json_in(&f)?.unwrap_or(Json::Null);
    if let Json::Object(o) = &mut data
        && o.iter().any(|(k, v)| k == "type" && *v == s("dj_mix"))
    {
        if !o.iter().any(|(k, _)| k == "analysed_at") {
            let m = std::fs::metadata(&f)?;
            o.push(("analysed_at".into(), s(gm_stamp(library::pathpy::mtime_parts(&m)?.0))));
        }
        let tracks = o.iter().find(|(k, _)| k == "tracklist").and_then(|(_, t)| match t {
            Json::Object(t) => t.iter().find(|(k, _)| k == "tracks").map(|(_, v)| v.clone()),
            _ => None,
        });
        if let Some(t) = tracks.filter(|t| t.truthy()) {
            mix_colours();
            let lib = played_tracks(&t)?;
            tk::put(o, "library", lib);
        }
        if let Some((_, Json::Str(f))) = o.iter().find(|(k, _)| k == "file") {
            let copies = mixcopies::for_page(f)?;
            tk::put(o, "copies", copies);
        }
    }
    Ok(data)
}

/// time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(t)).
fn gm_stamp(t: i64) -> String {
    let days = t.div_euclid(86400);
    let secs = t.rem_euclid(86400);
    // civil from days (Howard Hinnant's algorithm)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", secs / 3600, secs / 60 % 60, secs % 60)
}

/// web.mixreport.report(log_dirs) for /api/mixes-report.
pub fn mixes_report(c: &Ctx, _: &Query) -> J {
    let dirs: Vec<String> = c.dirs.iter().map(|d| d.to_string_lossy().into_owned()).collect();
    let db = db_path();
    let rows = if db.exists() {
        let mut con = Con::open(&db).map_err(sql)?;
        Some(con.query("SELECT path, lower(coalesce(artist, '')), lower(coalesce(title, '')), hype, traktor_color, \
                        color FROM tracks", &[]).map_err(sql)?)
    } else { None };
    let moods: Vec<String> = library::model_files::MOODS.iter().map(|s| s.to_string()).collect();
    let mut cb = |t: &Json| played(&rows, t);
    library::mixtools::report(&dirs, Some(&db.to_string_lossy()), &moods, &mut cb).map_err(un)
}

/// traktor.recording_dirs(settings=("Browser.Dir.Recordings",)).
pub(super) fn recording_folders() -> Result<Vec<String>, Error> {
    library::find::recording_dirs(&tk::settings(), None, &["Browser.Dir.Recordings".to_string()])
}

/// Path(d).rglob("*")'s files, in its order (each folder's entries, then its subfolders', links followed).
fn rglob(d: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    let ents: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    out.extend(ents.iter().cloned());
    if depth > 40 {
        return;
    }
    for e in ents {
        if e.is_dir() {
            rglob(&e, out, depth + 1);
        }
    }
}

/// Every file in the DJ app's Recordings folder.
pub(super) fn recording_files() -> Result<Vec<PathBuf>, Error> {
    let mut out = vec![];
    for d in recording_folders()? {
        rglob(Path::new(&d), &mut out, 0);
    }
    out.retain(|f| f.is_file());
    Ok(out)
}

const REC_FORMATS: [&str; 4] = [".wav", ".aiff", ".aif", ".flac"];

pub(super) fn mix_threshold() -> f64 {
    std::env::var("TRACK_ANALYZER_MIX_THRESHOLD").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(720.0)
}

/// (path, size, mtime) → length in seconds.
type Lengths = HashMap<(String, u64, u64), Option<f64>>;
static REC_LEN: Mutex<Option<Lengths>> = Mutex::new(None);

/// web.recordings(dirs). One per stem: the one analysed, else lossless first. Without the files transcoded from another
/// (mixcopies.rs), unless one was analysed itself.
pub fn recordings(c: &Ctx, _: &Query) -> J {
    let mut done: Vec<(String, Vec<Json>, String)> = vec![]; // stem, saved analyses, the newest one's file
    for f in saved_files(&c.dirs, None)? {
        let Json::Object(o) = &f else { continue };
        let get = |k: &str| o.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        if get("kind") == Some(&s("mix"))
            && let Some(Json::Str(r)) = get("recording")
            && !r.is_empty()
        {
            let stem = path_stem(path_name(r)).to_string();
            let id = get("id").cloned().unwrap_or(Json::Null);
            match done.iter_mut().find(|x| x.0 == stem) {
                Some(x) => x.1.push(id),
                None => done.push((stem, vec![id], r.clone())),
            }
        }
    }
    let folders = recording_folders()?;
    let rank = |f: &str| {
        let name = path_name(f);
        let suf = path_suffix(name).to_lowercase();
        // a FLAC made of an MP3 recording doesn't take its place
        (!done.iter().any(|x| x.2 == name), REC_FORMATS.iter().position(|x| *x == suf).unwrap_or(REC_FORMATS.len()))
    };
    let chosen = mixcopies::Kept::read().all_chosen();
    let mut best: Vec<(String, PathBuf)> = vec![];
    for d in &folders {
        let mut all = vec![];
        rglob(Path::new(d), &mut all, 0);
        for f in all {
            let name = f.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            let suf = path_suffix(&name).to_lowercase();
            if !crate::media::AUDIO_EXTS.contains(&suf.as_str()) || name.starts_with('.') || !f.is_file() {
                continue;
            }
            let stem = path_stem(&name).to_string();
            if chosen.iter().any(|c| mixcopies::same(c, &f)) && !done.iter().any(|x| x.2 == name) {
                continue;
            }
            let fs = f.to_string_lossy().into_owned();
            match best.iter_mut().find(|x| x.0 == stem) {
                Some(x) => {
                    if rank(&fs) < rank(&x.1.to_string_lossy()) {
                        x.1 = f;
                    }
                }
                None => best.push((stem, f)),
            }
        }
    }
    let stems: std::collections::HashSet<String> = best.iter().map(|x| x.0.clone()).chain(done.iter().map(|x| x.0.clone())).collect();
    let analysed = |stem: &str| done.iter().any(|x| x.0 == stem);
    best.retain(|(stem, _)| analysed(stem) || !stem.strip_suffix(mixcopies::ADDED).is_some_and(|of| stems.contains(of)));
    let mut out: Vec<(f64, Json)> = vec![];
    for (stem, f) in best {
        let m = std::fs::metadata(&f)?;
        let (mt, mn) = library::pathpy::mtime_parts(&m)?;
        let key = (f.to_string_lossy().into_owned(), m.len(), mn as u64 ^ (mt as u64) << 30);
        let secs = {
            let mut g = REC_LEN.lock().unwrap_or_else(|e| e.into_inner());
            let map = g.get_or_insert_with(HashMap::new);
            *map.entry(key).or_insert_with(|| tags::audio_length(&f))
        };
        if secs.is_some_and(|x| x <= mix_threshold()) {
            continue;
        }
        let mt = mtime(&m);
        let saved = done.iter().find(|x| x.0 == stem).map(|x| x.1.clone()).unwrap_or_default();
        out.push((mt, obj(vec![("path", s(f.display().to_string())),
                               ("name", s(f.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default())),
                               ("folder", s(f.parent().map(|p| p.display().to_string()).unwrap_or_default())),
                               ("modified", Json::Float(mt)), ("seconds", secs.map_or(Json::Null, Json::Float)),
                               ("saved", Json::List(saved))])));
    }
    out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    Ok(obj(vec![("folders", Json::List(folders.into_iter().map(s).collect())),
                ("recordings", Json::List(out.into_iter().map(|x| x.1).collect()))]))
}

/// str(x) of a JSON value.
pub(super) fn py_str(v: &Json) -> String {
    match v {
        Json::Str(x) => x.clone(),
        Json::Null => "None".into(),
        Json::Bool(b) => if *b { "True" } else { "False" }.into(),
        Json::Int(i) => i.to_string(),
        Json::Float(f) => pyjson::float_repr(*f),
        other => pyjson::dumps(other),
    }
}

/// int(x) of a JSON value.
pub(super) fn py_int_of(v: &Json) -> Result<i64, Error> {
    match v {
        Json::Int(i) => Ok(*i),
        Json::Bool(b) => Ok(*b as i64),
        Json::Float(f) => py_int(*f),
        Json::Str(x) => x.trim().parse::<i64>().map_err(|_| Error::Py(format!("ValueError: invalid literal for int() with base 10: {}", py_repr(x)))),
        Json::Null => Err(Error::Py("TypeError: int() argument must be a string, a bytes-like object or a real number, not 'NoneType'".into())),
        Json::List(_) => Err(Error::Py("TypeError: int() argument must be a string, a bytes-like object or a real number, not 'list'".into())),
        Json::Object(_) => Err(Error::Py("TypeError: int() argument must be a string, a bytes-like object or a real number, not 'dict'".into())),
    }
}

pub(super) fn body<'a>(b: &'a [(String, Json)], k: &str) -> Result<&'a Json, Error> {
    b.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v).ok_or_else(|| Error::Py(format!("KeyError: {}", py_repr(k))))
}

/// POST /api/recordings/find: web.find_recording(name, size).
pub fn find_recording(_: &Ctx, b: &[(String, Json)]) -> J {
    let name = py_str(body(b, "name")?);
    let size = py_int_of(body(b, "size")?)?;
    for d in recording_folders()? {
        let want = path_name(&name);
        if want.is_empty() {
            return Ok(obj(vec![("path", Json::Null)]));
        }
        let mut all = vec![];
        rglob(Path::new(&d), &mut all, 0);
        for f in all {
            if f.file_name().is_some_and(|n| n.to_string_lossy() == want) && f.is_file()
                && std::fs::metadata(&f).is_ok_and(|m| m.len() as i64 == size)
            {
                return Ok(obj(vec![("path", s(f.display().to_string()))]));
            }
        }
    }
    Ok(obj(vec![("path", Json::Null)]))
}

// ---- small ones --------------------------------------------------------------------------------------------------

/// /api/app-running: {"running": the chosen DJ app's running_state() is True}.
pub fn app_running(_: &Ctx, _: &Query) -> J {
    Ok(obj(vec![("running", Json::Bool(super::webwrite::running_now()?))]))
}

pub(super) const LOOPS_FOLDER: &str = "Track Analyzer loops";

/// web.FILE_MANAGER.
pub(crate) fn file_manager() -> &'static str {
    if cfg!(target_os = "macos") { "Finder" } else if cfg!(windows) { "Explorer" } else { "file manager" }
}

/// web.sample_folders().
pub fn sample_folders(_: &Ctx, _: &Query) -> J {
    let root = sample_root()?;
    let mut folders: Vec<String> = vec![];
    if root.is_dir() {
        for e in std::fs::read_dir(&root)?.filter_map(|e| e.ok()) {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() && !n.starts_with('.') {
                folders.push(n);
            }
        }
    }
    folders.push(LOOPS_FOLDER.into());
    folders.sort();
    folders.dedup();
    Ok(obj(vec![("root", s(root.display().to_string())), ("folders", Json::List(folders.into_iter().map(s).collect())),
                ("default", s(LOOPS_FOLDER)), ("file_manager", s(file_manager())), ("app", s(tk::app()?))]))
}

/// web.my_genres_preview(mode): mygenres.preview(mode).
pub fn genres_preview(_: &Ctx, q: &Query) -> J {
    let mode = q.get("mode").unwrap_or("both").to_string();
    if mode != "both" && mode != "mine" {
        return Err(Error::Py("ValueError: preview mode must be both or mine".into()));
    }
    let _l = lib_lock();
    let mut con = db()?;
    let hand: std::collections::HashSet<String> = edit_manual(&mut con)?.into_iter()
        .filter(|(_, f)| f.iter().any(|(k, _)| k == "genre")).map(|(p, _)| p).collect();
    library::scanloop::my_genres_preview(&mut con, &mode, 500, &hand)
}

// ---- still to come in 14-4a --------------------------------------------------------------------------------------

const TRACK_COLS: [&str; 47] = ["path", "artist", "title", "filename", "album", "folder", "type", "duration_sec", "bpm",
    "traktor_bpm", "key", "camelot", "cnn_key", "cnn_camelot", "traktor_camelot", "lufs", "loudness_range", "genre",
    "genre_score", "genre_2", "genre_2_score", "genre_3", "genre_3_score", "my_genre", "my_genre_confidence",
    "trained_genre", "trained_genre_confidence", "nearest_genre", "nearest_genre_confidence", "tag_genre", "styles",
    "traktor_color", "color", "color_position", "color_confidence", "mood_aggressive", "mood_happy", "mood_party",
    "mood_relaxed", "mood_sad", "instruments", "approachability", "hype", "audio_note", "error", "scanned_at",
    "source_bpm"];

type Row = Vec<(String, Json)>;

fn rget<'a>(r: &'a Row, k: &str) -> Option<&'a Json> {
    r.iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

/// r.get(k), None and missing alike.
fn rtext(r: &Row, k: &str) -> Option<String> {
    match rget(r, k) {
        Some(Json::Str(x)) => Some(x.clone()),
        _ => None,
    }
}

fn rnum(r: &Row, k: &str) -> Option<f64> {
    match rget(r, k) {
        Some(Json::Float(x)) => Some(*x),
        Some(Json::Int(i)) => Some(*i as f64),
        _ => None,
    }
}

/// `a or b` of two row values.
fn or_json(a: Option<&Json>, b: Option<&Json>) -> Json {
    match a {
        Some(x) if x.truthy() => x.clone(),
        _ => b.cloned().unwrap_or(Json::Null),
    }
}

/// colors.unbiased_positions(): {path: cross-validated position} per the switch.
fn unbiased_positions(bs: &colors::Bundles) -> Result<HashMap<String, f64>, Error> {
    let Some(own) = bs.own.as_ref() else { return Ok(HashMap::new()) };
    let cv = match own.get("cv").map(bundle::plain).transpose()? { Some(c) if c.truthy() => c, _ => return Ok(HashMap::new()) };
    if own.truthy("starter") || bs.mode == "starter" {
        return Ok(HashMap::new());
    }
    let nums = |j: Option<&Json>| -> Option<Vec<Option<f64>>> {
        match j {
            Some(Json::List(l)) => Some(l.iter().map(|x| match x { Json::Float(f) => Some(*f), Json::Int(i) => Some(*i as f64), _ => None }).collect()),
            _ => None,
        }
    };
    let Some(pos) = nums(jkey(&cv, "position")) else { return bad_value() };
    let mut pos: Vec<f64> = pos.into_iter().map(|x| x.unwrap_or(f64::NAN)).collect();
    if bs.mode == "both" {
        let sw = own.get("switch").map(bundle::plain).transpose()?;
        let sp = sw.as_ref().and_then(|s| nums(jkey(s, "starter_position")));
        let Some(sp) = sp.filter(|v| !v.is_empty() && v.len() == pos.len()) else { return Ok(HashMap::new()) };
        let w = bundle::switch_weight(&own.b)?;
        pos = pos.iter().zip(&sp).map(|(p, s)| match s { Some(s) => w * p + (1.0 - w) * s, None => *p }).collect();
    }
    match jkey(&cv, "paths") {
        Some(Json::List(ps)) if !ps.is_empty() => Ok(ps.iter().zip(pos).filter_map(|(p, x)| match p { Json::Str(p) => Some((p.clone(), x)), _ => None }).collect()),
        _ => {
            // bundles from before the paths were stored: the labels are in training order, unless a track was
            // dropped on the way
            let labels = match own.get("labels").map(bundle::plain).transpose()? {
                Some(Json::Object(o)) => o,
                Some(l) if !l.truthy() => vec![],
                None => vec![],
                Some(_) => return bad_value(),
            };
            if labels.len() != pos.len() {
                return Ok(HashMap::new());
            }
            let truth = match jkey(&cv, "truth") {
                Some(Json::List(t)) => t.clone(),
                _ => return bad_value(),
            };
            for ((_, c), t) in labels.iter().zip(&truth) {
                // int(c) != t
                let c = match c {
                    Json::Int(i) => *i as f64,
                    Json::Bool(b) => *b as i64 as f64,
                    Json::Float(f) if f.is_finite() => f.trunc(),
                    _ => return bad_value(),
                };
                let same = match t {
                    Json::Int(i) => *i as f64 == c,
                    Json::Bool(b) => *b as i64 as f64 == c,
                    Json::Float(f) => *f == c,
                    _ => false,
                };
                if !same {
                    return Ok(HashMap::new());
                }
            }
            Ok(labels.into_iter().map(|(p, _)| p).zip(pos).collect())
        }
    }
}

/// web._unbiased_colours(rows).
fn unbiased_colours(rows: &mut [Row]) -> Result<(), Error> {
    let bs = colors::Bundles::read()?;
    let up = unbiased_positions(&bs)?;
    let cv = bs.confidence_cv()?;
    let has_b = bs.mode == "starter" && bs.starter.is_some() || bs.mode != "starter" && (bs.own.is_some() || cv.is_some());
    let conf = |pos: f64, v: i64, within: i64| cv.as_ref().map_or(Json::Null, |c| Json::Float(colors::color_confidence(c, pos, v, within)));
    for r in rows.iter_mut() {
        let p = rtext(r, "path").unwrap_or_default();
        if let Some(mut pos) = up.get(&p).copied() {
            if let (Some(n), Some(c)) = (rnum(r, "native_color_position"), rnum(r, "color_position")) {
                pos += c - n;
            }
            let d = colors::describe_position(pos);
            tk::put(r, "color", s(d.color));
            tk::put(r, "color_position", Json::Float(d.position));
            tk::put(r, "colour_unbiased", Json::Bool(true));
            tk::put(r, "color_confidence", conf(d.position, d.value, 0));
        }
        if has_b && let Some(cp) = rnum(r, "color_position") {
            let d = colors::describe_position(cp);
            tk::put(r, "color_confidence_near", conf(d.position, d.value, 1));
        }
    }
    Ok(())
}

/// colors.review_marks(colour_now).
fn review_marks(colour_now: &HashMap<String, Option<String>>) -> Result<HashMap<String, Json>, Error> {
    let bs = colors::Bundles::read()?;
    let Some(b) = bs.model() else { return Ok(HashMap::new()) };
    if b.truthy("starter") || b.get("kind") == Some(&s("classes")) || !b.truthy("cv") {
        return Ok(HashMap::new());
    }
    let Some(cv) = b.cv.as_ref() else { return Ok(HashMap::new()) };
    let keep = colors::kept_forever()?;
    let plan: HashMap<String, String> = colors::plans()?.into_iter().collect();
    let mut out = HashMap::new();
    let Some(Json::List(dis)) = b.get("disagreements").map(bundle::plain).transpose()? else { return Ok(out) };
    for d in dis {
        let Some(Json::Str(p)) = jkey(&d, "path").cloned() else { return bad_value() };
        let (Some(Json::Str(sl)), Some(Json::Str(yc))) = (jkey(&d, "sounds_like").cloned(), jkey(&d, "your_colour").cloned()) else { return bad_value() };
        if keep.contains(&p) || colors::colour_changed(colour_now, &p, &yc) {
            continue;
        }
        let Some(pos) = jkey(&d, "position").and_then(jnum) else { return bad_value() };
        let Some(i) = COLOR_NAMES.iter().position(|c| *c == sl) else { return bad_value() };
        let mut r = vec![("sounds_like".to_string(), s(sl)), ("your_colour".into(), s(yc)),
                         ("confidence_exact".into(), Json::Float(colors::color_confidence(cv, pos, i as i64 + 1, 0)))];
        if let Some(a) = plan.get(&p) {
            r.push(("marked".into(), s(a.clone())));
        }
        // the recolour threshold, as the review's own (`colour:differs` lists these)
        if jkey(&d, "gap").and_then(jnum).is_some_and(|g| g >= 2.5) && colors::color_confidence(cv, pos, i as i64 + 1, 1) >= 0.75 {
            r.push(("meets".into(), Json::Bool(true)));
        }
        out.insert(p, Json::Object(r));
    }
    Ok(out)
}

/// web.colour_guesses(): the app's guessed colours nobody has checked (empty where the DJ app can't be read).
pub(super) fn colour_guesses() -> Result<std::collections::HashSet<String>, Error> {
    let r = (|| -> Result<Vec<(String, i64)>, Error> {
        let (_f, colours, _n) = colors::read_traktor_colors(None)?;
        colors::unchecked_guesses(&colours)
    })();
    match r {
        Ok(v) => Ok(v.into_iter().map(|x| x.0).collect()),
        Err(Error::Io(_)) => Ok(Default::default()),
        Err(e) if system_exit(&e).is_some() => Ok(Default::default()),
        Err(e) => Err(e),
    }
}

/// cues.plans(): {path: (grid, plan, at)}.
fn cue_plans() -> Result<HashMap<String, (Json, Json, Json)>, Error> {
    let mut con = db()?;
    cue_tables(&mut con)?;
    let mut out = HashMap::new();
    for r in con.query("SELECT * FROM cue_plan", &[]).map_err(sql)? {
        let Value::Text(p) = &r[0] else { return bad_value() };
        let plan = match &r[2] { Value::Text(t) => pyjson::loads(t).map_err(|m| Error::Py(format!("JSONDecodeError: {m}")))?, _ => return bad_value() };
        out.insert(p.clone(), (value_json(&r[1]), plan, value_json(&r[3])));
    }
    con.commit().map_err(sql)?;
    Ok(out)
}

/// Why a write would leave a track's approved cues as they are: "done" (the DJ app has them) or the reason to say. None:
/// it would write something. Rekordbox's cues aren't compared, only its grid.
fn cues_wait(grid: &str, plan: &Json, d: &rbsync::TkTrack, rb: bool) -> Option<String> {
    use library::cues as lc;
    if grid != lc::NOGRID && !lc::same_grid(grid, d.bpm, d.grid_ms) {
        return Some("its beat grid changed since you approved them".into());
    }
    if rb {
        return None;
    }
    let every: Vec<lc::Cue> = d.every.iter().map(|(ms, kind, hotcue)| lc::Cue { ms: *ms, kind: kind.clone(), hotcue: *hotcue }).collect();
    let plan = super::plain_plan(plan)?;
    let r = lc::resolve(&every, &plan, if d.bpm != 0.0 { d.bpm } else { 120.0 }).ok()?;
    if !(r.moves.is_empty() && r.adds.is_empty() && r.renum.is_empty() && r.removes.is_empty()) {
        return None;
    }
    // set, moved and deleted by hand meanwhile, or written from elsewhere
    let there = |ms: f64, slot: Option<i64>| every.iter().any(|c| (c.ms - ms).abs() < 30.0 && slot.is_none_or(|s| c.hotcue == s));
    let done = plan.add.iter().all(|a| there(a.ms, None)) && plan.moves.iter().all(|m| there(m.to_ms, Some(m.hotcue)))
        && plan.remove.iter().all(|x| !there(x.ms, Some(x.hotcue)));
    Some(if done || r.skipped.is_empty() { "done".into() } else { r.skipped.join("; ") })
}

/// gridfix.plans() and ignored(): {path: [bpm, grid_ms, shift_ms]}.
fn grid_rows(table: &str) -> Result<HashMap<String, Vec<Option<f64>>>, Error> {
    let mut con = db()?;
    grid_tables(&mut con)?;
    let mut out = HashMap::new();
    for r in con.query(&format!("SELECT * FROM {table}"), &[]).map_err(sql)? {
        let Value::Text(p) = &r[0] else { return bad_value() };
        out.insert(p.clone(), r[1..].iter().map(|v| vnum(v).ok().flatten()).collect());
    }
    con.commit().map_err(sql)?;
    Ok(out)
}

/// gridfix.same(a, bpm, grid_ms).
fn grid_same(a: &[Option<f64>], bpm: f64, grid_ms: f64) -> bool {
    matches!((a.first(), a.get(1)), (Some(Some(b)), Some(Some(g))) if (b - bpm).abs() < 1e-3 && (g - grid_ms).abs() < 1e-3)
}

/// web.dj_meta(): the DJ app's browser fields per path ({} and a log line where they can't be read).
fn dj_meta() -> Result<HashMap<String, Json>, Error> {
    let r = (|| -> Result<Vec<(String, library::traktor::Meta)>, Error> {
        if tk::app()? == "rekordbox" {
            return Err(Error::Unsupported(String::new())); // its own reader below
        }
        let nml = tk::find_collection(None)?;
        tk::memo("track_meta", &nml, || library::traktor::track_meta(&nml)) // kept while the file stays the same
    })();
    let r = match r {
        Err(Error::Unsupported(m)) if m.is_empty() => match rb_meta() {
            Ok(v) => return Ok(v),
            Err(e) => Err(e),
        },
        Ok(v) => Ok(v.into_iter().map(|(p, m)| (p, Json::Object(m.into_iter().map(|(k, v)| (k.to_string(), tval_json(&v))).collect()))).collect()),
        Err(e) => Err(e),
    };
    match r {
        Ok(v) => Ok(v),
        Err(e) => match system_exit(&e) {
            Some(m) => {
                host::log(&format!("(the DJ app's track fields not read: {m})"));
                Ok(HashMap::new())
            }
            None => match e {
                Error::Io(io) => {
                    host::log(&format!("(the DJ app's track fields not read: {})", crate::web::py_os_error(&io)));
                    Ok(HashMap::new())
                }
                e => Err(e),
            },
        },
    }
}

/// rekordbox.track_meta(): {file path: Rekordbox's browser fields} with library.META_FIELDS' names, empty ones left out.
fn rb_meta() -> Result<HashMap<String, Json>, Error> {
    let path = rbsync::find(None)?;
    let rows = library::rekordbox::meta_rows(&path).map_err(|m| Error::Py(format!("ValueError: {m}")))?;
    rb_meta_of(&rows)
}

/// rb_meta's fields from master.db's rows.
fn rb_meta_of(rows: &[library::rekordbox::Row]) -> Result<HashMap<String, Json>, Error> {
    use library::rekordbox::Val;
    let pyval = |v: &Val| -> Result<Json, Error> {
        Ok(match v {
            Val::Null => Json::Null,
            Val::Int(i) => Json::Int(*i),
            Val::Real(f) => Json::Float(*f),
            Val::Text(t) => Json::Str(t.clone()),
            Val::Blob(_) => return bad_value(),
        })
    };
    // num(v): float(v) when str(v or "") without one "." is all digits, else None
    let num = |v: &Val| -> Result<Option<f64>, Error> {
        let t = match v {
            v if !v.truthy() => return Ok(None),
            Val::Int(i) => i.to_string(),
            Val::Real(f) => pyjson::float_repr(*f),
            Val::Text(t) => t.clone(),
            Val::Null | Val::Blob(_) => return bad_value(),
        };
        let d = t.replacen('.', "", 1);
        if d.is_empty() || !d.chars().all(|c| c.is_numeric()) {
            return Ok(None);
        }
        if !d.chars().all(|c| c.is_ascii_digit()) {
            return bad_value(); // str.isdigit() says yes, float() says no
        }
        Ok(Some(t.parse::<f64>().map_err(|_| Error::Unsupported("a number".into()))?))
    };
    let or_none = |x: Option<f64>| x.filter(|v| *v != 0.0);
    let mut out: HashMap<String, Json> = HashMap::new();
    for r in rows {
        let get = |k: &str| r.iter().find(|x| x.0 == k).map(|x| &x.1).unwrap_or(&Val::Null);
        let p = match get("path") { Val::Text(p) => p.clone(), v if !v.truthy() => continue, _ => return bad_value() };
        if p.is_empty() {
            continue;
        }
        let mut m: Vec<(String, Json)> = vec![];
        for (k, v) in r {
            let j = match *k {
                "plays" => num(v)?.map_or(Json::Null, Json::Float),
                "track_no" | "bitrate" | "sample_rate" | "rating" => or_none(num(v)?).map_or(Json::Null, Json::Float),
                "released" => match v {
                    v if !v.truthy() => Json::Null,
                    Val::Int(i) => s(i.to_string()),
                    Val::Real(f) => s(pyjson::float_repr(*f)),
                    Val::Text(t) => s(t.clone()),
                    _ => return bad_value(),
                },
                "added" => match v {
                    v if !v.truthy() => Json::Null,
                    Val::Text(t) => s(t.chars().take(10).collect::<String>()),
                    _ => return bad_value(), // a slice of a number: Python's TypeError
                },
                "path" | "size" => continue,
                _ => pyval(v)?,
            };
            m.push((k.to_string(), j));
        }
        m.push(("size_mb".into(), num(get("size"))?.filter(|x| *x != 0.0).map_or(Json::Null, |x| Json::Float(x / 1048576.0))));
        m.retain(|(_, v)| !matches!(v, Json::Null) && *v != s(""));
        out.insert(rbsync::norm(&p), Json::Object(m));
    }
    Ok(out)
}

/// A Traktor attribute value as track_meta's dict holds it.
fn tval_json(v: &library::traktor::Val) -> Json {
    use library::traktor::Val;
    match v {
        Val::Int(i) => Json::Int(*i),
        Val::Float(f) => Json::Float(*f),
        Val::Str(t) => Json::Str(t.clone()),
    }
}

/// A cue as cues.grids writes it: {ms, type, bars, hotcue, name}.
fn cue_dict(c: &rbsync::TkCue) -> Json {
    obj(vec![("ms", Json::Float(c.0)), ("type", s(if c.1 { "loop" } else { "cue" })),
             ("bars", c.4.map_or(Json::Null, Json::Float)), ("hotcue", Json::Int(c.2)), ("name", opt_s(c.3.clone()))])
}

// ---- correction_counts: proposed corrections of your cues, counted in the background ----------------------------

pub(super) struct Fixes {
    key: Option<String>,
    key0: Option<Json>,
    counts: Option<Vec<(String, i64)>>,
    sigs: HashMap<String, String>,
    busy: bool,
}

static FIXES: std::sync::LazyLock<Mutex<Fixes>> =
    std::sync::LazyLock::new(|| Mutex::new(Fixes { key: None, key0: None, counts: None, sigs: HashMap::new(), busy: false }));
const FIXES_SYNC: usize = 30;

pub(super) fn fixes() -> std::sync::MutexGuard<'static, Fixes> {
    FIXES.lock().unwrap_or_else(|e| e.into_inner())
}

/// web._fix_sig(d): sha1 of json.dumps([bpm, grid_ms, cues], sort_keys=True, default=str).
fn fix_sig(bpm: f64, grid_ms: f64, cues: &[rbsync::TkCue]) -> String {
    let sorted = |c: &rbsync::TkCue| {
        let Json::Object(mut o) = cue_dict(c) else { unreachable!() };
        o.sort_by(|a, b| a.0.cmp(&b.0));
        Json::Object(o)
    };
    let v = Json::List(vec![Json::Float(bpm), Json::Float(grid_ms), Json::List(cues.iter().map(sorted).collect())]);
    let mut h = sha1_smol::Sha1::new();
    h.update(pyjson::dumps(&v).as_bytes());
    h.digest().to_string()
}

/// (st_mtime_ns, st_size) as the saved key's first part.
fn stamp(p: &Path) -> std::io::Result<Json> {
    let m = std::fs::metadata(p)?;
    Ok(Json::List(vec![Json::Int(library::pathpy::st_mtime_ns(&m)?), Json::Int(m.len() as i64)]))
}

fn fixes_file() -> PathBuf {
    host::home().join("cue-corrections.json")
}

/// cues.pending_corrections(path, fixes): neither ignored nor settled by an approved move or removal.
fn pending(path: &str, fixes: &[Json], plans: &HashMap<String, (Json, Json, Json)>) -> Result<usize, Error> {
    let mut con = db()?;
    cue_tables(&mut con)?;
    let ign = con.query("SELECT hotcue, from_ms, to_ms FROM cue_ignore WHERE path=?", &[Value::Text(path.into())]).map_err(sql)?;
    con.commit().map_err(sql)?;
    let ign: Vec<(Value, Option<f64>, Option<f64>)> = ign.into_iter().map(|r| (r[0].clone(), vnum(&r[1]).ok().flatten(), vnum(&r[2]).ok().flatten())).collect();
    let pl = plans.get(path).map(|x| &x.1);
    let list = |k: &str| -> Vec<Json> { match pl.and_then(|p| jkey(p, k)) { Some(Json::List(l)) => l.clone(), _ => vec![] } };
    let (moves, gone) = (list("move"), list("remove"));
    let n = |j: &Json, k: &str| jkey(j, k).and_then(jnum);
    let hot = |j: &Json| jkey(j, "hotcue").cloned();
    Ok(fixes.iter().filter(|f| {
        let ignored = ign.iter().any(|(h, a, b)| Some(colledit::to_json(h).unwrap_or(Json::Null)) == hot(f)
            && a.zip(n(f, "from_ms")).is_some_and(|(a, x)| (x - a).abs() < 1.0) && b.zip(n(f, "to_ms")).is_some_and(|(b, x)| (x - b).abs() < 1.0));
        let moved = moves.iter().any(|m| hot(f) == hot(m) && n(f, "from_ms").zip(n(m, "from_ms")).is_some_and(|(a, b)| (a - b).abs() < 1.0));
        let removed = gone.iter().any(|r| hot(f) == hot(r) && n(f, "from_ms").zip(n(r, "ms")).is_some_and(|(a, b)| (a - b).abs() < 1.0));
        !ignored && !moved && !removed
    }).count())
}

/// web._count_one(p, d).
pub(super) fn count_one(p: &str, d: &rbsync::TkTrack) -> Result<i64, Error> {
    if d.cues.is_empty() {
        return Ok(0);
    }
    let Some(a) = cues::active()? else { return Ok(0) };
    count_with(&a, p, d)
}

/// `count_one` with the cue model read. The library's lock isn't held while the track's file is read: it's on a share
/// maybe, and every tab waits for that lock.
fn count_with(a: &cues::Active, p: &str, d: &rbsync::TkTrack) -> Result<i64, Error> {
    let out = match cues::suggest(a, p, d.bpm, d.grid_ms, false, &d.cues) {
        Ok(o) => o,
        Err(e) if system_exit(&e).is_some() => return Ok(0),
        Err(e) => return Err(e),
    };
    let fixes = match jkey(&out, "corrections") { Some(Json::List(l)) => l.clone(), _ => vec![] };
    if fixes.is_empty() {
        return Ok(0);
    }
    let _l = lib_lock();
    Ok(pending(p, &fixes, &cue_plans()?)? as i64)
}

pub(super) fn save_fixes(f: &Fixes, key_list: &Json) {
    let counts = Json::Object(f.counts.clone().unwrap_or_default().into_iter().map(|(p, n)| (p, Json::Int(n))).collect());
    let mut sigs: Vec<(String, Json)> = f.sigs.iter().map(|(p, x)| (p.clone(), s(x.clone()))).collect();
    sigs.sort_by(|a, b| a.0.cmp(&b.0));
    let v = obj(vec![("key", key_list.clone()), ("counts", counts), ("sigs", Json::Object(sigs))]);
    let _ = std::fs::write(fixes_file(), pyjson::dumps(&v));
}

/// The counting key: (cue model stamp, mode, starter stamp, app, library file, its change time).
fn fixes_key() -> Result<(String, Json, Json), Error> {
    let f = tk::find_collection(None)?;
    let model = bundle::saved(&host::home().join("my_cues.joblib"))?.unwrap_or_else(|| host::home().join("my_cues.joblib"));
    let k0 = stamp(&model)?;
    let (mode, starter) = cues::mode_and_starter()?;
    let st = match &starter { Some(p) => stamp(p)?, None => Json::Null };
    let ch = stamp(&f)?;
    let app = tk::app()?;
    let list = Json::List(vec![k0.clone(), s(mode), st, s(app), s(f.display().to_string()), ch]);
    Ok((pyjson::dumps(&list), k0, list))
}

/// web.correction_counts(): {path: proposed corrections}, None while a thread counts them.
fn correction_counts() -> Result<Option<HashMap<String, i64>>, Error> {
    let got = (|| -> Result<_, Error> {
        let k = fixes_key()?;
        let g = cues::cue_grids(None)?;
        Ok((k, g))
    })();
    let ((key, k0, key_list), g) = match got {
        Ok(x) => x,
        Err(Error::Io(_)) => return Ok(Some(HashMap::new())),
        Err(e) if system_exit(&e).is_some() => return Ok(Some(HashMap::new())),
        Err(e) => return Err(e),
    };
    {
        let mut f = fixes();
        if f.key.as_deref() == Some(&key) {
            return Ok(f.counts.as_ref().map(|c| c.iter().cloned().collect()));
        }
        if f.busy {
            return Ok(None);
        }
        f.busy = true;
        if f.counts.is_none() {  // counted before, by an earlier run of the server
            if let Ok(t) = std::fs::read_to_string(fixes_file())
                && let Ok(saved) = pyjson::loads(&t)
                && let Some(Json::List(sk)) = jkey(&saved, "key")
                && sk.first() == Some(&k0)
                && let Some(Json::Object(c)) = jkey(&saved, "counts")
            {
                f.counts = Some(c.iter().filter_map(|(p, n)| match n { Json::Int(n) => Some((p.clone(), *n)), _ => None }).collect());
                f.sigs = match jkey(&saved, "sigs") {
                    Some(Json::Object(o)) => o.iter().filter_map(|(p, x)| match x { Json::Str(x) => Some((p.clone(), x.clone())), _ => None }).collect(),
                    _ => HashMap::new(),
                };
            }
        } else if f.key0.as_ref().is_some_and(|x| *x != k0) {  // a new cue model: every count again
            f.counts = None;
            f.sigs.clear();
        }
    }
    let each: Vec<(String, std::rc::Rc<rbsync::TkTrack>)> = {
        let _seen = look_at_grids();
        cues::one_path_each(&g)
    };
    let sigs: HashMap<String, String> = each.iter().map(|(p, d)| (p.clone(), fix_sig(d.bpm, d.grid_ms, &d.cues))).collect();
    let (old_counts, old_sigs) = {
        let f = fixes();
        let oc: HashMap<String, i64> = f.counts.clone().unwrap_or_default().into_iter().collect();
        let os = if f.counts.is_some() { f.sigs.clone() } else { HashMap::new() };
        (oc, os)
    };
    let todo: Vec<String> = each.iter().map(|x| x.0.clone()).filter(|p| old_sigs.get(p) != sigs.get(p) || !old_counts.contains_key(p)).collect();
    let order: Vec<String> = each.iter().map(|x| x.0.clone()).collect();
    // what's counted so far goes in the file now and then, so an app closed meanwhile goes on from there
    let (so_far_sigs, so_far_key, so_far_old) = (sigs.clone(), key_list.clone(), old_counts.clone());
    let so_far = move |fresh: &[(String, i64)]| {
        let mut counts: HashMap<String, i64> = so_far_old.iter().filter(|(p, _)| old_sigs.get(*p) == so_far_sigs.get(*p)).map(|(p, n)| (p.clone(), *n)).collect();
        counts.extend(fresh.iter().cloned());
        let sigs = counts.keys().filter_map(|p| so_far_sigs.get(p).map(|x| (p.clone(), x.clone()))).collect();
        save_fixes(&Fixes { key: None, key0: None, counts: Some(counts.into_iter().collect()), sigs, busy: true }, &so_far_key);
    };
    let finish = move |fresh: Vec<(String, i64)>| {
        let mut f = fixes();
        let fresh_map: HashMap<String, i64> = fresh.iter().cloned().collect();
        let mut counts: Vec<(String, i64)> = order.iter().filter(|p| !fresh_map.contains_key(*p))
            .filter_map(|p| old_counts.get(p).map(|n| (p.clone(), *n))).collect();
        counts.extend(fresh);
        f.sigs = counts.iter().filter_map(|(p, _)| sigs.get(p).map(|x| (p.clone(), x.clone()))).collect();
        f.counts = Some(counts);
        f.key = Some(key.clone());
        f.key0 = Some(k0.clone());
        save_fixes(&f, &key_list);
        f.busy = false;
    };
    let tracks: HashMap<String, (f64, f64, Vec<rbsync::TkCue>)> = each.iter().filter(|(p, _)| todo.contains(p))
        .map(|(p, d)| (p.clone(), (d.bpm, d.grid_ms, d.cues.clone()))).collect();
    let n = tracks.len();
    let work = move |say: &dyn Fn(usize)| {
        let mut fresh = vec![];
        // the model once, and only tracks whose bars were ever heard: the rest have nothing to correct, and asking costs
        // a model read and an opened file each (7,179 tracks on a share: every tab waited behind it)
        let heard = cues::heard().unwrap_or_default();
        let model = match cues::active() {
            Ok(a) => a,
            Err(e) => {
                host::log(&format!("Counting cue corrections skipped: {}", err_text(&e)));
                return fresh;
            }
        };
        let mut saved = std::time::Instant::now();
        for (i, p) in todo.iter().enumerate() {
            let (bpm, grid_ms, cues) = &tracks[p];
            let Some(a) = model.as_ref().filter(|_| !cues.is_empty() && heard.contains(&crate::py_path(p))) else {
                fresh.push((p.clone(), 0));
                continue;
            };
            say(i);
            if saved.elapsed().as_secs() >= 30 {
                saved = std::time::Instant::now();
                so_far(&fresh);
            }
            let d = rbsync::TkTrack { bpm: *bpm, grid_ms: *grid_ms, cues: cues.clone(), held: vec![], every: vec![], marks: vec![] };
            match count_with(a, p, &d) {
                Ok(n) => fresh.push((p.clone(), n)),
                Err(e) => host::log(&format!("Counting cue corrections skipped {}: {}", path_name(p), err_text(&e))),
            }
        }
        fresh
    };
    if n <= FIXES_SYNC {
        let d = Doing::new("Counting proposed corrections of your cues");
        let fresh = work(&|_| {});
        drop(d);
        finish(fresh);
        return Ok(fixes().counts.as_ref().map(|c| c.iter().cloned().collect()));
    }
    std::thread::spawn(move || {
        let d = Doing::new("Counting proposed corrections of your cues");
        // stopped by a panic, it's still over: `busy` left on had the page ask for the whole track list every few seconds
        let fresh = std::panic::catch_unwind(std::panic::AssertUnwindSafe(||
            work(&|i| d.say(&format!("Counting proposed corrections of your cues: {i} of {n} tracks"))))).unwrap_or_default();
        drop(d);
        finish(fresh);
    });
    Ok(None)
}

/// web.recount(path): one track's pending corrections again (after approving, ignoring or a rescan), kept in the saved
/// counts (saved only while a counting key is known, as Python's list(None) skips the write).
pub(super) fn recount(path: &str) -> Result<i64, Error> {
    let g = cues::cue_grids(None)?;
    let d = g.iter().find(|(p, _)| p == path).map(|x| x.1.clone());
    let n = match &d { Some(d) => count_one(path, d)?, None => 0 };
    let mut f = fixes();
    if let Some(c) = f.counts.as_mut() {
        match c.iter_mut().find(|x| x.0 == path) {
            Some(x) => x.1 = n,
            None => c.push((path.to_string(), n)),
        }
        if let Some(d) = &d {
            f.sigs.insert(path.to_string(), fix_sig(d.bpm, d.grid_ms, &d.cues));
        }
        if let Some(k) = f.key.as_deref().and_then(|k| pyjson::loads(k).ok()) {
            save_fixes(&f, &k);
        }
    }
    Ok(n)
}

/// Forget the counting key (web.py's `_fixes["key"] = None` when another collection or app is chosen).
pub(super) fn forget_fixes_key() {
    fixes().key = None;
}

/// "Type: message" of an error, as the log lines print an exception.
fn err_text(e: &Error) -> String {
    match e {
        Error::Py(m) => m.strip_prefix("SystemExit: ").map(|x| format!("SystemExit: {x}")).unwrap_or_else(|| m.clone()),
        Error::Io(io) => crate::web::py_os_error(io),
        other => format!("{other:?}"),
    }
}

/// serve()'s correction_counts() at start.
pub fn correction_counts_start() {
    let _ = correction_counts();
}

/// _view_missing: how many tracks of the normal scan a tempo view (its paths) has no row for, with a BPM and the file there.
fn not_in_view(in_view: &std::collections::HashSet<String>) -> Result<i64, Error> {
    let mut n = 0;
    for r in db()?.query("SELECT path, traktor_bpm, bpm FROM tracks WHERE type='track' AND (error IS NULL OR error LIKE 'tags:%')", &[]).map_err(sql)? {
        let Value::Text(p) = &r[0] else { continue };
        let bpm_ok = vnum(&r[1])?.is_some_and(|x| x != 0.0) || vnum(&r[2])?.is_some_and(|x| x != 0.0);
        if !in_view.contains(p) && bpm_ok && Path::new(p).exists() {
            n += 1;
        }
    }
    Ok(n)
}

/// web.tracks(lib).
pub fn tracks(_: &Ctx, q: &Query) -> J {
    let lib = q_lib(q);
    colour_sync()?;
    let _seen = look_at_grids(); // the grids' results ask about each file
    let mut view_missing = 0i64;
    let mut rows: Vec<Row> = {
        let _l = lib_lock();
        let mut con = lib_con(&lib)?;
        let have: Vec<String> = con.query("PRAGMA table_info(tracks)", &[]).map_err(sql)?.into_iter()
            .filter_map(|r| if let Value::Text(n) = &r[1] { Some(n.clone()) } else { None }).collect();
        let cols: Vec<&str> = TRACK_COLS.iter().copied().chain(["native_color_position"]).filter(|c| have.iter().any(|h| h == c)).collect();
        let raw = con.query(&format!("SELECT {} FROM tracks ORDER BY artist, title", cols.join(", ")), &[]).map_err(sql)?;
        let mut rows: Vec<Row> = raw.iter().map(|r| cols.iter().zip(r).filter(|(_, v)| **v != Value::Null)
            .map(|(c, v)| (c.to_string(), value_json(v))).collect()).collect();
        if is_view(&lib) {
            let vc = view_colours(&mut con)?;
            let mut yours: HashMap<String, String> = HashMap::new();
            for r in db()?.query("SELECT path, traktor_color FROM tracks WHERE traktor_color IS NOT NULL", &[]).map_err(sql)? {
                if let (Value::Text(p), Value::Text(c)) = (&r[0], &r[1]) {
                    yours.insert(p.clone(), c.clone());
                }
            }
            let in_view: std::collections::HashSet<String> = rows.iter().filter_map(|r| rtext(r, "path")).collect();
            for r in rows.iter_mut() {
                r.retain(|(k, _)| k != "traktor_color");
                let p = rtext(r, "path").unwrap_or_default();
                if let Some(c) = vc.get(&p) {
                    r.push(("traktor_color".into(), s(c.clone())));
                    r.push(("your_colour".into(), s(yours[&p].clone())));
                }
            }
            view_missing = not_in_view(&in_view)?;
        }
        rows
    };
    unbiased_colours(&mut rows)?;
    let mut con = db()?;
    let set = |v: Vec<Value>| -> std::collections::HashSet<String> { v.into_iter().filter_map(|x| if let Value::Text(p) = x { Some(p) } else { None }).collect() };
    // collection.held(): the normal library's tables (also while a tempo view is in use), made if not there yet; a
    // library scanned by the binary had none, and the Tracks tab failed (docs/notes/bugs.md)
    let mut hc = hold_db()?;
    let genre_held = set(colledit::held(&mut hc, "genre")?);
    let colour_held = set(colledit::held(&mut hc, "colour")?);
    hc.commit().map_err(sql)?;
    colledit::manual_table(&mut con)?;
    let by_hand: HashMap<String, Json> = edit_manual(&mut con)?.into_iter().map(|(p, f)| (p, Json::Object(f))).collect();
    drop(con);
    let guessed = colour_guesses()?;
    let review = if is_view(&lib) { HashMap::new() } else {
        let now: HashMap<String, Option<String>> = rows.iter().filter_map(|r| rtext(r, "path").map(|p| (p, rtext(r, "traktor_color")))).collect();
        review_marks(&now)?
    };
    let picked: HashMap<String, (i64, i64)> = if is_view(&lib) || !db_path().exists() { HashMap::new() } else { colors::picks()?.into_iter().collect() };
    // Accept suggestions → Genres: the genre the next write gives each marked track
    let genre_picked: HashMap<String, String> = if is_view(&lib) { HashMap::new() } else {
        let picks = genre_picks()?;
        if picks.is_empty() { HashMap::new() } else {
            let all = analysed_genres(&mut db()?)?;
            picks.into_iter().filter_map(|p| all.get(&p).map(|g| (p, g.clone()))).collect()
        }
    };
    let key_picks = if is_view(&lib) { HashMap::new() } else { keypicks::picks()? };
    let approved = cue_plans()?;
    let fixes = correction_counts()?;
    let g: HashMap<String, std::rc::Rc<rbsync::TkTrack>> = match cues::cue_grids(None) {
        Ok(g) => g.into_iter().collect(),
        Err(e) if system_exit(&e).is_some() => HashMap::new(),
        Err(e) => return Err(e),
    };
    let grid_res: HashMap<String, Json> = if g.is_empty() { HashMap::new() } else { grids::results(None)?.into_iter().collect() };
    let (grid_plans, grid_ign) = (grid_rows("grid_plan")?, grid_rows("grid_ignore")?);
    let meta = dj_meta()?;
    let rb = tk::app()? == "rekordbox";
    for r in rows.iter_mut() {
        let p = rtext(r, "path").unwrap_or_default();
        if let Some(dj) = meta.get(&p) {
            r.push(("dj".into(), dj.clone()));
            if !(rget(r, "artist").is_some_and(|v| v.truthy()) && rget(r, "title").is_some_and(|v| v.truthy())) {
                let field = |k: &str| match jkey(dj, k) { Some(Json::Str(x)) => Some(x.as_str()), _ => None };
                let pairs = [("artist", field("artist")), ("title", field("title"))];
                let fill: Vec<(&str, String)> = library::names::usable(&p, &pairs)?.into_iter()
                    .filter(|(k, _)| !rget(r, k).is_some_and(|v| v.truthy())).collect();
                if !fill.is_empty() {
                    if !library::ondisk::is_file(&p) {
                        r.push(("names_wait".into(), Json::Bool(true))); // an unplugged drive's: nothing to write into
                    }
                    let names: Vec<Json> = fill.iter().map(|(k, _)| s(*k)).collect();
                    for (k, v) in fill {
                        tk::put(r, k, s(v));
                    }
                    r.push(("names_from_dj".into(), Json::List(names)));
                }
            }
        }
        if let (Some(gr), Some(d)) = (grid_res.get(&p), g.get(&p)) {
            let state = jkey(gr, "state").cloned();
            if let Some(pl) = grid_plans.get(&p).filter(|pl| grid_same(pl, d.bpm, d.grid_ms)) {
                r.push(("grid_approved".into(), pl.get(2).copied().flatten().map_or(Json::Null, Json::Float)));
            } else if state == Some(s("off")) && !grid_ign.get(&p).is_some_and(|i| grid_same(i, d.bpm, d.grid_ms)) {
                r.push(("grid_off".into(), jkey(gr, "offset_ms").cloned().unwrap_or(Json::Null)));
            } else if state == Some(s("drift")) {
                r.push(("grid_drift".into(), Json::Bool(true)));
            }
        }
        if let Some((grid, pl, _)) = approved.get(&p) {
            if let (Json::Str(grid), Some(d)) = (grid, g.get(&p))
                && let Some(why) = cues_wait(grid, pl, d, rb)
            {
                r.push(("cues_wait".into(), s(why)));
            }
            let len = |k: &str| Json::Int(match jkey(pl, k) { Some(Json::List(l)) => l.len() as i64, _ => 0 });
            let mut o = vec![("add".to_string(), len("add")), ("move".into(), len("move")), ("remove".into(), len("remove"))];
            if jkey(pl, "renumber").is_some_and(|v| v.truthy()) {
                o.push(("renumber".into(), Json::Int(1)));
            }
            r.push(("cues_approved".into(), Json::Object(o)));
        }
        if let Some(n) = fixes.as_ref().and_then(|f| f.get(&p)).filter(|n| **n != 0) {
            r.push(("corrections".into(), Json::Int(*n)));
        }
        if let Some(d) = g.get(&p) {
            r.push(("own_cues".into(), Json::Int(d.cues.len() as i64)));
        }
        let mb = or_json(rget(r, "traktor_bpm"), rget(r, "bpm"));
        let mb = match mb { Json::Float(f) => Some(f), Json::Int(i) => Some(i as f64), _ => None };
        tk::put(r, "mix_bpm", analysis::round_bpm(mb).map_or(Json::Null, Json::Int));
        let key = or_json(rget(r, "cnn_key"), rget(r, "key"));
        let cam = or_json(rget(r, "cnn_camelot"), rget(r, "camelot"));
        tk::put(r, "key", key);
        tk::put(r, "camelot", cam);
        let mc = or_json(rget(r, "traktor_camelot"), rget(r, "camelot"));
        tk::put(r, "mix_camelot", mc);
        // the key check: your choice, while the DJ app's key is the one you made it over
        if let Some(k) = key_picks.get(&p).filter(|k| k.stands(rtext(r, "traktor_camelot").as_deref(), rb)) {
            tk::put(r, "traktor_camelot", s(k.dj.clone())); // Rekordbox keeps its own; mix_camelot is the choice
            r.push(("key_pick".into(), s(k.key.clone())));
            if k.waits(rb) {
                r.push(("key_set".into(), Json::Bool(true)));
            }
        }
        if genre_held.contains(&p) {
            r.push(("held_genre".into(), Json::Bool(true)));
        }
        if colour_held.contains(&p) {
            r.push(("held_colour".into(), Json::Bool(true)));
        }
        if let Some(h) = by_hand.get(&p) {
            r.push(("by_hand".into(), h.clone()));
        }
        if guessed.contains(&p) {
            r.push(("colour_guess".into(), Json::Bool(true)));
        }
        if let Some(m) = review.get(&p) {
            r.push(("colour_review".into(), m.clone()));
        }
        if let Some((_, to)) = picked.get(&p).filter(|(had, _)| colors::pick_stands(*had, rtext(r, "traktor_color").as_deref())) {
            r.push(("colour_set".into(), s(COLOR_NAMES[*to as usize - 1])));
        }
        if let Some(g) = genre_picked.get(&p) {
            r.push(("genre_set".into(), s(g.clone())));
        }
    }
    let mut out = vec![("tracks".to_string(), Json::List(rows.into_iter().map(Json::Object).collect()))];
    if fixes.is_none() {
        out.push(("corrections_pending".into(), Json::Bool(true)));
    }
    if is_view(&lib) && view_missing > 0 {
        out.push(("view_missing".into(), Json::Int(view_missing)));
    }
    Ok(Json::Object(out))
}

/// `track_cues` with no cue model, as the command line says it (the page shows its own words: `need`).
const NO_MODEL: &str = "No cue model yet. Run: dj-track-analyzer cues train";

/// web.track_cues(path): your cues in the DJ app, the approval and how it'll look, saved samples, the suggestions.
pub fn track_cues(_: &Ctx, q: &Query) -> J {
    let path = q.need("path")?.to_string();
    track_cues_of(&path)
}

fn track_cues_of(path: &str) -> J {
    let g = cues::cue_grids(None)?;
    let Some(d) = g.iter().find(|(p, _)| p == path).map(|x| x.1.clone()) else {
        let n = dj_name()?;
        return tk::exit(format!("{n} has no beat grid for this track: load it in {n} once so it gets analysed."));
    };
    let all: Vec<Json> = d.every.iter().map(every_dict).collect();
    let mut held: Vec<i64> = d.every.iter().map(|c| c.2).filter(|h| *h != -1).collect();
    held.sort_unstable();
    held.dedup();
    let mut free = 8 - held.len() as i64;
    let mut out: Row = vec![("path".into(), s(path)), ("yours".into(), Json::List(d.cues.iter().map(cue_dict).collect())),
                            ("marks".into(), Json::List(d.marks.iter().map(mark_dict).collect())),
                            ("grid_ms".into(), Json::Float(d.grid_ms)), ("bpm".into(), Json::Float(d.bpm))];
    let plans = cue_plans()?;
    let pl = plans.get(path);
    if let Some((_, plan, _)) = pl {
        let mut gone: Vec<f64> = vec![];
        for r in plist(plan, "remove") {
            let h = jkey(&r, "hotcue").and_then(jnum).ok_or(Error::Unsupported("a removal's slot".into()))?;
            if h >= 0.0 && all.iter().any(|c| same_cue(c, &r)) && !gone.contains(&h) {
                gone.push(h);
            }
        }
        free += gone.len() as i64;
    }
    out.push(("free_slots".into(), Json::Int(free)));
    out.push(("file_manager".into(), s(file_manager())));
    if let Some((grid, plan, at)) = pl {
        let Json::Str(key) = grid else { return bad_value() };
        let changed = !cues_same_grid(key, d.bpm, d.grid_ms);
        let Json::Object(mut a) = plan.clone() else { return bad_value() };
        tk::put(&mut a, "at", at.clone());
        tk::put(&mut a, "grid_changed", Json::Bool(changed));
        out.push(("approved".into(), Json::Object(a)));
        if !changed {
            out.push(("approved_view".into(), cue_preview(&d, plan)?));
        }
    }
    let _l = lib_lock();
    let saved = match saved_samples(path) {
        Ok(v) => v,
        Err(Error::Io(_)) => vec![],
        Err(e) => return Err(e),
    };
    out.push(("saved_samples".into(), Json::List(saved)));
    let sug = match cues::active()? {
        None => tk::exit(NO_MODEL),
        Some(a) => cues::suggest(&a, path, d.bpm, d.grid_ms, false, &d.cues),
    };
    match sug {
        Ok(Json::Object(o)) => {
            for (k, v) in o {
                tk::put(&mut out, &k, v);
            }
        }
        Ok(_) => return bad_value(),
        Err(e) => match system_exit(&e) {
            Some(m) => {
                let need = if m == cues::NOT_HEARD { "listen" } else if m == NO_MODEL { "model" } else { "" };
                tk::put(&mut out, "note", s(m));
                if !need.is_empty() {
                    tk::put(&mut out, "need", s(need)); // the page's own words and button, not the command
                }
            }
            None => return Err(e),
        },
    }
    Ok(Json::Object(out))
}

/// cues.same_grid(key, bpm, grid_ms): the stored grid key (any BARS_VERSION) is the grid as it is now.
fn cues_same_grid(key: &str, bpm: f64, grid_ms: f64) -> bool {
    let k = key.split_once('|').map_or(key, |(_, r)| r);
    let now = cues::grid_key(bpm, grid_ms);
    k == now.split_once('|').map_or(now.as_str(), |(_, r)| r)
}

/// An all_cues entry: {ms, type, hotcue}.
fn every_dict(c: &(f64, Option<String>, i64)) -> Json {
    obj(vec![("ms", Json::Float(c.0)), ("type", opt_s(c.1.clone())), ("hotcue", Json::Int(c.2))])
}

/// A marker as cues.grids lists it: {ms, type, bars: None, hotcue, name}.
fn mark_dict(m: &(f64, String, i64, Option<String>)) -> Json {
    obj(vec![("ms", Json::Float(m.0)), ("type", s(m.1.clone())), ("bars", Json::Null), ("hotcue", Json::Int(m.2)),
             ("name", opt_s(m.3.clone()))])
}

/// plan.get(k, []) as a list.
fn plist(plan: &Json, k: &str) -> Vec<Json> {
    match jkey(plan, k) {
        Some(Json::List(l)) => l.clone(),
        _ => vec![],
    }
}

/// Python's == of two JSON values (1 == 1.0).
fn py_eq(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Int(_) | Json::Float(_) | Json::Bool(_), Json::Int(_) | Json::Float(_) | Json::Bool(_)) => num_of(a) == num_of(b),
        (Json::List(x), Json::List(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| py_eq(a, b)),
        (Json::Object(x), Json::Object(y)) => x.len() == y.len()
            && x.iter().all(|(k, v)| y.iter().any(|(k2, v2)| k == k2 && py_eq(v, v2))),
        _ => a == b,
    }
}

fn num_of(v: &Json) -> Option<f64> {
    match v {
        Json::Bool(b) => Some(f64::from(u8::from(*b))),
        v => jnum(v),
    }
}

/// cues.same_cue(a, b): the same slot, kind and place (to the millisecond).
fn same_cue(a: &Json, b: &Json) -> bool {
    let n = |j: &Json, k: &str| jkey(j, k).and_then(num_of);
    let (ha, hb) = (jkey(a, "hotcue"), jkey(b, "hotcue"));
    ha.zip(hb).is_some_and(|(x, y)| py_eq(x, y))
        && jkey(a, "type").unwrap_or(&Json::Null) == jkey(b, "type").unwrap_or(&Json::Null)
        && n(a, "ms").zip(n(b, "ms")).is_some_and(|(x, y)| (x - y).abs() < 1.0)
}

/// cues.preview(d, plan): your cues and markers as they'll be once the approval is written.
fn cue_preview(d: &rbsync::TkTrack, plan: &Json) -> J {
    let Some(pp) = plain_plan(plan) else { return shape() }; // a plan of another shape: Python's resolve
    let every: Vec<library::cues::Cue> = d.every.iter().map(|c| library::cues::Cue { ms: c.0, kind: c.1.clone(), hotcue: c.2 }).collect();
    let r = library::cues::resolve(&every, &pp, d.bpm)?;
    let (adds_p, moves_p, removes_p) = (plist(plan, "add"), plist(plan, "move"), plist(plan, "remove"));
    let moves: Vec<Json> = r.moves.iter().map(|&i| moves_p[i].clone()).collect();
    let removes: Vec<Json> = r.removes.iter().map(|&i| removes_p[i].clone()).collect();
    let adds: Vec<(Json, i64)> = r.adds.iter().map(|&(i, slot)| (adds_p[i].clone(), slot)).collect();
    let n = |j: &Json, k: &str| jkey(j, k).and_then(num_of);
    let mut out: Vec<Json> = vec![];
    let mine: Vec<Json> = d.cues.iter().map(cue_dict).chain(d.marks.iter().map(mark_dict)).collect();
    for c in &mine {
        let Json::Object(co) = c else { unreachable!() };
        let mut co = co.clone();
        if removes.iter().any(|r| same_cue(c, r)) {
            co.push(("status".into(), s("deleted")));
            out.push(Json::Object(co));
            continue;
        }
        let (ch, cms) = (n(c, "hotcue"), n(c, "ms"));
        let mv = moves.iter().find(|m| n(m, "hotcue") == ch && n(m, "from_ms").zip(cms).is_some_and(|(a, b)| (a - b).abs() < 1.0));
        let mut y = co.clone();
        match mv {
            Some(m) => {
                tk::put(&mut y, "ms", jkey(m, "to_ms").cloned().unwrap_or(Json::Null));
                y.push(("status".into(), s("moved")));
                y.push(("from_ms".into(), jkey(c, "ms").cloned().unwrap_or(Json::Null)));
            }
            None => y.push(("status".into(), s("yours"))),
        }
        let yms = n(&Json::Object(y.clone()), "ms");
        let rn = r.renum.iter().find(|x| Some(x.0 as f64) == ch && yms.is_some_and(|m| (x.1 - m).abs() < 1.0));
        if let Some(x) = rn {
            tk::put(&mut y, "hotcue", Json::Int(x.2));
            tk::put(&mut y, "was_hotcue", jkey(c, "hotcue").cloned().unwrap_or(Json::Null));
        }
        out.push(Json::Object(y));
    }
    let beat_ms = 60000.0 / d.bpm;
    for (a, slot) in &adds {
        let lp = jkey(a, "type") == Some(&s("loop"));
        let bars = if lp { Json::Float(analysis::np::py_round(n(a, "len_ms").unwrap_or(0.0) / beat_ms / 4.0, 2)) } else { Json::Null };
        out.push(obj(vec![("ms", jkey(a, "ms").cloned().unwrap_or(Json::Null)), ("type", jkey(a, "type").cloned().unwrap_or(Json::Null)),
                          ("bars", bars), ("hotcue", Json::Int(*slot)), ("name", jkey(a, "name").cloned().unwrap_or(Json::Null)),
                          ("status", s("new"))]));
    }
    let placed: Vec<f64> = adds.iter().filter_map(|(a, _)| n(a, "ms")).collect();
    let mut left: Vec<Json> = vec![];
    for a in &adds_p {
        let m = n(a, "ms").unwrap_or(f64::NAN);
        if !placed.iter().any(|p| (m - p).abs() < 1.0) {
            left.push(jkey(a, "ms").cloned().unwrap_or(Json::Null));
        }
    }
    left.extend(moves_p.iter().filter(|m| !moves.iter().any(|x| py_eq(x, m))).map(|m| jkey(m, "from_ms").cloned().unwrap_or(Json::Null)));
    left.extend(removes_p.iter().filter(|r| !removes.iter().any(|x| py_eq(x, r))).map(|r| jkey(r, "ms").cloned().unwrap_or(Json::Null)));
    out.sort_by(|a, b| n(a, "ms").partial_cmp(&n(b, "ms")).unwrap_or(std::cmp::Ordering::Equal));
    Ok(obj(vec![("cues", Json::List(out)), ("skipped", Json::List(r.skipped.into_iter().map(s).collect())),
                ("skipped_ms", Json::List(left))]))
}

// ---- saved samples: web._saved_db and saved_samples ---------------------------------------------------------------

pub(super) const SAMPLE_FORMAT: i64 = 3;
/// web._roots_walked, web._samples_read: sample folders searched and files whose comment was read this run
static ROOTS_WALKED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static SAMPLES_READ: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// web._saved_db(): saved_sample with its columns, samples saved before it existed found by their comment.
pub(super) fn saved_db() -> Result<Con, Error> {
    let mut con = db()?;
    con.execute("CREATE TABLE IF NOT EXISTS saved_sample (file TEXT PRIMARY KEY, src_name TEXT, start REAL, len REAL)", &[]).map_err(sql)?;
    let cols: Vec<String> = con.query("PRAGMA table_info(saved_sample)", &[]).map_err(sql)?.into_iter()
        .filter_map(|r| if let Value::Text(t) = &r[1] { Some(t.clone()) } else { None }).collect();
    if !cols.iter().any(|c| c == "smooth") {
        con.execute("ALTER TABLE saved_sample ADD COLUMN smooth INTEGER DEFAULT 0", &[]).map_err(sql)?;
    }
    if !cols.iter().any(|c| c == "format") {
        con.execute("ALTER TABLE saved_sample ADD COLUMN format INTEGER DEFAULT 1", &[]).map_err(sql)?;
    }
    let root = sample_root()?;
    let known: Vec<String> = con.query("SELECT file FROM saved_sample", &[]).map_err(sql)?.into_iter()
        .filter_map(|r| if let Value::Text(t) = &r[0] { Some(t.clone()) } else { None }).collect();
    let mut found = vec![];
    {
        let mut walked = ROOTS_WALKED.lock().unwrap_or_else(|e| e.into_inner());
        if !walked.contains(&root) && root.is_dir() {
            saved_sample_files(&root, &mut found);
        }
        if !walked.contains(&root) {
            walked.push(root.clone());
        }
    }
    for f in found {
        let fp = PathBuf::from(&f);
        {
            let mut read = SAMPLES_READ.lock().unwrap_or_else(|e| e.into_inner());
            if known.contains(&f) || read.contains(&fp) {
                continue;
            }
            read.push(fp);
        }
        let probe = library::clipcore::find_tool("ffprobe", &library::clipcore::tool_dirs(&host::home())).unwrap_or("ffprobe".into());
        let o = std::process::Command::new(probe)
            .args(["-v", "error", "-show_entries", "format_tags=comment", "-of", "default=nw=1:nk=1", &f]).output()?;
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        if let Some(m) = sample_note(text.trim_matches(|c: char| c.is_whitespace())) {
            let fl = |x: &str| library::py::float(x).ok_or_else(|| Error::Py(format!("ValueError: could not convert string to float: {}", py_repr(x))));
            con.execute("INSERT OR REPLACE INTO saved_sample VALUES (?,?,?,?,?,?)", &[Value::Text(f.clone()), Value::Text(m.0),
                Value::Real(fl(&m.1)?), Value::Real(fl(&m.2)?), Value::Int(m.3 as i64),
                Value::Int(if m.5 { 3 } else if m.4 { 2 } else { 1 })]).map_err(sql)?;
        }
    }
    con.commit().map_err(sql)?;
    Ok(con)
}

/// web._SAMPLE_NOTE.match(text): "Loop from (.+) at ([\d.]+) s, ([\d.]+) s(?:, (\d+) ms crossfade)?(, edge fades)?(, Traktor
/// time)?" as (source name, start, length, crossfade, edge fades, Traktor time).
fn sample_note(text: &str) -> Option<(String, String, String, bool, bool, bool)> {
    let line = text.split('\n').next().unwrap_or(""); // `.` stops at a newline
    let rest = line.strip_prefix("Loop from ")?;
    let num = |t: &str| -> usize { t.bytes().take_while(|b| b.is_ascii_digit() || *b == b'.').count() };
    // (.+) is greedy: the last " at " after which the rest matches
    let mut i = rest.len();
    while let Some(k) = rest[..i].rfind(" at ") {
        i = k;
        if k == 0 {
            break;
        }
        let t = &rest[k + 4..];
        let a = num(t);
        if a == 0 || !t[a..].starts_with(" s, ") {
            continue;
        }
        let u = &t[a + 4..];
        let b = num(u);
        if b == 0 || !u[b..].starts_with(" s") {
            continue;
        }
        let mut tail = &u[b + 2..];
        let mut cross = false;
        if let Some(x) = tail.strip_prefix(", ") {
            let d = x.bytes().take_while(|c| c.is_ascii_digit()).count();
            if d > 0 && x[d..].starts_with(" ms crossfade") {
                cross = true;
                tail = &x[d + 13..];
            }
        }
        let edge = tail.starts_with(", edge fades");
        if edge {
            tail = &tail[12..];
        }
        let tk = tail.starts_with(", Traktor time");
        return Some((rest[..k].to_string(), t[..a].to_string(), u[..b].to_string(), cross, edge, tk));
    }
    None
}

/// web.saved_samples(path): this track's loops already saved as samples (files that still exist).
pub(super) fn saved_samples(path: &str) -> Result<Vec<Json>, Error> {
    let mut con = saved_db()?;
    let rows = con.query("SELECT file, start, len, smooth FROM saved_sample WHERE src_name=? AND format=?",
                         &[Value::Text(path_name(path).to_string()), Value::Int(SAMPLE_FORMAT)]).map_err(sql)?;
    let mut out = vec![];
    for r in rows {
        let Value::Text(f) = &r[0] else { return bad_value() };
        if !Path::new(f).is_file() {
            continue;
        }
        let folder = Path::new(f).parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let smooth = match &r[3] { Value::Null => false, Value::Int(i) => *i != 0, Value::Real(x) => *x != 0.0, _ => return bad_value() };
        out.push(obj(vec![("file", s(f.clone())), ("folder", s(folder)), ("start", value_json(&r[1])), ("len", value_json(&r[2])),
                          ("smooth", Json::Bool(smooth))]));
    }
    Ok(out)
}

/// jobs.app_label(action, label): a job's name with the chosen DJ app in it ("Hype into Rekordbox's Comment").
pub(super) fn action_label(action: &str, label: &str) -> Result<String, Error> {
    label_with(action, label, dj_name()?, &|| read_state(&host::home().join(tk::TEMPO_STATE)))
}

/// [`action_label`] with the chosen app's name and `view` reading the tempo view's state (asked for tempo_native
/// only), which tests give their own as Python's monkeypatched library.app.
fn label_with(action: &str, label: &str, app_name: &'static str, view: &dyn Fn() -> Result<Option<Json>, Error>)
              -> Result<String, Error> {
    Ok(match action {
        "tempo_native" => {  // the app holding the view, which may not be the one chosen now
            let st = view()?;
            label.replace("Traktor", if truthy_opt(&st) { app_label(jfield(&st, "app")) } else { app_name })
        }
        // the chosen app first: the other's name may be "Traktor" too (sync.other_name)
        "copy" | "copy_undo" => label.replace("into Traktor", &format!("into {app_name}"))
            .replace("the other DJ app", if app_name == "Rekordbox" { "Traktor" } else { "Rekordbox" }),
        _ => label.replace("Traktor", app_name).replace("Smartlists", "smart playlists"),
    })
}

/// The DJ app's name, as library.app_name().
pub(super) fn dj_name() -> Result<&'static str, Error> {
    Ok(if tk::app()? == "rekordbox" { "Rekordbox" } else { "Traktor" })
}

const LEAD_IN_MS: f64 = 2257.0 / 44.1;

/// (path, stem file, its mtime) → stem_check's answer.
type StemChecks = HashMap<(String, String, i64), Json>;
static STEMS: Mutex<Option<StemChecks>> = Mutex::new(None);

/// web.grid_info(path).
pub fn grid_info(_: &Ctx, q: &Query) -> J {
    grid_info_of(q.need("path")?)
}

pub(super) fn grid_info_of(path: &str) -> J {
    let path = path.to_string();
    let g = cues::cue_grids(None)?;
    let Some(d) = g.iter().find(|(p, _)| *p == path).map(|x| x.1.clone()) else {
        return Err(Error::Py(format!("ValueError: {} has no beat grid for this track", dj_name()?)));
    };
    let r = grids::check_one(&path, d.bpm, d.grid_ms, false).map_err(Error::Py)?;
    let (plans, ign) = (grid_rows("grid_plan")?, grid_rows("grid_ignore")?);
    let Json::Object(mut out) = r else { return bad_value() };
    out.push(("bpm".into(), Json::Float(d.bpm)));
    out.push(("grid_ms".into(), Json::Float(d.grid_ms)));
    out.push(("propose_ms".into(), Json::Float(grids::PROPOSE_MS)));
    let pl = plans.get(&path).filter(|v| grid_same(v, d.bpm, d.grid_ms));
    out.push(("approved".into(), pl.and_then(|v| v.get(2).copied().flatten()).map_or(Json::Null, Json::Float)));
    out.push(("ignored".into(), Json::Bool(ign.get(&path).is_some_and(|v| grid_same(v, d.bpm, d.grid_ms)))));
    let off = out.iter().any(|(k, v)| k == "state" && *v == s("off"));
    if off {
        let offset = out.iter().find(|(k, _)| k == "offset_ms").map(|x| x.1.clone()).unwrap_or(Json::Null);
        tk::put(&mut out, "suggested_ms", offset.clone());
        let o = jnum(&offset).unwrap_or(f64::NAN);
        if grids::audio_offset(&crate::py_path(&path)).map_err(Error::Py)? == 2257 && (o - LEAD_IN_MS).abs() <= 5.0 {
            tk::put(&mut out, "suggested_ms", Json::Float(analysis::np::py_round(LEAD_IN_MS, 1)));
            out.push(("lead_in".into(), Json::Bool(true)));
        }
        if let Some(stem) = grids::find_stem(&crate::py_path(&path))? {
            let m = std::fs::metadata(&stem)?;
            let k = (path.clone(), stem.display().to_string(), library::pathpy::st_mtime_ns(&m)?);
            let hit = STEMS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).get(&k).cloned();
            let v = match hit {
                Some(v) => v,
                None => {
                    let v = grids::stem_check(&crate::py_path(&path))?;
                    STEMS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(k, v.clone());
                    v
                }
            };
            out.push(("stem".into(), v));
        }
    }
    Ok(Json::Object(out))
}

/// colors.new_labels(colours) / cues.new_labels(grids): {added, changed, removed, trained_at}, None with the starter.
fn new_labels(b: Option<&Json>, now: &[(String, Json)]) -> Json {
    let Some(b) = b.filter(|b| !jkey(b, "starter").is_some_and(|v| v.truthy())) else { return Json::Null };
    let Some(Json::Object(then)) = jkey(b, "labels") else { return Json::Null };
    let tget = |p: &str| then.iter().find(|(k, _)| k == p).map(|x| &x.1);
    let added = now.iter().filter(|(p, _)| tget(p).is_none()).count();
    let changed = now.iter().filter(|(p, k)| tget(p).is_some_and(|t| t != k)).count();
    let removed = then.iter().filter(|(p, _)| !now.iter().any(|(n, _)| n == p)).count();
    obj(vec![("added", Json::Int(added as i64)), ("changed", Json::Int(changed as i64)), ("removed", Json::Int(removed as i64)),
             ("trained_at", jkey(b, "trained_at").cloned().unwrap_or(Json::Null))])
}

/// web.to_learn(): jobs.to_learn().
pub fn to_learn(_: &Ctx, _: &Query) -> J {
    let _seen = look_at_grids();
    let r = (|| -> Result<(Json, Json), Error> {
        // library.find_collection(None): the chosen DJ app's library
        let lib = if tk::app()? == "rekordbox" { super::rbsync::find(None)? } else { tk::find_collection(None)? };
        new_labels_pair(&lib)
    })();
    match r {
        Ok((a, b)) => Ok(obj(vec![("colours", a), ("cues", b)])),
        Err(e) => {
            labels_skipped(e)?;
            Ok(obj(vec![("colours", Json::Null), ("cues", Json::Null)]))
        }
    }
}

/// A DJ app's library that can't be read only leaves the new-labels count out (logged); any other error stays one.
fn labels_skipped(e: Error) -> Result<(), Error> {
    let m = match &e {
        Error::Io(io) => Some(crate::web::py_os_error(io)),
        Error::Py(m) if m.starts_with("ValueError") => Some(m.clone()),
        e => system_exit(e),
    };
    let Some(m) = m else { return Err(e) };
    if !m.contains("BPM view is loaded") {
        host::log(&format!("New-labels count skipped: {m}"));
    }
    Ok(())
}

/// (colours, cues): jobs._new_labels(nml), what retraining your own models would learn (to_learn's two answers).
/// With Rekordbox chosen `nml` is its master.db: the colours and cues are read from the chosen app.
fn new_labels_pair(nml: &Path) -> Result<(Json, Json), Error> {
    let rb = tk::app()? == "rekordbox";
    let (_f, tk_colours, _n) = colors::read_traktor_colors(Some(&nml.display().to_string()))?;
    // colors.usable_labels: scanned tracks, unchecked guesses left out
    let mut con = db()?;
    let ok: std::collections::HashSet<String> = con.query("SELECT path FROM tracks WHERE (error IS NULL OR error LIKE 'tags:%') AND type='track'", &[])
        .map_err(sql)?.into_iter().filter_map(|r| if let Value::Text(p) = &r[0] { Some(p.clone()) } else { None }).collect();
    drop(con);
    let guesses: std::collections::HashSet<String> = colors::unchecked_guesses(&tk_colours)?.into_iter().map(|x| x.0).collect();
    let now: Vec<(String, Json)> = tk_colours.iter().filter(|(p, _)| ok.contains(p) && !guesses.contains(p)).map(|(p, c)| (p.clone(), Json::Int(*c))).collect();
    let bs = colors::Bundles::read()?;
    let cb = bs.model().map(|b| b.b.clone());
    let colours = new_labels(cb.as_ref(), &now);
    // a path given is always Traktor's; None = the chosen app's
    let g = cues::cue_grids(if rb { None } else { Some(nml.display().to_string()) }.as_deref())?;
    let each = cues::one_path_each(&g);
    let now: Vec<(String, Json)> = each.iter().filter(|(_, d)| d.cues.iter().filter(|c| !c.1).count() >= 3)
        .map(|(p, d)| (p.clone(), cues::cuetrain::label_key(d))).collect();
    let cm = cues::model_json()?;
    Ok((colours, new_labels(cm.as_ref(), &now)))
}

/// How many of the undo backups next to the collection used before (a write's and a set's, not yet put back) have no
/// copy next to the one used now (`tk::backup_here`). None: there were none to bring along.
fn backups_left(from: &Path, to: &Path) -> Option<usize> {
    let old: Vec<String> = [tk::BACKUP_PREFIX, library::setplan::BACKUP_PREFIX].iter()
        .flat_map(|p| library::write::backups(from, p)).map(|b| b.display().to_string()).collect();
    (!old.is_empty()).then(|| old.iter().filter(|b| tk::backup_here(b, to) == **b).count())
}

/// /api/setup's `traktor.folder_note`: what the page's notice under the header says once about the collection found
/// automatically (`library::find::folder_note`: Traktor made a new folder, or there are several the first time), with
/// each folder's name. POST /api/traktor/collection {seen} closes it. `undo` says whether the earlier changes' undo
/// came along: "kept" (every backup next to the collection used before is next to this one too, as after a Traktor
/// update, which copies its folder), "left" with how many aren't, or null when there were none.
fn folder_note(settings: &Path) -> Result<Json, Error> {
    use library::find::{FolderNote as N, collection_folder as folder};
    Ok(match library::find::folder_note(settings)? {
        None => Json::Null,
        Some(N::Moved { from, to, newer }) => {
            let left = backups_left(Path::new(&from), Path::new(&to));
            obj(vec![("kind", s("moved")), ("newer", Json::Bool(newer)),
                ("undo", left.map_or(Json::Null, |n| s(if n == 0 { "kept" } else { "left" }))), ("left", Json::Int(left.unwrap_or(0) as i64)),
                ("from_folder", s(folder(&from)?)), ("to_folder", s(folder(&to)?)), ("from", s(from)), ("to", s(to))])
        }
        Some(N::Several { count, to }) => obj(vec![("kind", s("several")), ("count", Json::Int(count as i64)),
            ("to_folder", s(folder(&to)?)), ("to", s(to))]),
    })
}

/// jobs.dj_app_status()'s Rekordbox part: (its row: chosen, database, tracks, missing, coloured, cued; or why not),
/// and the database found.
fn rb_status() -> Result<(Row, Option<String>), Error> {
    let chosen = library::find::chosen_database(&tk::settings())?;
    let mut rb: Row = vec![("chosen".into(), opt_s(chosen))];
    let path = match rbsync::find(None) {
        Ok(p) => p,
        Err(e) => {
            let why = match system_exit(&e) {
                Some(m) => m,
                None => format!("Couldn't read Rekordbox's database: {}", str_of(&e)),
            };
            rb.push(("database".into(), Json::Null));
            rb.push(("why".into(), s(why)));
            return Ok((rb, None));
        }
    };
    let counted = (|| -> Result<(usize, i64), Error> {
        let rows = rb_rows(&path)?;
        let live = rb_live(&rows);
        // as the scan: both apps' recordings and samples, Rekordbox's demo tracks
        let skip = tk::left_out(None)?;
        let files: std::collections::HashSet<String> = live.values()
            .filter(|p| !skip.iter().any(|d| library::collection::under(p, d, WIN))).cloned().collect();
        let missing = rows.tracks.iter().filter(|t| {
            let id = rb_text(t, "id");
            !live.contains_key(&id) && !rb_text(t, "path").is_empty()
        }).count() as i64;
        Ok((files.len(), missing))
    })();
    let (n, missing) = match counted {
        Ok(x) => x,
        Err(e) => {
            rb.push(("database".into(), Json::Null));
            rb.push(("why".into(), s(format!("Couldn't read Rekordbox's database: {}", str_of(&e)))));
            return Ok((rb, None));
        }
    };
    let db = path.display().to_string();
    rb.push(("database".into(), s(&db)));
    rb.push(("tracks".into(), Json::Int(n as i64)));
    rb.push(("missing".into(), Json::Int(missing)));
    // counted as the Traktor side counts them; a failed count only hides the colour/cue steps' numbers
    let more = (|| -> Result<(i64, i64), Error> {
        let each = cues::one_path_each(&cues::cue_grids(None)?);
        let coloured = colors::rb_colours()?.2;
        let cued = each.iter().filter(|(_, d)| d.cues.iter().filter(|c| !c.1).count() >= 3).count() as i64;
        Ok((coloured, cued))
    })();
    match more {
        Ok((c, q)) => {
            rb.push(("coloured".into(), Json::Int(c)));
            rb.push(("cued".into(), Json::Int(q)));
        }
        Err(e) => host::log(&format!("Rekordbox colour/cue counts skipped: {}", err_text(&e))),
    }
    Ok((rb, Some(db)))
}

/// rekordbox.read(db): master.db's rows (its errors as the ValueErrors crates/py turned them into until 15-9).
fn rb_rows(p: &Path) -> Result<library::rekordbox::Rows, Error> {
    library::rekordbox::load(p).map_err(|m| Error::Py(format!("ValueError: {m}")))
}

/// str(e): an exception's message without its type.
fn str_of(e: &Error) -> String {
    match e {
        Error::Io(io) => os_error_str(io),
        Error::Py(m) => m.split_once(": ").map_or(m.clone(), |x| x.1.to_string()),
        other => format!("{other:?}"),
    }
}

fn rb_text(t: &library::rekordbox::Row, k: &str) -> String {
    match t.iter().find(|x| x.0 == k).map(|x| &x.1) {
        Some(library::rekordbox::Val::Text(v)) => v.clone(),
        _ => String::new(),
    }
}

/// rekordbox._live(rows): {track ID: audio file on disk} (normalised paths of files that are there).
fn rb_live(rows: &library::rekordbox::Rows) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for t in &rows.tracks {
        let p = rbsync::norm(&rb_text(t, "path"));
        let ext = library::py::splitext_ext(&p).to_lowercase();
        if !p.is_empty() && library::ondisk::is_file(&p) && crate::media::AUDIO_EXTS.contains(&ext.as_str()) {
            out.insert(rb_text(t, "id"), p);
        }
    }
    out
}

/// jobs._rekordbox_files(db): Rekordbox's tracks on disk, Syncthing's conflict copies and both apps' own files
/// (`tk::left_out`: recordings, samples, demo tracks) left out.
fn rb_files(db: &str) -> Result<std::collections::HashSet<String>, Error> {
    let rows = rb_rows(Path::new(db))?;
    let skip = tk::left_out(None)?;
    let mut out = std::collections::HashSet::new();
    for p in rb_live(&rows).into_values() {
        if !skip.iter().any(|d| library::collection::under(&p, d, WIN)) && !library::collection::sync_conflict(&p, cfg!(windows))? {
            out.insert(p);
        }
    }
    Ok(out)
}

/// jobs._installer(tool): the Setup tab's install button for a missing tool, None where the page shows the command.
fn installer(t: &str, brew: bool, winget: bool) -> Json {
    if brew {
        s("Install with Homebrew")
    } else if cfg!(windows) && t == "rubberband" {
        s("Install")
    } else if cfg!(windows) && winget {
        s("Install with winget")
    } else {
        Json::Null
    }
}

/// One look at every track's file (`library::ondisk`) for the answer being made on this thread: the DJ app's tracks
/// (both apps' with Rekordbox chosen, as `setup` reads both) and the scanned ones. What can't be read here is left out,
/// and the step that needs it says why.
fn look_at_tracks() -> library::ondisk::Look {
    look_at(track_groups(None), &mut |_, _, _| {})
}

/// Every track's possible paths, for a job's look (`ondisk::present_when_slow`), by the collection it was given.
pub(super) fn job_tracks() -> Vec<Vec<String>> {
    track_groups(JOB_NML.get().and_then(|n| n.as_deref()))
}

pub(super) static JOB_NML: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

fn track_groups(nml: Option<&str>) -> Vec<Vec<String>> {
    let mut groups: Vec<Vec<String>> = vec![];
    if let Ok(text) = tk::find_collection(nml).and_then(|c| library::traktor::read_text(&c)) {
        groups.extend(collection_paths(&text).into_iter().filter(|c| !c.iter().any(|p| library::traktor::in_traktor_content(p))));
    }
    if tk::app().is_ok_and(|a| a == "rekordbox")
        && let Ok(rows) = rbsync::find(None).and_then(|p| rb_rows(&p))
    {
        groups.extend(rows.tracks.iter().map(|t| vec![rbsync::norm(&rb_text(t, "path"))]).filter(|g| !g[0].is_empty()));
    }
    let native = host::home().join("collection.db");
    if native.exists()
        && let Ok(rows) = Con::open(&native).and_then(|mut c| c.query("SELECT path FROM tracks", &[]))
    {
        groups.extend(rows.into_iter().filter_map(|r| if let Some(Value::Text(p)) = r.first() { Some(vec![p.clone()]) } else { None }));
    }
    groups
}

/// One look at the files of the tracks with a beat grid, for an answer that asks about each (`cues::one_path_each`,
/// `grids::results`), counted in the page's "Loading…" line. None when this thread has a look already.
fn look_at_grids() -> Option<library::ondisk::Look> {
    if library::ondisk::looking() {
        return None;
    }
    let mut groups: Vec<Vec<String>> = vec![];
    let mut at: HashMap<*const rbsync::TkTrack, usize> = HashMap::new(); // a track's paths together: the first there is enough
    for (p, d) in cues::cue_grids(None).ok()? {
        let i = *at.entry(std::rc::Rc::as_ptr(&d)).or_insert_with(|| {
            groups.push(vec![]);
            groups.len() - 1
        });
        groups[i].push(p);
    }
    let d = Doing::new(LOOKING);
    Some(look_at(groups, &mut |done, n, left| say_far(&d, LOOKING, done, n, left)))
}

const LOOKING: &str = "Looking for your tracks' files";

/// The step `d` says how far it is: "Looking for your tracks' files, 1,200 of 7,179 (~0:10 left)".
fn say_far(d: &Doing, what: &str, done: usize, n: usize, left: f64) {
    crate::web::rename(d.id(), &format!("{what}, {} of {} (~{} left)", crate::debuglog::count(done), crate::debuglog::count(n),
                                      analysis::fmt_time(left)));
}

/// Each entry's possible paths (`location_paths`) in a collection's text.
fn collection_paths(text: &str) -> Vec<Vec<String>> {
    let (c0, c1) = (text.find("<COLLECTION").unwrap_or(0), text.find("</COLLECTION>").unwrap_or(text.len()));
    library::traktor::findall_tags(if c1 >= c0 { &text[c0..c1] } else { "" }, "LOCATION").into_iter()
        .map(|loc| library::traktor::location_paths(&library::traktor::attrs(loc))).collect()
}

fn once(mut groups: Vec<Vec<String>>) -> Vec<Vec<String>> {
    let mut had = std::collections::HashSet::new();
    groups.retain(|g| had.insert(g[0].clone()));
    groups
}

/// `tell`: done, of how many, and the seconds left, twice a second or so once it takes a second.
fn look_at(groups: Vec<Vec<String>>, tell: &mut dyn FnMut(usize, usize, f64)) -> library::ondisk::Look {
    let groups = once(groups);
    let (n, start) = (groups.len(), std::time::Instant::now());
    let mut said = start;
    let l = library::ondisk::look_telling(&groups, &mut |done| {
        if start.elapsed().as_secs() >= 1 && said.elapsed().as_millis() >= 500
            && let Some(left) = library::counter::left(done, n, start.elapsed())
        {
            said = std::time::Instant::now();
            tell(done, n, left);
        }
    });
    crate::debuglog::looked(l.files, l.took, l.slowest.0, &l.slowest.1);
    l
}

/// web.setup_status(): jobs.setup_status with the page's Browse… check.
pub fn setup(_: &Ctx, _: &Query) -> J {
    // the first time in a run each step is in the log as it begins, so one that's stuck is its last line
    static BEFORE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let first = !BEFORE.swap(true, std::sync::atomic::Ordering::Relaxed);
    let told = |m: &str| if first { crate::debuglog::say(m) };
    let began = std::time::Instant::now();
    let d = Doing::new("Getting the Setup checks");
    d.say("Setup checks: looking for your tracks' files");
    told("Setup checks: looking for your tracks' files");
    let seen = look_at(track_groups(None), &mut |done, n, left| {
        say_far(&d, "Setup checks: looking for your tracks' files", done, n, left);
    }); // before the lock: the rest of the page doesn't wait for a slow disk
    told(&format!("Setup checks: looked at {} files in {}", crate::debuglog::count(seen.files), crate::debuglog::secs(seen.took)));
    let _l = lib_lock();
    d.say("Getting the Setup checks");
    let steps = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let say = |part: &str| {
        steps.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        d.say(&format!("Setup checks: {part}"));
        told(&format!("Setup checks: {}", if part == "reticulating splines" { "checking the beat grids" } else { part }));
    };
    let home = host::home();
    let mut st: Row = vec![];
    st.push(("home".into(), s(home.display().to_string())));
    st.push(("busy".into(), Json::Bool(super::webjobs::busy())));
    let dirs = library::clipcore::tool_dirs(&home);
    let tool = |n: &str| library::clipcore::find_tool(n, &dirs);
    let brew = tool("brew");
    st.push(("brew".into(), Json::Bool(brew.is_some())));
    st.push(("traktor_running".into(), Json::Bool(super::webwrite::running_now()?)));
    let tempo_st = read_state(&home.join(tk::TEMPO_STATE))?;
    let app_name = dj_name()?;
    let actions: Row = library::jobs::ACTIONS.iter().map(|(k, label, _)| Ok((k.to_string(), s(action_label(k, label)?))))
        .collect::<Result<_, Error>>()?;
    st.push(("actions".into(), Json::Object(actions)));
    st.push(("undo".into(), Json::Object(UNDO.iter().map(|(a, b)| (a.to_string(), s(*b))).collect())));
    let app = tk::app()?;
    st.push(("sync_undo".into(), Json::Bool(super::sync_undoable(&home.join(super::SYNC_LAST), &app))));
    st.push(("copy_undo".into(), Json::Bool(super::sync_undoable(&home.join(super::COPY_LAST), &app))));
    // when the last sync into this DJ app wrote (its record's time; none after its undo): Upkeep's "Last synced"
    let last = home.join(super::SYNC_LAST);
    let last_sync = library::jobs::sync_record_of(&last.display().to_string(), &app).unwrap_or(false)
        .then(|| std::fs::metadata(&last).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok())
        .flatten().map_or(Json::Null, |d| s(crate::web::local_stamp(d.as_secs() as i64)));
    st.push(("last_sync".into(), last_sync));
    st.push(("models".into(), obj(vec![("ready", Json::Bool(models_present() && super::tflib::found())), ("maest", Json::Bool(maest_present())),
                                       ("folder", s(models_dir().display().to_string()))])));
    let tools = ["ffmpeg", "rubberband"];
    st.push(("tools".into(), obj(tools.iter().map(|t| (*t, Json::Bool(tool(t).is_some()))).collect())));
    st.push(("mac".into(), Json::Bool(cfg!(target_os = "macos"))));
    let container = std::env::var("TRACK_ANALYZER_CONTAINER").as_deref() == Ok("1");
    st.push(("install_hint".into(), obj(tools.iter().map(|t| (*t, s(library::clipcore::install_hint(t)))).collect())));
    let winget = if cfg!(windows) { tool("winget") } else { None };
    let installer = |t: &str| installer(t, brew.is_some(), winget.is_some());
    st.push(("install".into(), obj(tools.iter().map(|t| (*t, installer(t))).collect())));

    say("reading Traktor's collection");
    let settings = tk::settings();
    let chosen = library::find::chosen_collection(&settings)?;
    let (mut tk_row, tk_files): (Row, Vec<String>) = match (|| -> Result<(Row, Vec<String>), Error> {
        let nml = tk::find_collection(None)?;
        let side = traktor_side(&nml)?;
        let mut r: Row = vec![("collection".into(), s(nml.display().to_string()))];
        r.extend(side.1);
        r.push(("newer".into(), opt_s(library::find::newer_collection(&settings)?)));
        r.push(("folders".into(), Json::Int(library::find::traktor_folders()? as i64)));
        r.push(("folder_note".into(), folder_note(&settings)?));
        let v = library::traktor::collection_version(&nml);
        let tested = library::traktor::TESTED_TRAKTOR.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(".");
        r.push(("version".into(), obj(vec![("traktor", opt_s(v.traktor)), ("format", opt_s(v.format)),
            ("untested", opt_s(v.untested.map(String::from))), ("tested_traktor", s(tested)),
            ("tested_formats", Json::List(library::traktor::TESTED_FORMATS.iter().map(|f| s(*f)).collect()))])));
        Ok((r, side.0))
    })() {
        Ok(x) => x,
        Err(e) => {
            let why = match (&e, system_exit(&e)) {
                (_, Some(m)) => {
                    if chosen.is_none() && !cfg!(target_os = "linux") {
                        let looked: Vec<String> = library::find::documents_dirs()?.iter().map(|d| crate::sub_path(d, "Native Instruments")).collect();
                        format!("Couldn't find it automatically (looked in {}). Choose it with Browse…, or paste its path.", looked.join(", "))
                    } else {
                        m
                    }
                }
                (Error::Io(io), _) => format!("Couldn't read Traktor's collection: {}", os_error_str(io)),
                (Error::Py(m), _) if m.starts_with("ValueError: ") || m.starts_with("UnicodeDecodeError: ") =>
                    format!("Couldn't read Traktor's collection: {}", m.split_once(": ").map_or("", |x| x.1)),
                _ => return Err(e),
            };
            (vec![("collection".into(), Json::Null), ("why".into(), s(why))], vec![])
        }
    };
    tk_row.push(("chosen".into(), opt_s(chosen)));

    say("looking for your DJ apps");
    // the other DJ app's library, for the sync's "from the other app" steps
    let other = if app == "rekordbox" { tk::find_collection(None) } else { rbsync::find(None) };
    let other_found = match other {
        Ok(_) => true,
        Err(e) if system_exit(&e).is_some() || matches!(e, Error::Io(_)) => false,
        Err(Error::Py(m)) if m.starts_with("ValueError") => false,
        Err(e) => return Err(e),
    };
    st.push(("traktor".into(), Json::Null)); // its place in the dict; filled in below
    st.push(("dj_app".into(), obj(vec![("app", s(app.clone())), ("name", s(app_name)),
        ("apps", obj(vec![("traktor", s("Traktor")), ("rekordbox", s("Rekordbox"))])), ("other_found", Json::Bool(other_found))])));
    let rb_db = if app == "rekordbox" {
        let (row, db) = rb_status()?;
        if let Some((_, Json::Object(o))) = st.iter_mut().find(|x| x.0 == "dj_app") {
            o.push(("rekordbox".into(), Json::Object(row)));
        }
        db
    } else {
        None
    };
    let native = home.join("collection.db");
    let mut counts = library::jobs::ScanCounts::default();
    if native.exists() {
        say("checking which tracks changed since their scan");
        let mut con = Con::open(&native).map_err(sql)?;
        counts = library::jobs::scan_counts(&mut con)?;
    }
    let scanned: std::collections::HashSet<&String> = counts.scanned.iter().collect();
    let tk_set: std::collections::HashSet<&String> = tk_files.iter().collect();
    let mut app_set: std::collections::HashSet<String> = tk_set.iter().map(|f| f.to_string()).collect();
    if let Some(db) = &rb_db {
        say("counting Rekordbox's tracks");
        app_set = match rb_files(db) {
            Ok(f) => f,
            Err(e) => {
                // e.g. master.db locked by a write: skip this poll's count
                host::log(&format!("Rekordbox track count skipped: {}", err_text(&e)));
                Default::default()
            }
        };
    }
    let not_scanned = tk_set.iter().filter(|f| !scanned.contains(*f)).count() as i64;
    let uncoloured = if native.exists() { uncoloured()?.iter().filter(|p| app_set.contains(*p)).count() as i64 } else { 0 };
    let mut left: Vec<String> = app_set.iter().filter(|f| !scanned.contains(f)).cloned().collect();
    let app_not = left.len() as i64;
    library::collection::sort_paths(&mut left, WIN)?; // the page's notice names the first few, the same ones each time
    let names = left.iter().take(5).map(|f| s(library::pathpy::basename(f, WIN))).collect();
    // the other way: scanned files the DJ app doesn't have (a folder's scan), which writes to it leave out. Not counted
    // when its library wasn't read (none chosen, or master.db locked this poll): every file would look missing
    let mut extra: Vec<String> = if app_set.is_empty() { vec![] } else { counts.scanned.iter().filter(|f| !app_set.contains(*f)).cloned().collect() };
    let not_in_app = extra.len() as i64;
    library::collection::sort_paths(&mut extra, WIN)?;
    let extra_names = extra.iter().take(5).map(|f| s(library::pathpy::basename(f, WIN))).collect();
    st.push(("scan".into(), obj(vec![("tracks", Json::Int(scanned.len() as i64)), ("errors", Json::Int(counts.errors)),
        ("hype", Json::Int(counts.hyped)), ("traktor_not_scanned", Json::Int(not_scanned)), ("app_not_scanned", Json::Int(app_not)),
        ("app_not_scanned_names", Json::List(names)),
        ("scanned_not_in_app", Json::Int(not_in_app)), ("scanned_not_in_app_names", Json::List(extra_names)), ("uncoloured", Json::Int(uncoloured)),
        ("app_tracks", Json::Int(app_set.len() as i64)), ("changed_since_scan", Json::Int(counts.changed)),
        ("traktor_tracks", Json::Int(tk_set.len() as i64))])));
    let stamp = |p: &Path| -> Json {
        std::fs::metadata(p).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(Json::Null, |d| s(crate::web::local_stamp(d.as_secs() as i64)))
    };
    // the model's file stamped before mode_status loads it (a 1.x .joblib then gets its .json)
    let own_c = bundle::saved(&colors::own_base())?.unwrap_or_else(colors::own_base);
    let (model_stamp, starter) = (stamp(&own_c), bundle::saved(&host::resources().join("starter/colors.joblib"))?.is_some());
    let cbs = colors::Bundles::read()?;
    let mut colours = vec![("model".to_string(), model_stamp), ("starter".into(), Json::Bool(starter)),
                           ("predicted".into(), Json::Int(counts.predicted)), ("switch".into(), colors::mode_status(&cbs)?)];
    let own_q = bundle::saved(&home.join("my_cues.json"))?.unwrap_or_else(|| home.join("my_cues.json"));
    let approved = if native.exists() { cue_plans()?.len() as i64 } else { 0 };
    let mut cues_st = vec![("model".to_string(), stamp(&own_q)),
                           ("starter".into(), Json::Bool(bundle::saved(&host::resources().join("starter/cues.joblib"))?.is_some())),
                           ("approved".into(), Json::Int(approved)), ("switch".into(), cues::switch(None)?)];

    say("your genre model");
    let genres = genre_status(&native)?;
    let mut grids_st = obj(vec![("checked", Json::Int(0)), ("off", Json::Int(0)), ("drift", Json::Int(0)), ("approved", Json::Int(0))]);
    // the chosen DJ app's library (cues.grids and the label counts read that one)
    let lib = if app == "rekordbox" { opt_s(rb_db.clone()) } else { jkey(&Json::Object(tk_row.clone()), "collection").cloned().unwrap_or(Json::Null) };
    if let Json::Str(lib) = &lib {
        say("counting your new colours and cues");
        match new_labels_pair(Path::new(lib)) {
            Ok((a, b)) => {
                colours.push(("new".into(), a));
                cues_st.push(("new".into(), b));
            }
            Err(e) => labels_skipped(e)?,
        }
        say("reticulating splines"); // a joke over the slowest real step: its true label takes over after 1.5 s
        let joke = steps.load(std::sync::atomic::Ordering::SeqCst);
        let (st2, id) = (steps.clone(), d.id());
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            if st2.load(std::sync::atomic::Ordering::SeqCst) == joke {
                crate::web::say_id(id, "checking the beat grids");
            }
        });
        let r = (|| -> Result<Json, Error> {
            let g = cues::cue_grids(None)?;
            let res = grids::results(None)?;
            let state = |w: &str| res.iter().filter(|(_, r)| jkey(r, "state") == Some(&s(w))).count() as i64;
            let approved = if native.exists() { grid_rows("grid_plan")?.len() as i64 } else { 0 };
            Ok(obj(vec![("tracks", Json::Int(cues::one_path_each(&g).len() as i64)), ("checked", Json::Int(res.len() as i64)),
                        ("off", Json::Int(state("off"))), ("drift", Json::Int(state("drift"))), ("approved", Json::Int(approved))]))
        })();
        match r {
            Ok(v) => grids_st = v,
            Err(e @ Error::Unsupported(_)) => return Err(e),
            Err(e) => host::log(&format!("Beat grid check status skipped: {}", err_text(&e))),
        }
    }
    say("finishing up");
    tk_row.push(("can_browse".into(), Json::Bool(can_browse(container))));
    let tk_coll = jkey(&Json::Object(tk_row.clone()), "collection").cloned().unwrap_or(Json::Null);
    // the one an undo puts back: its name to show, its path for the undo to send (`check_next_undo`)
    let undo_backup = match &tk_coll {
        _ if app == "rekordbox" => super::webwrite::offered_undo(true)?,
        Json::Str(_) => super::webwrite::offered_undo(false)?,
        _ => None,
    };
    let backup = opt_s(undo_backup.as_deref().map(|b| library::write::path_name(b).to_string()));
    tk::put(&mut st, "traktor", Json::Object(tk_row));
    st.push(("colours".into(), Json::Object(colours)));
    st.push(("cues".into(), Json::Object(cues_st)));
    st.push(("genres".into(), genres));
    st.push(("bpm".into(), super::bpmfit::status()?));
    st.push(("grids".into(), grids_st));
    st.push(("tags".into(), obj(vec![("tagged_files", Json::Int(counts.tagged))])));
    // the next-step strip (docs/UX.md B1): a write to the DJ app before this version left a backup or a sync's record
    let record = |f: &str| library::jobs::sync_record_of(&home.join(f).display().to_string(), &app);
    let wrote = super::webwrite::next_undo(app == "rekordbox").is_ok_and(|b| b.is_some()) || record(super::SYNC_LAST)? || record(super::COPY_LAST)?;
    st.push(("next_step".into(), super::webjobs::next_step(wrote)?));
    st.push(("traktor_backup".into(), backup));
    st.push(("undo_backup".into(), opt_s(undo_backup)));
    st.push(("backups".into(), if app == "rekordbox" { Json::Null } else { super::tidy::row() }));
    let views = library::jobs::tempo_views(&home.display().to_string())?;
    let lx = read_state(&home.join(LEXICON_STATE))?;
    st.push(("tempo".into(), obj(vec![("views", Json::List(views.into_iter().map(Json::Float).collect())),
        ("loaded", if truthy_opt(&tempo_st) { jfield(&tempo_st, "bpm").cloned().unwrap_or(Json::Null) } else { Json::Null }),
        ("loaded_app", if truthy_opt(&tempo_st) { s(app_label(jfield(&tempo_st, "app"))) } else { Json::Null }),
        ("lexicon_loaded", Json::Bool(truthy_opt(&lx)))])));
    st.push(("debug_log".into(), super::webjobs::debug_log_status()));
    told(&format!("Setup checks: done in {}", crate::debuglog::secs(began.elapsed())));
    Ok(Json::Object(st))
}

/// jobs.UNDO.
pub(super) const UNDO: [(&str, &str); 13] = [("update", "update_undo"), ("restamp", "traktor_undo"), ("tag", "untag"), ("traktor", "traktor_undo"), ("hype_traktor", "traktor_undo"),
    ("colors_apply", "traktor_undo"), ("colors_recolour", "traktor_undo"), ("colors_write_marked", "traktor_undo"),
    ("tempo_load", "tempo_native"), ("tempo_switch", "tempo_switch_undo"), ("sync", "sync_undo"), ("copy", "copy_undo"), ("names", "names_undo")];

/// str(OSError): "[Errno 2] No such file or directory: '…'" as Rust words it (the message without the type).
fn os_error_str(e: &std::io::Error) -> String {
    let t = crate::web::py_os_error(e);
    t.split_once(": ").map_or(t.clone(), |x| x.1.to_string())
}

/// web.can_browse(): the system has an open-file dialog (not in a container; Linux needs zenity or kdialog).
pub(super) fn can_browse(container: bool) -> bool {
    if container {
        return false;
    }
    if cfg!(target_os = "macos") || cfg!(windows) {
        return true;
    }
    let path = std::env::var("PATH").unwrap_or_default();
    ["zenity", "kdialog"].iter().any(|t| library::clipcore::which_in(t, &path).is_some())
}

/// jobs._traktor_side(nml): (the collection's files on disk, {missing, coloured, with_grid, cued}).
fn traktor_side(nml: &Path) -> Result<(Vec<String>, Row), Error> {
    let mut exts: Vec<String> = crate::media::AUDIO_EXTS.iter().map(|s| s.to_string()).collect();
    exts.sort();
    let (files, missing) = library::traktor::collection_tracks(nml, &exts)?;
    let n = nml.display().to_string();
    // as the scan: Traktor's own recordings and loops wherever they are, both apps' recordings and samples folders
    let skip = tk::left_out(Some(&n))?;
    let mut out = vec![];
    for f in files {
        let f = library::pathpy::path_str(&f, WIN)?;
        if !library::collection::sync_conflict(&f, WIN)? && !skip.iter().any(|d| library::collection::under(&f, d, WIN)) {
            out.push(f);
        }
    }
    let coloured = library::jobs::coloured_file(&n)?;
    let g = cues::cue_grids(Some(&n))?;
    let each = cues::one_path_each(&g);
    let cued = each.iter().filter(|(_, d)| d.cues.iter().filter(|c| !c.1).count() >= 3).count();
    Ok((out, vec![("missing".into(), Json::Int(missing as i64)), ("coloured".into(), Json::Int(coloured as i64)),
                  ("with_grid".into(), Json::Int(each.len() as i64)), ("cued".into(), Json::Int(cued as i64))]))
}

/// mygenres.status(): what was learned, how well, whether it can be used and whether it is.
fn genre_status(native: &Path) -> J {
    let b = bundle::load(&host::home().join("my_genres.json"))?;
    let nr = genretrain::saved_not_ready()?;
    let mode = my_genres_mode(nr.is_none())?;
    let chosen = bundle::setting("my_genres_mode")?.filter(|v| v.truthy()).unwrap_or(s("starter"));
    let mut out: Row = vec![("trained".into(), Json::Bool(b.is_some())), ("mode".into(), s(mode.clone())), ("chosen".into(), chosen),
        ("in_use".into(), Json::Bool(mode != "starter")), ("not_ready".into(), opt_s(nr)),
        ("min_total".into(), Json::Int(MY_GENRES_MIN_TOTAL as i64)), ("min_each".into(), Json::Int(MY_GENRES_MIN_EACH as i64)),
        ("tracks_with_yours".into(), Json::Int(0))];
    let Some(b) = b else { return Ok(Json::Object(out)) };
    let get = |k: &str| -> Result<Json, Error> { jkey(&b, k).map(bundle::plain).transpose().map(|v| v.unwrap_or(Json::Null)) };
    let source = get("source")?;
    out.push(("trained_at".into(), get("trained_at")?));
    out.push(("source".into(), source.clone()));
    let counts = get("counts")?;
    out.push(("counts".into(), if counts.truthy() { counts } else { Json::Object(vec![]) }));
    let kind = get("source_kind")?;
    out.push(("source_kind".into(), if kind.truthy() { kind } else if source.truthy() {
        obj(vec![("kind", s("folder")), ("folder", source.clone())])
    } else { Json::Null }));
    let report = match get("report")? {
        Json::Object(o) => o.into_iter().filter(|(k, _)| k != "saved_to").collect(),
        Json::Null => vec![],
        r if !r.truthy() => vec![],
        _ => return bad_value(),
    };
    out.push(("report".into(), Json::Object(report)));
    if native.exists() {
        let mut con = Con::open(native).map_err(sql)?;
        let have: Vec<String> = con.query("PRAGMA table_info(tracks)", &[]).map_err(sql)?.into_iter()
            .filter_map(|r| if let Value::Text(t) = &r[1] { Some(t.clone()) } else { None }).collect();
        if have.iter().any(|c| c == "trained_genre") {
            let r = con.query("SELECT COUNT(*) FROM tracks WHERE trained_genre IS NOT NULL", &[]).map_err(sql)?;
            tk::put(&mut out, "tracks_with_yours", value_json(&r[0][0]));
        }
    }
    Ok(Json::Object(out))
}

/// web.genres_from_traktor(): mygenres.traktor_choices(): Traktor's playlists and Genre field with track counts.
pub fn genres_traktor(_: &Ctx, _: &Query) -> J {
    let app = tk::app()?;
    let _seen = look_at_tracks(); // the genres and the playlists each ask about every track
    let built: std::collections::HashSet<String> = dj_rules()?.into_iter().map(|r| r.name.to_lowercase()).collect();
    let (field, lists) = if app == "rekordbox" {
        let rb = rb_source_or_exit()?;
        let f = rb_genre_field(&rb)?;
        (f, rb_playlists(&rb)?.into_iter().map(|p| (p.path, p.name, p.files)).collect::<Vec<_>>())
    } else {
        let mut exts: Vec<String> = crate::media::AUDIO_EXTS.iter().map(|s| s.to_string()).collect();
        exts.sort();
        let nml = tk::find_collection(None)?;
        let (g, m) = library::traktor::genre_field(&nml, &exts)?;
        let l = library::traktor::playlists(&nml, &exts)?.into_iter().map(|p| (p.path, p.name, p.files)).collect::<Vec<_>>();
        (( g.into_iter().collect::<Vec<_>>(), m as i64), l)
    };
    let state = host::home().join(tk::TEMPO_STATE);
    Ok(obj(vec![
        ("playlists", Json::List(lists.into_iter().map(|(path, name, files)| obj(vec![("path", s(path)), ("name", s(name)),
                                                                     ("tracks", Json::Int(files.len() as i64))])).collect())),
        ("genres", Json::List(field.0.into_iter().map(|(g, v)| {
            let b = built.contains(&g.to_lowercase());
            obj(vec![("genre", s(g)), ("tracks", Json::Int(v.len() as i64)), ("built_in", Json::Bool(b))])
        }).collect())),
        ("multi", Json::Int(field.1)),
        ("tempo_view_loaded", Json::Bool(library::mygenres::tempo_view_loaded(&state.to_string_lossy(), &app))),
        ("min_each", Json::Int(10)),
    ]))
}

/// web._try(fn): a tab's data, or the advice it would show ({error}) on SystemExit, ValueError, OSError or KeyError.
fn try_tab(r: J) -> J {
    match r {
        Ok(v) => Ok(v),
        Err(e) => {
            let m = match &e {
                Error::Io(io) => crate::web::py_os_error(io),
                Error::Decode(b, off) => crate::fail::decode_line(b, *off),
                Error::Py(m) => match m.strip_prefix("SystemExit: ") {
                    Some(x) => x.to_string(),
                    None => {
                        let ty = m.split(':').next().unwrap_or("");
                        if ty == "TypeError" || ty == "AttributeError" || !crate::web::caught_by_try(ty) {
                            return Err(e);
                        }
                        m.clone()
                    }
                },
                _ => return Err(e),
            };
            Ok(obj(vec![("error", s(m))]))
        }
    }
}

fn has_error(v: &Json) -> bool {
    jkey(v, "error").is_some()
}

fn q(v: &[(&str, &str)]) -> Query {
    Query(v.iter().map(|(k, x)| (k.to_string(), x.to_string())).collect())
}

/// web.snapshot(dirs, progress): the page with every tab's data inside, a self-contained read-only file.
pub fn snapshot(dirs: &[PathBuf], progress: &dyn Fn(&str)) -> Result<String, Error> {
    let ctx = Ctx { dirs: dirs.to_vec(), cancel: Default::default() };
    let libs = libraries(&ctx, &q(&[]))?;
    let ids: Vec<(String, Json)> = match jkey(&libs, "libraries") {
        Some(Json::List(l)) => l.iter().map(|x| (match jkey(x, "id") { Some(Json::Str(i)) => i.clone(), _ => String::new() },
                                                  jkey(x, "bpm").cloned().unwrap_or(Json::Null))).collect(),
        _ => vec![],
    };
    let (mut stats_d, mut tracks_d, mut hype_d, mut sugg_d) = (vec![], vec![], vec![], vec![]);
    for (lib, _) in &ids {
        progress(&format!("  snapshot: {lib}"));
        stats_d.push((lib.clone(), try_tab(stats(&ctx, &q(&[("lib", lib)])))?));
        let t = try_tab(tracks(&ctx, &q(&[("lib", lib)])))?;
        let mut h = vec![];
        for (k, kw) in [("most", None), ("least", Some("least")), ("gems", Some("gems"))] {
            let mut a = vec![("lib", lib.as_str())];
            if let Some(k) = kw {
                a.push((k, "1"));
            }
            h.push((k.to_string(), try_tab(hype(&ctx, &q(&a)))?));
        }
        hype_d.push((lib.clone(), Json::Object(h)));
        let mut sugg = vec![];
        {
            let _l = lib_lock();
            let mut con = lib_con(lib)?;
            for x in plist(&t, "tracks") {
                if jkey(&x, "type") != Some(&s("track")) {
                    continue;
                }
                let Some(Json::Str(p)) = jkey(&x, "path") else { continue };
                let r = try_tab(colledit::mix_suggestions(&mut con, p, 4.0, true, 30, &colors()))?;
                let v = if has_error(&r) { r } else {
                    let paths = plist(&r, "tracks").iter().map(|x| jkey(x, "path").cloned().unwrap_or(Json::Null)).collect();
                    obj(vec![("rule", jkey(&r, "rule").cloned().unwrap_or(Json::Null)), ("matches", jkey(&r, "matches").cloned().unwrap_or(Json::Null)),
                             ("paths", Json::List(paths))])
                };
                sugg.push((p.clone(), v));
            }
        }
        sugg_d.push((lib.clone(), Json::Object(sugg)));
        tracks_d.push((lib.clone(), t));
    }
    let mut tempo_d = vec![];
    for (_, bpm) in &ids {
        if let Some(b) = jnum(bpm).filter(|b| *b != 0.0) {
            let bs = format!("{b}");
            tempo_d.push((tt::fmt_g(b), try_tab(tempo_report(&ctx, &q(&[("bpm", &bs)])))?));
        }
    }
    let mut saved_d = vec![];
    let mut files_d = vec![];
    for f in saved_files(dirs, Some(&strips_library()?))? {
        if jkey(&f, "kind") == Some(&s("mix")) {
            let id = match jkey(&f, "id") { Some(Json::Str(i)) => i.clone(), _ => return bad_value() };
            files_d.push((id.clone(), saved_file(&ctx, &q(&[("id", &id)]))?));
            saved_d.push(f);
        }
    }
    let review = try_tab(colour_review(&ctx, &q(&[])))?;
    let explain = try_tab(colour_explain(&ctx, &q(&[])))?;
    let kept = try_tab(colour_kept(&ctx, &q(&[])))?;
    let mut cues_d = vec![];
    if let Some((_, t)) = tracks_d.iter().find(|(l, _)| l == "native") {
        for x in plist(t, "tracks") {
            if jkey(&x, "type") != Some(&s("track")) {
                continue;
            }
            let Some(Json::Str(p)) = jkey(&x, "path") else { continue };
            let r = try_tab(track_cues_of(p))?;
            if !has_error(&r) {
                cues_d.push((p.clone(), r));
            }
        }
    }
    let report = try_tab(mixes_report(&ctx, &q(&[])))?;
    let data = obj(vec![("made", s(crate::web::local_now())), ("libraries", libs), ("stats", Json::Object(stats_d)),
        ("tracks", Json::Object(tracks_d)), ("hype", Json::Object(hype_d)), ("suggest", Json::Object(sugg_d)),
        ("tempo", Json::Object(tempo_d)), ("saved", Json::List(saved_d)), ("files", Json::Object(files_d)),
        ("review", review), ("explain", explain), ("kept", kept), ("cues", Json::Object(cues_d)), ("mixes_report", report)]);
    let blob = pyjson::dumps_web(&data).replace("</", "<\\/");
    let page = crate::web::page_html()?;
    let at = "<script>\n\"use strict\";";
    Ok(page.replacen(at, &format!("<script>window.SNAPSHOT = {blob};</script>\n{at}"), 1))
}


#[cfg(test)]
mod tests {
    use super::*;

    /// tests/test_paths.py's lexicon_missing (docs/RUST-tests.md, 15-7e2): the files Lexicon has, as our databases
    /// write paths, so a Traktor file Lexicon lists in its own form isn't "missing" (web.rs's /api/lexicon/missing).
    #[test]
    fn lexicon_missing_reads_lexicons_forms() {
        let d = std::env::temp_dir().join(format!("djta-lexicon-missing-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let db = d.join("main.db");
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch("CREATE TABLE Track (location TEXT)").unwrap();
        // each in the form Lexicon really writes there
        let have = if cfg!(windows) { "C:/Users/me/Have.mp3" } else { "/Volumes/Macintosh HD/Users/me/Have.mp3" };
        c.execute("INSERT INTO Track VALUES (?)", [have]).unwrap();
        drop(c);
        let root = if cfg!(windows) { "C:\\Users\\me\\" } else { "/Users/me/" };
        let known = lexicon_known(&db).unwrap();
        let files = [format!("{root}Have.mp3"), format!("{root}Freestyler.m4a")];
        let miss: Vec<&String> = files.iter().filter(|f| !known.contains(&library::text::nfc(f))).collect();
        assert_eq!(miss, [&files[1]]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// test_jobs_rust.py's app_label and test_rekordbox_write.py's jobs_say_the_app: a job's name says the chosen
    /// app; Switch back names the app holding the view (none loaded: the chosen one).
    #[test]
    fn jobs_say_the_app() {
        let label = |a: &str| library::jobs::ACTIONS.iter().find(|x| x.0 == a).unwrap().1;
        let none = || Ok(None);
        let lab = |a: &str, app, view: &dyn Fn() -> Result<Option<Json>, Error>| label_with(a, label(a), app, view).unwrap();
        assert_eq!(lab("traktor", "Traktor", &none), "Genres, colours and smart playlists into Traktor"); // as Python
        assert_eq!(lab("traktor", "Rekordbox", &none), "Genres, colours and smart playlists into Rekordbox");
        assert_eq!(lab("hype_traktor", "Rekordbox", &none), "Hype into Rekordbox's Comment");
        assert_eq!(lab("tempo_native", "Rekordbox", &none), "Switch Rekordbox back to normal");
        let held = || Ok(Some(pyjson::loads(r#"{"app": "traktor", "collection": "/c.nml"}"#).unwrap()));
        assert_eq!(lab("tempo_native", "Rekordbox", &held), "Switch Traktor back to normal");
        assert_eq!(lab("copy", "Rekordbox", &none), "Copy Traktor into Rekordbox");
    }

    /// test_tools.py's install_buttons, the button half (the job's command: library/jobs.rs's install_jobs).
    #[test]
    fn install_buttons() {
        assert_eq!(installer("ffmpeg", true, false), s("Install with Homebrew"));
        let win = |x: &str| if cfg!(windows) { s(x) } else { Json::Null };
        assert_eq!(installer("ffmpeg", false, true), win("Install with winget"));
        assert_eq!(installer("rubberband", false, true), win("Install"));
        assert_eq!(installer("rubberband", false, false), win("Install"));
        assert_eq!(installer("ffmpeg", false, false), Json::Null); // the page shows the command instead
    }

    #[test]
    fn rekordbox_track_meta_rows() {
        // the optional columns' fields: numbers parsed, size in MB, date added cut to the day, empties dropped
        use library::rekordbox::Val;
        let t = |s: &str| Val::Text(s.into());
        let rows = vec![
            vec![("path", t("/m/a.mp3")), ("album", t("Alb")), ("genre", Val::Null), ("label", t("Lab")),
                 ("remixer", Val::Null), ("producer", Val::Null), ("org_artist", Val::Null), ("lyricist", Val::Null),
                 ("mix", t("")), ("comment", t("hi")), ("rating", Val::Int(4)), ("plays", t("12")),
                 ("added", t("2025-08-16 10:00:00")), ("released", Val::Int(2021)), ("track_no", Val::Int(3)),
                 ("bitrate", Val::Int(320)), ("sample_rate", Val::Int(44100)), ("size", Val::Int(2097152))],
            vec![("path", t("")), ("album", t("gone"))],
        ];
        let m = rb_meta_of(&rows).unwrap();
        let k = rbsync::norm("/m/a.mp3");
        assert_eq!(m.keys().collect::<Vec<_>>(), vec![&k]);
        let Json::Object(got) = &m[&k] else { panic!() };
        let mut got = got.clone();
        got.sort_by(|a, b| a.0.cmp(&b.0));
        let f = Json::Float;
        let mut want = vec![("album", s("Alb")), ("label", s("Lab")), ("comment", s("hi")), ("rating", f(4.0)),
                            ("plays", f(12.0)), ("added", s("2025-08-16")), ("released", s("2021")), ("track_no", f(3.0)),
                            ("bitrate", f(320.0)), ("sample_rate", f(44100.0)), ("size_mb", f(2.0))]
            .into_iter().map(|(k, v)| (k.to_string(), v)).collect::<Vec<_>>();
        want.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(got, want);
    }

    #[test]
    fn gmtime_stamps() {
        assert_eq!(gm_stamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(gm_stamp(1764514800), "2025-11-30T15:00:00Z");
    }

    #[test]
    fn sample_notes() {
        let n = |t: &str| sample_note(t).map(|m| (m.0, m.1, m.2, m.3, m.4, m.5));
        assert_eq!(n("Loop from A at 1 s.mp3 at 12.5 s, 7.5 s, 20 ms crossfade, edge fades, Traktor time"),
                   Some(("A at 1 s.mp3".into(), "12.5".into(), "7.5".into(), true, true, true)));
        assert_eq!(n("Loop from B.mp3 at 1 s, 2 s, edge fades"), Some(("B.mp3".into(), "1".into(), "2".into(), false, true, false)));
        assert_eq!(n("Loop from C.mp3 at 1 s, 2 s, Traktor time"), Some(("C.mp3".into(), "1".into(), "2".into(), false, false, true)));
        assert_eq!(n("Loop from D.mp3 at 1 s, 2 sx"), Some(("D.mp3".into(), "1".into(), "2".into(), false, false, false)));
        assert_eq!(n("Loop from  at 1 s, 2 s"), None);
        assert_eq!(n("Loop from E.mp3 at x s, 2 s"), None);
        assert_eq!(n("Loop from F\n.mp3 at 1 s, 2 s"), None);
        assert_eq!(n("loop from G.mp3 at 1 s, 2 s"), None);
    }

    #[test]
    fn paths_in_path_order() {
        let mut v: Vec<String> = ["/a/b", "/a b/c", "/a/a", "/A/z"].map(String::from).to_vec();
        library::collection::sort_paths(&mut v, false).unwrap();
        assert_eq!(v, ["/A/z", "/a/a", "/a/b", "/a b/c"]);
    }

    #[test]
    fn path_parts() {
        assert_eq!(path_name("/a/b/c.wav"), "c.wav");
        assert_eq!(path_name("a/"), "a");
        assert_eq!(path_stem("Mix.1.wav"), "Mix.1");
        assert_eq!(path_stem(".hidden"), ".hidden");
        assert_eq!(path_suffix("x.WAV"), ".WAV");
    }
}
