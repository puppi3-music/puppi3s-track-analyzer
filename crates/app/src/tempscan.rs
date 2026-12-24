//! tempo.scan and tempo.refresh (docs/RUST.md stage 15-4f): a tempo view's analysis. Every track of the normal scan
//! is stretched from its BPM (Traktor's where it has one) to the view's with Rubber Band (R2, analysis.STRETCH_ANALYSIS)
//! and analysed into the view's cache and database by worker processes of this binary (DJTA_WORKER=tempo, analyze.rs's
//! tempo-view run); then the view is refreshed (colors.rs `refresh_view`). A child of native.rs.

use super::*;
use std::collections::HashMap;

/// `tempo refresh`: tempo.refresh(bpm) and main's answer.
pub(super) fn refresh(ns: &Namespace, bpm: f64, say: &dyn Fn()) -> Result<Json, Error> {
    say();
    let bs = colors::Bundles::read()?;
    colors::refresh_view(bpm, &bs)?;
    Ok(Json::Object(vec![("bpm".into(), get(ns, "bpm").clone()),
                         ("refreshed".into(), Json::Str(view_home(bpm).display().to_string()))]))
}

/// A view row's (size, mtime, source_bpm), as scan's `known` holds them.
struct Known {
    size: Option<f64>,
    mtime: Option<f64>,
    source_bpm: Option<f64>,
}

/// The files' fingerprints for a view's scan.
struct Files;

impl library::scanloop::Sounds for Files {
    fn log(&mut self, m: &str) -> Result<(), Error> {
        host::log(m);
        Ok(())
    }

    fn prints(&mut self, paths: &[String]) -> Result<Vec<Option<String>>, Error> {
        scanhost::prints(paths)
    }
}

/// What a view's scan does with one track.
#[derive(Debug, PartialEq)]
enum Plan {
    /// its row and analysis are up to date
    Keep,
    /// only its tags or file date changed, the sound is the same: the row's size and date
    Touch,
    /// new, or changed on disk
    New,
    /// its file was replaced by one with another sound: its saved analysis is of the old one
    Replaced,
    /// its BPM changed: its saved analysis is of the wrong stretch
    Retempo,
    /// the row is there, its analysis isn't saved in this version's cache (VIEW_STRETCH or CACHE_VERSION changed, or
    /// the scan that began again for that was stopped): its genres, colour and hype come from the cache, so a row
    /// alone isn't done
    Stale,
}

/// What to do with a track stretched from `src` BPM, its file's size and date `now`, its row `k` in the view;
/// `sound`: whether a file with a new size or date still sounds as its row says (None: can't be told; the length and
/// BPM alone took a replaced file for the old one, docs/notes/bugs.md); `cached`: the view's cache has its whole analysis,
/// in the version used now (`Cache::whole`, which finds one of the same length under an older key: asked last).
fn plan(k: Option<&Known>, now: (f64, f64), src: f64, rescan: bool, sound: Option<bool>, cached: impl FnOnce() -> Result<bool, Error>)
        -> Result<Plan, Error> {
    let Some(k) = k.filter(|_| !rescan) else { return Ok(Plan::New) };
    let stat_changed = (k.size, k.mtime) != (Some(now.0), Some(now.1));
    let same_bpm = k.source_bpm.is_some_and(|s| s != 0.0 && (s - src).abs() <= 0.05);
    if stat_changed && sound == Some(false) {
        return Ok(Plan::Replaced);
    }
    Ok(match (stat_changed, same_bpm) {
        (true, false) => Plan::New,
        (false, false) => Plan::Retempo,
        (true, true) => if sound == Some(true) && cached()? { Plan::Touch } else { Plan::New },
        (false, true) => if cached()? { Plan::Keep } else { Plan::Stale },
    })
}

/// tempo.scan's default: max(1, min(5, (os.cpu_count() or 4) // 2)).
fn pool_workers() -> usize {
    (std::thread::available_parallelism().map_or(4, |n| n.get()) / 2).clamp(1, 5)
}

/// scan's line on the tempo change: "N tracks, played at B BPM: tempo change +a% to +b% (median +m%). <left>". With
/// no track to stretch, without the change (Python's min() of nothing raised ValueError: docs/notes/bugs.md).
fn tempo_line(bpm: f64, src: &[i64], left: &str) -> String {
    let g = tt::fmt_g(bpm);
    if src.is_empty() {
        return format!("0 tracks, played at {g} BPM. {left}");
    }
    let pct: Vec<f64> = src.iter().map(|b| 100.0 * (bpm / *b as f64 - 1.0)).collect();
    let (lo, hi) = pct.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, z), x| (a.min(*x), z.max(*x)));
    format!("{} tracks, played at {g} BPM: tempo change {}% to {}% (median {}%). {left}", src.len(), signed0(lo), signed0(hi),
            signed0(median(&pct)))
}

/// A worker's job: [path, source BPM, view BPM, own BPM, the ratio the cache's recovery divides the file's length by].
/// The ratio is this run's stretch, view BPM / source BPM (Python's in-process run used the view's previous source
/// BPM, so a file whose tags and Traktor BPM both changed got its old tempo's analysis back: docs/notes/bugs.md).
fn job(p: &str, src: i64, bpm: f64, own: Json) -> Json {
    Json::List(vec![Json::Str(p.into()), Json::Int(src), Json::Float(bpm), own, Json::Float(bpm / src as f64)])
}

/// `{x:+.0f}`
fn signed0(x: f64) -> String {
    format!("{x:+.0}")
}

/// np.median of a list that isn't empty.
fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}

/// str() of a row value in the progress line.
fn shown(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Int(i) => i.to_string(),
        Value::Real(f) => pyjson::float_repr(*f),
        Value::Text(s) => s.clone(),
        _ => String::new(),
    }
}

/// s[:n], in characters.
fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// `tempo scan --all`: every view there is, lowest tempo first; stopped (Ctrl-C, the page's Stop), not on to the next.
pub(super) fn scan_all(ns: &Namespace) -> Result<Json, Error> {
    let mut views = library::jobs::tempo_views(&host::home().display().to_string())?;
    views.sort_by(f64::total_cmp);
    if views.is_empty() {
        return tk::exit("No tempo view scanned yet. Run: dj-track-analyzer tempo scan --bpm 145");
    }
    let mut out = vec![];
    for (i, &bpm) in views.iter().enumerate() {
        out.push(scan(ns, bpm, &|| host::log(&format!("Tempo view {} of {}, every track stretched to {} BPM ({})", i + 1, views.len(),
                                                      tt::fmt_g(bpm), view_home(bpm).display())))?);
        if crate::workers::STOP.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }
    }
    Ok(Json::Object(vec![("views".into(), Json::List(out))]))
}

/// One counted look at these tracks' files, for the loop after it: their sizes and dates, many at a time.
fn look<T>(src: &[(String, T)]) -> library::ondisk::Look {
    library::ondisk::look_counted(&src.iter().map(|(p, _)| vec![p.clone()]).collect::<Vec<_>>(), "checking which files are new or changed")
}

/// `tempo scan`: tempo.scan(bpm, workers, rescan, nml) and its answer.
pub(super) fn scan(ns: &Namespace, bpm: f64, say: &dyn Fn()) -> Result<Json, Error> {
    say();
    if !models_present() {
        return tk::exit("Style models missing. Run `dj-track-analyzer setup` first.");
    }
    let use_maest = !matches!(std::env::var("TRACK_ANALYZER_MAEST").as_deref(), Ok("0" | "false" | "no"));
    if use_maest && !maest_present() {
        host::log("MAEST isn't downloaded, so genres will use the EffNet model only (less accurate). \
                   Run `dj-track-analyzer setup` to add it, or set TRACK_ANALYZER_MAEST=0 to silence this.");
    }
    webmedia::rubberband()?; // installed and new enough, before any work
    let rescan = truthy(ns, "rescan");
    let workers_arg = match get(ns, "workers") { Json::Null => None, Json::Int(i) => Some(*i), _ => return internal() };
    let (nr, by) = native_rows()?;
    // Traktor's BPM (maybe corrected by hand) wins, as in `scan`
    let (info, note) = scanhost::traktor_info(&mut Con::open(&db_path()).map_err(sql)?, opt_str(ns, "nml")?.as_deref())?;
    if let Some(m) = note {
        host::log(&m);
    }
    let tk_info: HashMap<String, (Value, Value)> = info.into_iter().map(|(p, b, c)| (p, (b, c))).collect();
    let mut src: Vec<(String, i64)> = vec![];
    for (p, &i) in &by {
        let tb = tk_info.get(p).map_or(Value::Null, |x| x.0.clone());
        let mut b = None;
        for v in [tb, nr.at(i, "traktor_bpm"), nr.at(i, "bpm")] {
            if truthy_v(&v) {
                b = vnum(&v)?;
                break;
            }
        }
        if let Some(b) = b {
            let Some(r) = library::tempo::round_bpm(Some(b)) else { return bad_value() };
            src.push((p.clone(), r));
        }
    }
    src.sort_by(|a, b| a.0.cmp(&b.0));
    let src_of: HashMap<&str, i64> = src.iter().map(|(p, b)| (p.as_str(), *b)).collect();
    let mut con = view_db(bpm)?;
    let mut known: HashMap<String, Known> = HashMap::new();
    for r in con.query("SELECT path, size, mtime, source_bpm FROM tracks WHERE error IS NULL OR error LIKE 'tags:%'", &[]).map_err(sql)? {
        let Value::Text(p) = &r[0] else { return bad_value() };
        known.insert(p.clone(), Known { size: vnum(&r[1])?, mtime: vnum(&r[2])?, source_bpm: vnum(&r[3])? });
    }
    let mut gone = vec![];
    for r in con.query("SELECT path FROM tracks", &[]).map_err(sql)? {
        let Value::Text(p) = &r[0] else { return bad_value() };
        if !src_of.contains_key(p.as_str()) {
            gone.push(p.clone());
        }
    }
    if !gone.is_empty() {
        for p in &gone {
            con.execute("DELETE FROM tracks WHERE path=?", &[Value::Text(p.clone())]).map_err(sql)?;
        }
        con.commit().map_err(sql)?;
        host::log(&format!("Removed {} tracks that are no longer in your normal scan", gone.len()));
    }
    let mut cache = colors::Cache::view(bpm, colors::view_stretch(&mut con, bpm)?);
    let sounds = if rescan {
        library::scanloop::ensure_prints(&mut con)?;
        HashMap::new()
    } else {
        let (mut same, mut changed) = (vec![], vec![]);
        let _seen = look(&src);
        for (p, _) in &src {
            if let (Some(k), Some((size, mtime))) = (known.get(p), library::collection::stat_looked(p)) {
                let l = if (k.size, k.mtime) == (Some(size as f64), Some(mtime as f64)) { &mut same } else { &mut changed };
                l.push(p.clone());
            }
        }
        let normal = library::scanloop::valid_prints(&mut Con::open(&db_path()).map_err(sql)?)?;
        library::scanloop::same_sounds(&mut con, &mut Files, &same, &changed, &normal)?
    };
    let (mut todo, mut retempo, mut replaced, mut recovered, mut stale) = (vec![], vec![], vec![], 0, 0);
    let seen = look(&src);
    for (p, b) in &src {
        let Some((size_i, mtime_i)) = library::collection::stat_looked(p) else { continue };
        let what = plan(known.get(p), (size_i as f64, mtime_i as f64), *b as f64, rescan, sounds.get(p).copied(), || cache.whole(p))?;
        match what {
            Plan::Keep => continue,
            Plan::Touch => {
                con.execute("UPDATE tracks SET size=?, mtime=? WHERE path=?", &[Value::Int(size_i), Value::Int(mtime_i),
                                                                                    Value::Text(p.clone())]).map_err(sql)?;
                recovered += 1;
                continue;
            }
            Plan::New => {}
            Plan::Replaced => replaced.push(p.clone()),
            Plan::Retempo => retempo.push(p.clone()),
            Plan::Stale => stale += 1,
        }
        todo.push(p.clone());
    }
    drop(seen);
    con.commit().map_err(sql)?;
    if recovered > 0 {
        host::log(&format!("{recovered} files changed on disk (tags or sync) but have the same audio; kept their analysis"));
    }
    let pruned = cache.prune()?; // the view's cache; before the workers start
    if pruned > 0 {
        host::log(&format!("Dropped {pruned} view cache entries nothing can use any more (old versions, gone files, replaced keys)"));
    }
    if rescan {
        retempo = todo.clone();
    }
    for l in [&retempo, &replaced] {
        if !l.is_empty() {
            cache.forget(l)?;
        }
    }
    drop(cache);
    let mut why = vec![];
    if !retempo.is_empty() && !rescan {
        why.push(format!("{} because their BPM changed", retempo.len()));
    }
    if !replaced.is_empty() {
        why.push(format!("{} because their file has another sound now", replaced.len()));
    }
    if stale > 0 {
        why.push(format!("{stale} because their saved analysis is missing or from an older version"));
    }
    let left = format!("{} already analysed, {} to go{}", src.len() - todo.len(), todo.len(),
                       if why.is_empty() { String::new() } else { format!(" ({})", why.join(", ")) });
    host::log(&tempo_line(bpm, &src.iter().map(|x| x.1).collect::<Vec<_>>(), &left));
    let t0 = std::time::Instant::now();
    let (mut done, mut errors) = (0i64, 0i64);
    if !todo.is_empty() {
        let w = workers_arg.unwrap_or_else(|| library::memory::fit_workers(pool_workers()) as i64).min(todo.len() as i64).max(1) as usize;
        host::log(&format!("Using {w} worker{}. Ctrl-C stops safely; run the same command to resume.\n", if w > 1 { "s" } else { "" }));
        // Longest first: a long track started last would leave the other workers idle at the end
        let dur = |p: &String| by.get(p).and_then(|&i| vnum(&nr.at(i, "duration_sec")).ok().flatten()).filter(|d| *d != 0.0).unwrap_or(0.0);
        todo.sort_by(|a, b| dur(b).total_cmp(&dur(a)));
        let jobs: Vec<Json> = todo.iter().map(|p| {
            let s = src_of[p.as_str()];
            let own = by.get(p).map_or(Json::Null, |&i| match nr.at(i, "bpm") {
                Value::Int(n) => Json::Int(n),
                Value::Real(f) => Json::Float(f),
                _ => Json::Null,
            });
            job(p, s, bpm, own)
        }).collect();
        let mut base = colors::Cache::normal();
        let mut vc = colors::Cache::view(bpm, HashMap::new());
        let rules = dj_rules()?;
        let mut classes: colors::Classes = None;
        let n = todo.len();
        crate::workers::STOP.store(false, std::sync::atomic::Ordering::SeqCst);
        crate::workers::catch_ctrl_c();
        let finished = pool(&jobs, w, |j| -> Result<(), Error> {
            if let Some(Json::Str(m)) = jget(&j, "fatal") {
                return tk::exit(m);
            }
            let mut row = scanhost::row_of(&j)?;
            done += 1;
            let path = match row.get("path") { Value::Text(p) => p, _ => return bad_value() };
            if !truthy_v(&row.get("error"))
                && let Some(cols) = colors::view_genres(&mut vc, &mut base, &path, bpm, &rules, &mut classes)?
            {
                for (c, v) in cols {
                    match row.0.iter_mut().find(|x| x.0 == c) {
                        Some(x) => x.1 = v,
                        None => row.0.push((c.into(), v)),
                    }
                }
            }
            let ni = by.get(&path).copied();
            let camelot = tk_info.get(&path).map(|x| x.1.clone()).filter(truthy_v)
                .unwrap_or_else(|| ni.map_or(Value::Null, |i| nr.at(i, "traktor_camelot")));
            let colour = ni.map_or(Value::Null, |i| nr.at(i, "traktor_color"));
            for (c, v) in [("traktor_bpm", Value::Real(bpm)), ("traktor_camelot", camelot), ("traktor_color", colour)] {
                match row.0.iter_mut().find(|x| x.0 == c) {
                    Some(x) => x.1 = v,
                    None => row.0.push((c.into(), v)),
                }
            }
            let source_bpm = row.get("source_bpm");
            let mut cols: Vec<(String, Value)> = row.0.iter().filter(|x| x.0 != "source_bpm").cloned().collect();
            library::collection::save_row(&mut con, &mut cols).map_err(|e| Error::Py(format!("{e:?}")))?;
            con.execute("UPDATE tracks SET source_bpm=? WHERE path=?", &[source_bpm.clone(), Value::Text(path.clone())]).map_err(sql)?;
            con.commit().map_err(sql)?;
            let err = row.get("error");
            if truthy_v(&err) {
                errors += 1;
            } else if let Err(e) = library::scanloop::save_prints(&mut con, &mut Files, std::slice::from_ref(&path))
                && !crate::workers::stopped() // stopped meanwhile: the next scan saves it
            {
                return Err(e);
            }
            let rate = done as f64 / t0.elapsed().as_secs_f64().max(1e-6);
            let eta = if rate != 0.0 { (n as f64 - done as f64) / rate } else { 0.0 };
            let was = match ni {
                Some(i) if truthy_v(&nr.at(i, "genre")) => library::collection::multi_genre(&|c| nr.at(i, c))?.unwrap_or_default(),
                _ => "-".into(),
            };
            let now = if truthy_v(&row.get("genre")) {
                library::collection::multi_genre(&|c| row.get(c))?.unwrap_or_default()
            } else if truthy_v(&err) {
                shown(&err)
            } else {
                "-".into()
            };
            let b = row.get("bpm");
            let name = Path::new(&path).file_name().map_or(String::new(), |x| x.to_string_lossy().into_owned());
            host::progress(done as usize, n as usize, eta);
            host::log(&format!("[{done}/{n}  ~{} left] {:40} {:>6} → {:>5}  {:24} → {}", analysis::fmt_time(eta), cut(&name, 40),
                               shown(&source_bpm), if truthy_v(&b) { shown(&b) } else { "-".into() }, cut(&was, 24), cut(&now, 40)));
            Ok(())
        });
        // Ctrl-C ends the run again from here (as Python's, past its pool)
        crate::workers::release_ctrl_c();
        if !finished? {
            host::log(&format!("\nStopped. {done} tracks saved; run the same command to continue."));
        }
    }
    drop(con);
    let bs = colors::Bundles::read()?;
    colors::refresh_view(bpm, &bs)?;
    let mut con = view_db(bpm)?;
    let total = match con.query("SELECT COUNT(*) FROM tracks", &[]).map_err(sql)?.first().map(|r| r[0].clone()) {
        Some(Value::Int(n)) => n,
        _ => return bad_value(),
    };
    let mut out = vec![("bpm".into(), Json::Float(bpm)), ("tracks".into(), Json::Int(total)),
                       ("data".into(), Json::Str(view_home(bpm).display().to_string()))];
    if !todo.is_empty() {
        let minutes = analysis::np::py_round(t0.elapsed().as_secs_f64() / 60.0, 1);
        out.push(("this_run".into(), Json::Object(vec![("analysed".into(), Json::Int(done)), ("errors".into(), Json::Int(errors)),
                                                        ("minutes".into(), Json::Float(minutes))])));
    }
    Ok(Json::Object(out))
}

/// The jobs on `w` worker processes (one: here, in order), each answer to `each`; Ok(false) when Ctrl-C stopped it.
#[cfg(feature = "tf")]
fn pool(jobs: &[Json], w: usize, each: impl FnMut(Json) -> Result<(), Error>) -> Result<bool, Error> {
    crate::workers::imap_unordered("tempo", jobs, w, each).map(|f| f && !crate::workers::stopped())
}

#[cfg(not(feature = "tf"))]
fn pool(_jobs: &[Json], _w: usize, _each: impl FnMut(Json) -> Result<(), Error>) -> Result<bool, Error> {
    not_built("TensorFlow")
}

/// tempo._scan_one(job), the worker's job: [path, source BPM, view BPM, own BPM or None, the recovery's ratio] → the
/// row with its source_bpm, or {path, fatal} when Rubber Band can't run at all (the same for every track).
#[cfg(feature = "tf")]
pub fn tempo_job(j: &Json) -> Json {
    let (path, src, bpm, own, ratio) = match j {
        Json::List(l) if l.len() == 5 => (match &l[0] { Json::Str(s) => s.clone(), _ => String::new() }, jnum(&l[1]).unwrap_or(0.0),
                                          jnum(&l[2]).unwrap_or(0.0), jnum(&l[3]), jnum(&l[4]).unwrap_or(1.0)),
        _ => (String::new(), 0.0, 0.0, None, 1.0),
    };
    let v = super::analyze::View { bpm, src, own: own.filter(|b| *b != 0.0), ratio };
    let got = scanhost::analysed(&path, Some(bpm), Some(&v));
    if let Err(m) = &got
        && let Some(m) = m.strip_prefix("SystemExit: ")
    {
        return Json::Object(vec![("path".into(), Json::Str(path)), ("fatal".into(), Json::Str(m.into()))]);
    }
    let mut row = scanhost::job_row(&path, &got);
    if let Json::Object(o) = &mut row {
        o.push(("source_bpm".into(), match &j { Json::List(l) => l[1].clone(), _ => Json::Null }));
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tempo_line_like_python_and_without_tracks() {
        // Python: f"{x:+.0f}" rounds the exact binary value half to even; np.median averages the middle two
        assert_eq!((signed0(2.5), signed0(3.5), signed0(-0.4), signed0(0.0)), ("+2".into(), "+4".into(), "-0".into(), "+0".into()));
        assert_eq!(tempo_line(145.0, &[126, 130, 145, 140], "4 already analysed, 0 to go"),
                   "4 tracks, played at 145 BPM: tempo change +0% to +15% (median +8%). 4 already analysed, 0 to go");
        // Python raised ValueError (min() of an empty list) when no track had a BPM
        assert_eq!(tempo_line(145.0, &[], "0 already analysed, 0 to go"), "0 tracks, played at 145 BPM. 0 already analysed, 0 to go");
    }

    /// A row alone isn't done: its analysis must be in the cache, in the version used now (docs/notes/bugs.md).
    #[test]
    fn a_row_without_its_analysis_is_done_again() {
        let k = |source_bpm| Known { size: Some(9.0), mtime: Some(5.0), source_bpm };
        let p = |k: Option<&Known>, now, rescan, cached| plan(k, now, 128.0, rescan, Some(true), || Ok(cached)).unwrap();
        let (row, same) = (k(Some(128.0)), (9.0, 5.0));
        assert_eq!(p(Some(&row), same, false, true), Plan::Keep);
        assert_eq!(p(Some(&row), same, false, false), Plan::Stale);
        assert_eq!(p(Some(&row), (9.0, 6.0), false, true), Plan::Touch);
        assert_eq!(p(Some(&row), (9.0, 6.0), false, false), Plan::New);
        for other in [k(Some(126.0)), k(Some(0.0)), k(None)] {
            assert_eq!(p(Some(&other), same, false, true), Plan::Retempo);
            assert_eq!(p(Some(&other), (9.0, 6.0), false, true), Plan::New);
        }
        assert_eq!(p(Some(&row), same, true, true), Plan::New); // --rescan
        assert_eq!(p(None, same, false, true), Plan::New);
    }

    /// The same length and BPM aren't the same audio: a replaced file's saved analysis isn't asked for (asking moves it to
    /// the new file's key), and one that can't be told is done again.
    #[test]
    fn a_replaced_file_is_not_the_same_audio() {
        let k = Known { size: Some(9.0), mtime: Some(5.0), source_bpm: Some(128.0) };
        let p = |now, src, sound| plan(Some(&k), now, src, false, sound, || panic!("asked the cache")).unwrap();
        for now in [(9.0, 6.0), (10.0, 5.0)] {
            assert_eq!((p(now, 128.0, Some(false)), p(now, 126.0, Some(false))), (Plan::Replaced, Plan::Replaced));
            assert_eq!(p(now, 128.0, None), Plan::New);
        }
    }

    #[test]
    fn recovery_ratio_is_this_runs_stretch() {
        // a track whose BPM moved 126 → 128: its view analysis may only come back for a 145/128 stretch, never 145/126
        let j = job("/m/a.mp3", 128, 145.0, Json::Int(127));
        let Json::List(l) = j else { panic!() };
        assert_eq!(l[4], Json::Float(145.0 / 128.0));
        assert_eq!(l[1], Json::Int(128));
    }
}
