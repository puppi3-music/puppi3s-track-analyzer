//! The tray icon (crates/starter/src/tray.rs: the installed app's, and the one beside a zip's launcher), the server's side: what it shows, its switch on the
//! Setup tab and the page's one hello. The icon asks every 2 s, so an answer reads settings.json and nothing else.

use super::webjobs::now_running;
use super::webread::{obj, s};
use super::webwrite::{get, value_err};
use super::*;
use crate::web::{Ctx, Query};
use std::sync::Mutex;
use std::time::{Duration, Instant};

type J = Result<Json, Error>;
type Body = [(String, Json)];

/// false: the icon is hidden (left out when shown)
const SHOWN: &str = "tray_icon";
/// true: the page has said where the icon is
const MET: &str = "tray_icon_met";

/// When the icon last asked.
static ASKED: Mutex<Option<Instant>> = Mutex::new(None);

fn is(key: &str, on: bool) -> Result<bool, Error> {
    Ok(matches!(bundle::setting(key)?, Some(Json::Bool(b)) if b == on))
}

/// GET /api/tray-icon, the icon's own question: {show, busy, line, ask, debug: the debug log is on, pid: this process, log: the file its lines are saved in, "" when they aren't}. `?page=1`, the page's: {there: an icon asked
/// lately (started with --no-open, or without a launcher, there's none; a Linux desktop that shows no icons, `?seen=0`, counts as none), show, met}.
pub fn status(_: &Ctx, q: &Query) -> J {
    // settings.json being written, or damaged (the page says so): the icon stays rather than leave without a Quit
    let show = !is(SHOWN, false).unwrap_or(false);
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if q.get("page").is_some() {
        let there = asked.is_some_and(|t| t.elapsed() < Duration::from_secs(20));
        return Ok(obj(vec![("there", Json::Bool(there)), ("show", Json::Bool(show)), ("met", Json::Bool(is(MET, true)?))]));
    }
    *asked = (q.get("seen") != Some("0")).then(Instant::now);
    let job = now_running();
    let line = job.as_ref().map(|(label, counted)| match counted {
        Some((done, total)) if *total > 0 => format!("{label}: {done} of {total}"),
        _ => label.clone(),
    });
    let ask = job.as_ref().map(|(label, _)| format!("\"{label}\" is still running."));
    Ok(obj(vec![("show", Json::Bool(show)), ("busy", Json::Bool(job.is_some())), ("debug", Json::Bool(crate::debuglog::on())), ("line", s(line.unwrap_or_default())),
                ("ask", s(ask.unwrap_or_default())), ("pid", Json::Int(std::process::id().into())),
                ("log", s(crate::debuglog::file().map_or(String::new(), |f| f.display().to_string())))]))
}

/// POST /api/tray-icon/set: {show: bool}, the Setup tab's switch, or {met: true}, the page's hello was shown.
pub fn set(_: &Ctx, b: &Body) -> J {
    let save = |k: &str, v: Option<Json>| {
        store::settings::save(&tk::settings(), k, v).map_err(|e| Error::Unsupported(format!("{e:?}")))
    };
    match (get(b, "show"), get(b, "met")) {
        (Some(Json::Bool(on)), _) => save(SHOWN, (!on).then_some(Json::Bool(false)))?,
        (None, Some(Json::Bool(true))) => save(MET, Some(Json::Bool(true)))?,
        _ => return value_err("show: true or false."),
    }
    Ok(obj(vec![("show", Json::Bool(!is(SHOWN, false)?))]))
}
