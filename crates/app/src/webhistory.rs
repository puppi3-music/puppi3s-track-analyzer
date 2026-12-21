//! Setup's "Recent changes" (docs/UX.md B7): the last writes into the DJ app or the files, newest first.
//! Each write from the page is noted in history.json. One made elsewhere (the terminal, or before this file existed) is
//! known by the backup it left: a backup made in none of the noted writes' spans is a row of its own. Times are the
//! backups' own local stamps ("20261206-180512"), so the two compare as text.
//! Only the newest change still standing has an Undo, always one the page has already: a job, or the endpoint its own
//! dialog uses. A library backup that was put back (".restored") says its change was undone, however that was done.

use super::webread::{obj, s};
type J = Result<Json, Error>;
use super::*;
use crate::web::{Ctx, Query};
use std::sync::Mutex;

const FILE: &str = "history.json";
const KEEP: usize = 40;
const SHOWN: usize = 10;
static LOCK: Mutex<()> = Mutex::new(());

/// The time now, as the backups write it.
pub(super) fn stamp() -> String {
    library::write::local_stamp().unwrap_or_default()
}

fn text<'a>(o: &'a Json, k: &str) -> &'a str {
    match field(o, k) {
        Some(Json::Str(t)) => t,
        _ => "",
    }
}

fn on(o: &Json, k: &str) -> bool {
    field(o, k).is_some_and(Json::truthy)
}

fn set(o: &mut Json, k: &str, v: Json) {
    if let Json::Object(o) = o {
        tk::put(o, k, v);
    }
}

fn is_stamp(t: &str) -> bool {
    t.len() == 15 && t.bytes().enumerate().all(|(i, c)| if i == 8 { c == b'-' } else { c.is_ascii_digit() })
}

/// The noted writes, oldest first. An entry that isn't one (a hand-edited file) is left out.
fn load() -> Vec<Json> {
    let Ok(t) = std::fs::read_to_string(host::home().join(FILE)) else { return vec![] };
    let Ok(Json::List(l)) = pyjson::loads(&t) else { return vec![] };
    l.into_iter().filter(|e| is_stamp(text(e, "at")) && !text(e, "label").is_empty() && !spans(e).is_empty()).collect()
}

fn save(mut l: Vec<Json>) -> std::io::Result<()> {
    l.drain(..l.len().saturating_sub(KEEP));
    let (f, tmp) = (host::home().join(FILE), host::home().join(format!("{FILE}.tmp")));
    std::fs::write(&tmp, pyjson::dumps(&Json::List(l)))?;
    std::fs::rename(tmp, f)
}

/// From when to when an entry wrote (its undo's own writes too).
fn spans(e: &Json) -> Vec<(String, String)> {
    let Some(Json::List(l)) = field(e, "spans") else { return vec![] };
    l.iter().filter_map(|x| match x {
        Json::List(p) => match p.as_slice() {
            [Json::Str(a), Json::Str(b)] if is_stamp(a) && is_stamp(b) => Some((a.clone(), b.clone())),
            _ => None,
        },
        _ => None,
    }).collect()
}

fn span(from: &str, at: &str) -> Json {
    Json::List(vec![s(from), s(at)])
}

/// A write from the page that ended well. `undo`: the page's job that takes it back, or "cues", "grids" or "edit" for
/// the endpoints; `edit` is what /api/track/edit is sent then. A write that changed nothing isn't one.
pub(super) struct Write<'a> {
    pub from: &'a str,
    pub action: &'a str,
    pub label: &'a str,
    pub result: &'a Json,
    pub undo: Option<&'a str>,
    pub edit: Option<Json>,
}

/// The jobs whose undo leaves no put-back backup to know it by: the undo says so itself.
const SAYS_UNDONE: [&str; 5] = ["untag", "names_undo", "tempo_native", "tempo_switch_undo", "stems_undo"];
/// Undoes that put the DJ app's backup back: the backup says so. update: the update card has its own way back.
const NOT_NOTED: [&str; 5] = ["traktor_undo", "sync_undo", "copy_undo", "update", "update_undo"];

/// Undoes that put the newest backup back, whoever made it.
const PLAIN: [&str; 3] = ["traktor_undo", "cues", "grids"];

/// Never fails the write it notes.
pub(super) fn note(w: &Write) {
    if NOT_NOTED.contains(&w.action) || !changed(w.result) {
        return;
    }
    let app = tk::app().map(|a| a.to_string()).unwrap_or_default();
    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut l = load();
    let at = stamp();
    if SAYS_UNDONE.contains(&w.action) && mark_undone(&mut l, w.action, None, w.from, &at) {
        // the change it took back is marked instead
    } else {
        l.push(obj(vec![("at", s(&at)), ("action", s(w.action)), ("label", s(w.label)), ("size", s(size(w.action, w.result))),
                        ("app", s(app)), ("undo", w.undo.map_or(Json::Null, s)), ("edit", w.edit.clone().unwrap_or(Json::Null)),
                        ("undone", Json::Bool(false)), ("spans", Json::List(vec![span(w.from, &at)]))]));
    }
    if let Err(e) = save(l) {
        host::log(&format!("Couldn't save {FILE}: {e}"));
    }
}

/// An edit by hand taken back (the track panel's Undo or Recent changes').
pub(super) fn edit_undone(path: &str, from: &str) {
    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut l = load();
    if mark_undone(&mut l, "edit", Some(path), from, &stamp())
        && let Err(e) = save(l)
    {
        host::log(&format!("Couldn't save {FILE}: {e}"));
    }
}

/// The newest change `undo` takes back, marked undone.
fn mark_undone(l: &mut [Json], undo: &str, path: Option<&str>, from: &str, at: &str) -> bool {
    let Some(e) = l.iter_mut().rev().find(|e| text(e, "undo") == undo && !on(e, "undone")
        && path.is_none_or(|p| field(e, "edit").is_some_and(|x| text(x, "path") == p))) else { return false };
    set(e, "undone", Json::Bool(true));
    if let Some(Json::List(mut sp)) = field(e, "spans").cloned() {
        sp.push(span(from, at));
        set(e, "spans", Json::List(sp));
    }
    true
}

/// Whether a writer's report says it changed something (the page's nothingToDo).
fn changed(r: &Json) -> bool {
    let Json::Object(o) = r else { return true };
    let parts: Vec<&Json> = if field(r, "changed").is_some() { vec![r] }
        else { o.iter().map(|(_, v)| v).filter(|v| matches!(v, Json::Object(_))).collect() };
    let flags: Vec<bool> = parts.iter().filter_map(|d| field(d, "changed")).map(Json::truthy).collect();
    let counts: Vec<bool> = ["written", "marked_up_to_date", "restored"].iter().filter_map(|k| field(r, k)).map(Json::truthy).collect();
    if !flags.is_empty() { flags.contains(&true) } else { counts.is_empty() || counts.contains(&true) }
}

/// How big a write was, from its report: "2 genres, 109 hype scores, cues on 3 tracks". Empty when it doesn't say.
fn size(action: &str, r: &Json) -> String {
    const COUNTS: [(&str, &str, &str); 11] = [("added", "track added", "tracks added"), ("relinked", "track relinked", "tracks relinked"),
        ("genres_updated", "genre", "genres"), ("genres_changed", "genre", "genres"), ("colours_set", "colour", "colours"),
        ("colours_changed", "colour", "colours"), ("keys_changed", "key", "keys"), ("comment_updated", "hype score", "hype scores"), ("written", "file", "files"),
        ("marked_up_to_date", "file that had its names", "files that had their names"),
        ("restored", "file", "files")];
    let n = |r: &Json, k: &str| match field(r, k) {
        Some(Json::Int(n)) if *n > 0 => Some(*n),
        _ => None,
    };
    let part = |name: &str, r: &Json| -> Vec<String> {
        match name {
            "cues" => n(r, "tracks").map(|k| if k == 1 { "cues on 1 track".into() } else { format!("cues on {k} tracks") }).into_iter().collect(),
            "grids" => n(r, "tracks").map(|k| format!("{k} beat grid{}", if k == 1 { "" } else { "s" })).into_iter().collect(),
            "stems_fix" => [("relinked", "stem relinked", "stems relinked"), ("flags_set", "stems flag set", "stems flags set")].iter()
                .filter_map(|(k, one, many)| n(r, k).map(|c| format!("{c} {}", if c == 1 { one } else { many }))).collect(),
            "tk_stems_make" => [("written", "stem file made", "stem files made"), ("replaced_files", "of Traktor's own replaced", "of Traktor's own replaced"),
                                ("flags_set", "stems flag set", "stems flags set")].iter()
                .filter_map(|(k, one, many)| n(r, k).map(|c| format!("{c} {}", if c == 1 { one } else { many }))).collect(),
            "tk_stems_keep" => n(r, "deleted").map(|k| format!("{k} original stem file{} deleted", if k == 1 { "" } else { "s" })).into_iter().collect(),
            "stems_trash" => n(r, "trashed").map(|k| format!("{k} stem file{} to the Trash", if k == 1 { "" } else { "s" })).into_iter().collect(),
            _ => COUNTS.iter().filter_map(|(k, one, many)| n(r, k).map(|c| format!("{c} {}", if c == 1 { one } else { many }))).collect(),
        }
    };
    let out: Vec<String> = match (field(r, "steps"), field(r, "traktor")) {
        (Some(Json::Object(steps)), _) => steps.iter().filter(|(_, v)| on(v, "changed")).flat_map(|(k, v)| {
            let p = part(k, v);
            if p.is_empty() { vec![k.clone()] } else { p }
        }).collect(),
        (_, Some(Json::Object(t))) if action == "edited" => match t.iter().find(|x| x.0 == "changed_fields") {
            Some((_, Json::List(f))) => f.iter().filter_map(|x| if let Json::Str(x) = x { Some(x.clone()) } else { None }).collect(),
            _ => vec![],
        },
        (_, Some(t @ Json::Object(_))) => part(action, t),
        _ => part(action, r),
    };
    out.join(", ")
}

/// A backup of the DJ app's library, put back or not.
struct Backup {
    stamp: String,
    restored: bool,
    /// the plain undo (traktor_undo) takes this kind
    plain: bool,
    label: &'static str,
}

/// The chosen app's backups: what's there says nothing about the other app.
fn backups(app: &str) -> Vec<Backup> {
    let rb = app == "rekordbox";
    let dir = if rb { Some(host::home().join(rbsync::BACKUPS)) } else { tk::find_collection(None).ok().and_then(|c| c.parent().map(Path::to_path_buf)) };
    let Some(rd) = dir.and_then(|d| std::fs::read_dir(d).ok()) else { return vec![] };
    let kinds: &[(&str, &str, bool)] = if rb { &[("", "A change to Rekordbox", true)] } else {
        &[(tk::BACKUP_PREFIX, "A change to Traktor", true), (sp::BACKUP_PREFIX, "Crates or a set into Traktor", false),
          (TEMPO_BACKUP_PREFIX, "Traktor's tempo view switched", false), (stems::BACKUP_PREFIX, "Stem links repaired in Traktor", false)]
    };
    rd.flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(library::write::WRITTEN_SUFFIX) {
            return None;
        }
        let (base, restored) = name.strip_suffix(".restored").map_or((name.as_str(), false), |b| (b, true));
        // a tempo view's own in Rekordbox, which has no name of its own as Traktor's has
        let kinds = if rb && library::rbwrite::view_of(&e.path()).as_deref() == Some(library::rbwrite::VIEW_ITSELF) {
            &[("", "Rekordbox's tempo view switched", false)]
        } else {
            kinds
        };
        kinds.iter().find_map(|&(prefix, label, plain)| {
            let t = base.strip_prefix(prefix)?.get(..15)?;
            is_stamp(t).then(|| Backup { stamp: t.into(), restored, plain, label })
        })
    }).collect()
}

/// Whether a noted write was undone by putting its backups back: the first span's (a later one is its undo's own).
fn put_back(e: &Json, backups: &[Backup], app: &str) -> bool {
    let first: Vec<&Backup> = spans(e).first().map(|(a, z)| backups.iter().filter(|b| *a <= b.stamp && b.stamp <= *z).collect()).unwrap_or_default();
    text(e, "app") == app && !first.is_empty() && first.iter().all(|b| b.restored)
}

/// Before old backups of this app's library are deleted: the noted writes they say were undone keep saying so without them.
pub(super) fn settle(app: &str) {
    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut l, baks) = (load(), backups(app));
    let mut any = false;
    for e in l.iter_mut().filter(|e| !on(e, "undone")) {
        if put_back(e, &baks, app) {
            set(e, "undone", Json::Bool(true));
            any = true;
        }
    }
    if any && let Err(e) = save(l) {
        host::log(&format!("Couldn't save {FILE}: {e}"));
    }
}

/// The rows, newest first: every noted write, and every backup made in none of them.
fn rows(noted: Vec<Json>, backups: &[Backup], app: &str) -> Vec<Json> {
    let inside = |e: &Json, b: &Backup| spans(e).iter().any(|(a, z)| *a <= b.stamp && b.stamp <= *z);
    let mut out: Vec<Json> = backups.iter().filter(|b| !noted.iter().any(|e| inside(e, b))).map(|b| {
        obj(vec![("at", s(&b.stamp)), ("label", s(b.label)), ("size", s("")), ("app", s(app)),
                 ("undo", if b.plain { s("traktor_undo") } else { Json::Null }), ("undone", Json::Bool(b.restored)),
                 ("spans", Json::List(vec![span(&b.stamp, &b.stamp)]))])
    }).collect();
    for mut e in noted {
        if put_back(&e, backups, app) {
            set(&mut e, "undone", Json::Bool(true));
        }
        out.push(e);
    }
    out.sort_by(|a, b| text(b, "at").cmp(text(a, "at")));
    // two backups within a second are one row
    out.dedup_by(|b, a| text(a, "at") == text(b, "at") && field(a, "action").is_none() && field(b, "action").is_none());
    out
}

/// GET /api/undo/preview?action=: what undoing the last change to Traktor (a sync: all its steps) puts back, as the previews'
/// rows (Rekordbox: master.db against the backup folder's, rbsync::undo_changes). Empty where there's nothing to read: the
/// undo itself says why it can't.
pub fn undo_preview(_: &Ctx, q: &Query) -> J {
    let none = || Ok(obj(vec![]));
    let first_step = |a: &str| -> Option<std::path::PathBuf> {
        let f = host::home().join(if a == "copy_undo" { super::COPY_LAST } else { super::SYNC_LAST });
        let Some(Ok(v)) = std::fs::read_to_string(f).ok().map(|t| pyjson::loads(&t)) else { return None };
        let Some(Json::List(steps)) = jget(&v, "steps") else { return None };
        // the first step's: the library before any of them
        steps.iter().map(|w| text(w, "backup")).find(|b| !std::path::Path::new(&format!("{b}.restored")).exists())
            .map(std::path::PathBuf::from)
    };
    if tk::app()? == "rekordbox" {
        let last = match q.get("action") {
            Some(a @ ("sync_undo" | "copy_undo")) => first_step(a),
            _ => super::rbsync::to_undo()?.last().map(std::path::PathBuf::from),
        };
        let Some(b) = last.filter(|b| b.is_dir()) else { return none() };
        return Ok(Json::Object(super::rbsync::undo_changes(&b)?));
    }
    let nml = tk::find_collection(None)?;
    let last = match q.get("action") {
        Some(a @ ("sync_undo" | "copy_undo")) => {
            let f = host::home().join(if a == "copy_undo" { super::COPY_LAST } else { super::SYNC_LAST });
            let Some(Ok(v)) = std::fs::read_to_string(f).ok().map(|t| pyjson::loads(&t)) else { return none() };
            let Some(Json::List(steps)) = jget(&v, "steps") else { return none() };
            // the first step's: the collection before any of them
            let first = steps.iter().map(|w| text(w, "backup")).find(|b| !std::path::Path::new(&format!("{b}.restored")).exists());
            first.map(std::path::PathBuf::from)
        }
        _ => library::write::latest_backup(&nml, tk::BACKUP_PREFIX),
    };
    let Some(b) = last.filter(|b| b.is_file()) else { return none() };
    let (tracks, lists) = library::changes::collection(&library::traktor::read_text(&nml)?, &library::traktor::read_text(&b)?);
    let mut out = vec![];
    tk::put_changes(&mut out, tracks, lists);
    Ok(Json::Object(out))
}

/// The backup an undo of this row has to find as the newest, for its undo to send: another write made after the list was
/// drawn is refused then, not undone in its place. None when the newest isn't this row's.
fn its_backup(e: &Json, rb: bool) -> Option<String> {
    let b = super::webwrite::offered_undo(rb).ok().flatten()?;
    let name = library::write::path_name(&b);
    let stamp = name.strip_prefix(if rb { "" } else { tk::BACKUP_PREFIX })?.get(..15)?.to_string();
    spans(e).first().is_some_and(|(a, z)| *a <= stamp && stamp <= *z).then_some(b)
}

/// GET /api/history: {changes: [{at, label, size, undone, undo?, backup?, edit?}]}; `undo` only on the one that can be
/// undone, with its `backup` where the undo puts the newest one back.
pub fn history(_: &Ctx, _: &Query) -> J {
    let app = tk::app()?.to_string();
    let (noted, baks) = {
        let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        (load(), backups(&app))
    };
    let all = rows(noted, &baks, &app);
    let mut undo = all.iter().position(|e| !on(e, "undone")).filter(|&i| undoable(&all[i], &baks, &app));
    let mut backup = None;
    if let Some(i) = undo.filter(|&i| PLAIN.contains(&text(&all[i], "undo"))) {
        backup = its_backup(&all[i], app == "rekordbox");
        undo = backup.is_some().then_some(i);
    }
    Ok(obj(vec![("changes", Json::List(all.iter().enumerate().take(SHOWN).map(|(i, e)| {
        let mut o = vec![("at", s(text(e, "at"))), ("label", s(text(e, "label"))), ("size", s(text(e, "size"))), ("undone", Json::Bool(on(e, "undone")))];
        if undo == Some(i) {
            o.push(("undo", s(text(e, "undo"))));
            if let Some(b) = &backup {
                o.push(("backup", s(b)));
            }
            if text(e, "undo") == "edit" {
                o.push(("edit", field(e, "edit").cloned().unwrap_or(Json::Null)));
            }
        }
        obj(o)
    }).collect()))]))
}

fn undoable(e: &Json, backups: &[Backup], app: &str) -> bool {
    let home = host::home();
    let record = |f: &str| super::sync_undoable(&home.join(f), app);
    match text(e, "undo") {
        "" => false,
        "untag" => true,
        "names_undo" | "tempo_native" | "edit" => text(e, "app") == app,
        // a switch: while the view it came from is still the one to go back to
        "tempo_switch_undo" => text(e, "app") == app && tk::tempo_state().ok().flatten()
            .is_some_and(|st| matches!(jget(&st, "previous"), Some(Json::List(l)) if !l.is_empty())),
        "sync_undo" => record(SYNC_LAST),
        "copy_undo" => record(COPY_LAST),
        // the fix's record names this collection (a later fix replaces it, and a later write's backup leaves it be)
        "stems_undo" => text(e, "app") == app && tk::find_collection(None).ok().and_then(|c| super::stems::last(&c)).is_some(),
        // the plain undo puts the newest backup back: it has to be this change's
        _ => text(e, "app") == app && backups.iter().filter(|b| b.plain && !b.restored).max_by(|a, b| a.stamp.cmp(&b.stamp))
            .is_some_and(|b| spans(e).first().is_some_and(|(a, z)| *a <= b.stamp && b.stamp <= *z)),
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn j(t: &str) -> Json {
        pyjson::loads(t).unwrap()
    }

    fn noted(from: &str, at: &str, undo: &str) -> Json {
        obj(vec![("at", s(at)), ("action", s("x")), ("label", s(format!("write {at}"))), ("size", s("")), ("app", s("traktor")),
                 ("undo", s(undo)), ("undone", Json::Bool(false)), ("spans", Json::List(vec![span(from, at)]))])
    }

    fn bak(stamp: &str, restored: bool) -> Backup {
        Backup { stamp: stamp.into(), restored, plain: true, label: "A change to Traktor" }
    }

    #[test]
    fn what_a_write_says_about_its_size() {
        let sync = j(r#"{"changed": true, "steps": {"tracks": {"added": 1, "relinked": 2, "changed": true}, "genres": {"genres_updated": 2, "colours_set": 0, "changed": true},
            "hype": {"comment_updated": 109, "changed": true}, "cues": {"tracks": 3, "cues_added": 9, "changed": true}, "grids": {"tracks": 1, "changed": true},
            "crates": {"changed": true}, "samples": {"skipped": "none"}}}"#);
        assert_eq!(size("sync", &sync), "1 track added, 2 tracks relinked, 2 genres, 109 hype scores, cues on 3 tracks, 1 beat grid, crates");
        assert_eq!(size("colors_write_marked", &j(r#"{"tracks": [], "traktor": {"colours_changed": 1}}"#)), "1 colour");
        assert_eq!(size("tag", &j(r#"{"written": 64, "unchanged": 14}"#)), "64 files");
        assert_eq!(size("edited", &j(r#"{"traktor": {"changed": true, "changed_fields": ["colour", "key"]}}"#)), "colour, key");
        assert_eq!(size("tempo_load", &j("{}")), "");
    }

    #[test]
    fn a_write_that_changed_nothing_isnt_one() {
        assert!(!changed(&j(r#"{"changed": false, "steps": {"hype": {"changed": true}}}"#)));
        assert!(!changed(&j(r#"{"traktor": {"changed": false}}"#)));
        assert!(!changed(&j(r#"{"written": 0}"#)));
        assert!(changed(&j(r#"{"traktor": {"changed": true}}"#)));
        assert!(changed(&j(r#"{"restored": 4}"#)));
        assert!(changed(&j(r#"{"now_loaded": "145"}"#)));
    }

    #[test]
    fn backups_of_a_noted_write_are_not_rows_of_their_own() {
        let l = vec![noted("20261206-100000", "20261206-100010", "sync_undo")];
        // two of the sync's, one a terminal's before it, undone
        let b = [bak("20261206-100003", false), bak("20261206-100007", false), bak("20261205-090000", true)];
        let r = rows(l, &b, "traktor");
        assert_eq!(r.iter().map(|e| (text(e, "label"), on(e, "undone"))).collect::<Vec<_>>(),
                   [("write 20261206-100010", false), ("A change to Traktor", true)]);
    }

    #[test]
    fn a_backup_put_back_says_its_write_was_undone() {
        let l = || vec![noted("20261206-100000", "20261206-100010", "sync_undo")];
        let r = rows(l(), &[bak("20261206-100003", true), bak("20261206-100007", false)], "traktor");
        assert!(!on(&r[0], "undone"), "half of it still stands");
        let r = rows(l(), &[bak("20261206-100003", true), bak("20261206-100007", true)], "traktor");
        assert!(on(&r[0], "undone"));
        assert_eq!(r.len(), 1);
    }

    #[test]
    fn the_plain_undo_only_where_it_takes_back_that_write() {
        let e = noted("20261206-100000", "20261206-100010", "traktor_undo");
        assert!(undoable(&e, &[bak("20261206-100003", false)], "traktor"));
        assert!(!undoable(&e, &[bak("20261206-100003", false), bak("20261206-110000", false)], "traktor"), "a newer backup comes first");
        assert!(!undoable(&e, &[bak("20261206-100003", false)], "rekordbox"));
        assert!(!undoable(&e, &[], "traktor"), "the backup is gone");
    }

    #[test]
    fn an_undo_with_no_backup_marks_the_newest_it_takes_back() {
        let mut l = vec![noted("20261206-100000", "20261206-100010", "untag"), noted("20261206-110000", "20261206-110010", "untag")];
        assert!(mark_undone(&mut l, "untag", None, "20261206-120000", "20261206-120005"));
        assert_eq!([on(&l[0], "undone"), on(&l[1], "undone")], [false, true]);
        assert_eq!(spans(&l[1]).len(), 2);
        assert!(!mark_undone(&mut l, "names_undo", None, "a", "b"));
    }
}
