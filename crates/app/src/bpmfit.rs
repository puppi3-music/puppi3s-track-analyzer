//! Our own BPM of a scanned track: Essentia's, or (the default) the one that fits the whole track near it
//! (dsp::bpmfit). A row whose BPM was fitted has Essentia's in `bpm_essentia`, so a track without one still waits for
//! the fit and the Setup switch can put Essentia's back. A child of native.rs.

use super::*;

/// settings.json: "essentia", or no value for the fitted BPM.
const SETTING: &str = "bpm_mode";
/// The rows a fit is for: tracks (not mixes) with a BPM of ours.
const TRACKS: &str = "type='track' AND (error IS NULL OR error LIKE 'tags:%') AND bpm > 0";

/// Whether tracks get the fitted BPM.
pub(super) fn on() -> Result<bool, Error> {
    Ok(bundle::setting(SETTING)? != Some(Json::Str("essentia".into())))
}

/// For the Setup tab: {mode: "fitted" | "essentia", fitted: tracks with the fitted BPM, waiting: those without}.
pub(super) fn status() -> Result<Json, Error> {
    let (mut fitted, mut waiting) = (0, 0);
    if db_path().exists() {
        let rows = db()?.query(&format!("SELECT COUNT(bpm_essentia), COUNT(*) FROM tracks WHERE {TRACKS}"), &[]).map_err(sql)?;
        if let Some([Value::Int(f), Value::Int(n)]) = rows.first().map(Vec::as_slice) {
            (fitted, waiting) = (*f, n - f);
        }
    }
    Ok(Json::Object(vec![("mode".into(), Json::Str(if on()? { "fitted" } else { "essentia" }.into())),
                         ("fitted".into(), Json::Int(fitted)), ("waiting".into(), Json::Int(waiting))]))
}

/// The Setup tab's switch. "essentia" puts Essentia's BPMs back at once; with "fitted" the next scan fits them.
pub(super) fn set_mode(mode: &str) -> Result<Json, Error> {
    if !["fitted", "essentia"].contains(&mode) {
        return Err(Error::Py("ValueError: mode must be one of fitted, essentia".into()));
    }
    let v = (mode == "essentia").then(|| Json::Str(mode.into()));
    store::settings::save(&tk::settings(), SETTING, v).map_err(un)?;
    if mode == "essentia" && db_path().exists() {
        put_back(&mut db()?)?;
    }
    status()
}

/// Essentia's BPM back on every fitted row, and the genres again where that changed the BPM they go by.
fn put_back(con: &mut Con) -> Result<(), Error> {
    let changed: Vec<String> = con.query("SELECT path FROM tracks WHERE bpm_essentia IS NOT NULL AND bpm_essentia != bpm \
                                          AND traktor_bpm IS NULL", &[]).map_err(sql)?
        .into_iter().filter_map(|mut r| match r.pop() { Some(Value::Text(p)) => Some(p), _ => None }).collect();
    con.execute("UPDATE tracks SET bpm=bpm_essentia, bpm_essentia=NULL WHERE bpm_essentia IS NOT NULL", &[]).map_err(sql)?;
    con.commit().map_err(sql)?;
    regenre_at_new_bpm(con, &changed)
}

/// A scan's step: the fit for the tracks that don't have it yet (only decoded, no models), then the genres of those whose
/// BPM changed and that your DJ app has no BPM for. With the switch on Essentia's: any fitted BPM left goes back.
pub(super) fn catch_up(con: &mut Con, workers: Option<i64>) -> Result<(), Error> {
    if !on()? {
        return put_back(con);
    }
    if !crate::media::HAS_DECODER || crate::workers::stopped() {
        return Ok(());
    }
    let todo: Vec<Json> = con.query(&format!("SELECT path, bpm FROM tracks WHERE {TRACKS} AND bpm_essentia IS NULL ORDER BY path"), &[])
        .map_err(sql)?.into_iter()
        .filter_map(|r| match (&r[0], vnum(&r[1])) {
            (Value::Text(p), Ok(Some(b))) if library::ondisk::exists(p) => Some(Json::List(vec![Json::Str(p.clone()), Json::Float(b)])),
            _ => None,
        }).collect();
    if todo.is_empty() {
        return Ok(());
    }
    let n = todo.len();
    host::log(&format!("{n} track{} to fit the BPM to (once; no other analysis)", if n == 1 { "" } else { "s" }));
    let cpus = std::thread::available_parallelism().map_or(4, |n| n.get() as i64);
    let workers = workers.unwrap_or((cpus - 2).max(1)).min(n as i64).max(1) as usize;
    let t0 = std::time::Instant::now();
    let (mut done, mut errors, mut moved, mut changed) = (0usize, 0usize, 0usize, vec![]);
    crate::workers::catch_ctrl_c();
    let finished = crate::workers::imap_unordered("bpm", &todo, workers, |r| -> Result<(), Error> {
        done += 1;
        let path = match field(&r, "path") { Some(Json::Str(p)) => p.clone(), _ => String::new() };
        let info = match (field(&r, "bpm").map(jnum), field(&r, "found").map(jnum)) {
            (Some(Some(bpm)), Some(Some(found))) => {
                // the row as it was read: one analysed again or deleted meanwhile is left alone
                con.execute("UPDATE tracks SET bpm=?, bpm_essentia=? WHERE path=? AND bpm=? AND bpm_essentia IS NULL",
                            &[Value::Real(bpm), Value::Real(found), Value::Text(path.clone()), Value::Real(found)]).map_err(sql)?;
                con.commit().map_err(sql)?;
                if bpm == found {
                    format!("{bpm}")
                } else {
                    moved += 1;
                    changed.push(path.clone());
                    format!("{found} → {bpm}")
                }
            }
            _ => {
                errors += 1;
                match field(&r, "error") { Some(Json::Str(e)) => e.clone(), _ => "no BPM".into() }
            }
        };
        let rate = done as f64 / t0.elapsed().as_secs_f64().max(1e-6);
        let name: String = Path::new(&path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()
            .chars().take(50).collect();
        host::progress(done, n, (n - done) as f64 / rate);
        host::log(&format!("[{done}/{n}  ~{} left] {name:<50} {info}", analysis::fmt_time((n - done) as f64 / rate)));
        Ok(())
    });
    // also after a stop or an error: the BPMs saved by then are no change to a later scan
    let mut own = vec![];
    for p in changed {
        let r = con.query("SELECT traktor_bpm FROM tracks WHERE path=?", &[Value::Text(p.clone())]).map_err(sql)?;
        if r.first().is_some_and(|r| r[0] == Value::Null) {
            own.push(p);
        }
    }
    let genres = regenre_at_new_bpm(con, &own);
    if finished? {
        host::log(&format!("BPM fitted to {} of {n} track{}: {moved} changed", done - errors, if n == 1 { "" } else { "s" }));
    } else {
        host::log(&format!("\nStopped. {} tracks saved; run the same command to continue.", done - errors));
    }
    genres
}
