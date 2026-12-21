//! The key check's decisions (the track panel's Corrections › Key): the DJ app's key is right, use ours, or another key.
//! Kept in the normal library's collection.db, table `key_plan` (path, dj: the DJ app's key when you decided, key: the one
//! you chose, at). One row says all of it: `key` = `dj` is settled, another `key` waits for the next write into Traktor
//! (sync step `keys`), which settles it. A decision stands while the DJ app's key is the one it was made over; changed
//! there since, the track is up for checking again. Traktor and Rekordbox alike (2026-12-21): Rekordbox's KeyID gets
//! its own name for the key (rbsync::set_keys). Before that, Rekordbox's choices were put into `traktor_camelot` at once;
//! `stands` still takes those until the next scan reads Rekordbox's key again.

use super::*;

const KEYS_WRITTEN: &str = "keys-last-written.json";

#[derive(Clone)]
pub(super) struct Pick {
    pub dj: String,
    pub key: String,
    at: String,
}

impl Pick {
    /// `now`: the DJ app's key for the track, as collection.db has it (with Rekordbox, a choice made before 2.1 may be
    /// there itself until the next scan).
    pub fn stands(&self, now: Option<&str>, rb: bool) -> bool {
        now == Some(self.dj.as_str()) || (rb && now == Some(self.key.as_str()))
    }
    /// Whether it's still to go into the DJ app.
    pub fn waits(&self) -> bool {
        self.key != self.dj
    }
}

fn plan_db() -> Result<Con, Error> {
    let mut con = db()?;
    exec(&mut con, "CREATE TABLE IF NOT EXISTS key_plan (path TEXT PRIMARY KEY, dj TEXT, key TEXT, at TEXT)", &[])?;
    Ok(con)
}

/// Every decision by path.
pub(super) fn picks() -> Result<HashMap<String, Pick>, Error> {
    if !db_path().exists() {
        return Ok(HashMap::new());
    }
    Ok(plan_db()?.query("SELECT path, dj, key, at FROM key_plan", &[]).map_err(sql)?.into_iter().filter_map(|r| match &r[..] {
        [Value::Text(p), Value::Text(dj), Value::Text(key), at] => Some((p.clone(), Pick { dj: dj.clone(), key: key.clone(),
            at: match at { Value::Text(a) => a.clone(), _ => String::new() } })),
        _ => None,
    }).collect())
}

fn save(con: &mut Con, path: &str, p: &Pick) -> Result<(), Error> {
    let t = |v: &str| Value::Text(v.into());
    exec(con, "INSERT OR REPLACE INTO key_plan VALUES (?,?,?,?)", &[t(path), t(&p.dj), t(&p.key), t(&p.at)])
}

fn set_key(con: &mut Con, path: &str, key: Option<&str>) -> Result<(), Error> {
    exec(con, "UPDATE tracks SET traktor_camelot=? WHERE path=?", &[key.map_or(Value::Null, |k| Value::Text(k.into())), Value::Text(path.into())])
}

/// Choose a track's key (Camelot; the DJ app's own: it's right as it is), or take the choice back (None). Nothing is written
/// into the DJ app. {path, key, dj, waits}
pub(super) fn decide(path: &str, key: Option<&str>) -> Result<Json, Error> {
    let bad = |m: &str| Err(Error::Py(format!("ValueError: {m}")));
    let rb = tk::app()? == "rekordbox";
    let had = picks()?.remove(path);
    let mut con = plan_db()?;
    let Some(r) = con.query("SELECT traktor_camelot, COALESCE(cnn_camelot, camelot) FROM tracks WHERE path=?", &[Value::Text(path.into())])
        .map_err(sql)?.pop() else { return bad("This track isn't in the collection any more") };
    let text = |v: &Value| match v { Value::Text(s) if !s.is_empty() => Some(s.clone()), _ => None };
    let (now, ours) = (text(&r[0]), text(&r[1]));
    let had = had.filter(|p| p.stands(now.as_deref(), rb));
    let Some(dj) = had.map(|p| p.dj).or(now) else {
        return bad(&format!("{} has no key for this track", if rb { "Rekordbox" } else { "Traktor" }));
    };
    let key = match key {
        Some(k) => match library::edit::parse("key", k) {
            Ok(Json::Str(k)) => Some(k),
            _ => return bad(&format!("{k} isn't a key")),
        },
        None => None,
    };
    match &key {
        Some(k) => save(&mut con, path, &Pick { dj: dj.clone(), key: k.clone(), at: crate::web::local_now() })?,
        None => exec(&mut con, "DELETE FROM key_plan WHERE path=?", &[Value::Text(path.into())])?,
    }
    con.commit().map_err(sql)?;
    let s = |v: Option<&String>| v.map_or(Json::Null, |v| Json::Str(v.clone()));
    let item = Json::Object(vec![("dj".into(), s(Some(&dj))), ("ours".into(), s(ours.as_ref())), ("key".into(), s(key.as_ref()))]);
    colledit::log_feedback(&mut con, "key_pick", &[(Value::Text(path.into()), item)])?;
    con.commit().map_err(sql)?;
    let waits = key.as_ref().is_some_and(|k| *k != dj);
    Ok(Json::Object(vec![("path".into(), Json::Str(path.into())), ("key".into(), s(key.as_ref())), ("dj".into(), Json::Str(dj)), ("waits".into(), Json::Bool(waits))]))
}

/// The sync step `keys`: the chosen keys into the DJ app, each where it still has the key it was chosen over. Written,
/// they're settled; what they were is kept with the write's backup for its undo (`back`). Rekordbox: rbsync::set_keys.
pub(super) fn step(nml: Option<&str>, dry: bool) -> Result<Vec<(String, Json)>, Error> {
    let todo: Vec<(String, Pick)> = picks()?.into_iter().filter(|(_, p)| p.waits()).collect();
    if todo.is_empty() {
        return tk::exit("nothing to write: no other key chosen");
    }
    if nml.is_none() && tk::app()? == "rekordbox" {
        let changes: Vec<(String, String, String)> = todo.iter().map(|(p, k)| (p.clone(), k.dj.clone(), k.key.clone())).collect();
        let (mut out, pass) = super::rbsync::set_keys(&changes, dry)?;
        if !pass.other.is_empty() {
            out.push(("note".into(), Json::Str(format!("{} left alone, its key in Rekordbox isn't the one you chose over any more: check {} \
                again", tracks(pass.other.len()), if pass.other.len() == 1 { "it" } else { "them" }))));
        }
        settle(&todo, &pass, &out, dry)?;
        return Ok(out);
    }
    let path = tk::find_collection(nml)?;
    tk::refuse_if_tempo_view(&path)?;
    let text = library::traktor::read_text(&path)?;
    let mut changes = vec![];
    for (p, pick) in &todo {
        changes.push(library::write::KeyChange { path: p.clone(), from: pick.dj.clone(), to: pick.key.clone(),
            value: camelot_value(&pick.key).or_bad()?.to_string(), open: open_key(&pick.key).or_bad()? });
    }
    let pass = library::write::set_keys(&text, &changes)?;
    let Some(new) = pass.text.clone() else {
        return tk::exit(format!("{} doesn't look like a Traktor collection (no COLLECTION section).", path.display()));
    };
    let mut out = vec![("collection".to_string(), Json::Str(path.display().to_string())), ("keys_changed".into(), Json::Int(pass.changed.len() as i64))];
    tk::save(&path, &text, &new, &mut out, dry, tk::BACKUP_PREFIX)?;
    let mut notes = vec![];
    if !pass.other.is_empty() {
        notes.push(format!("{} left alone, its key in Traktor isn't the one you chose over any more: check {} again", tracks(pass.other.len()),
            if pass.other.len() == 1 { "it" } else { "them" }));
    }
    if !pass.tags_changed.is_empty() {
        notes.push(format!("{}: the file's tags changed since Traktor read them, so its own key may come back when Traktor reads them again", tracks(pass.tags_changed.len())));
    }
    if !notes.is_empty() {
        out.push(("note".into(), Json::Str(notes.join(". "))));
    }
    settle(&todo, &pass, &out, dry)?;
    Ok(out)
}

/// After the keys went in (or a preview): the written ones settled and kept with the backup for undo, the ones the app
/// had already, and the others' keys read again.
fn settle(todo: &[(String, Pick)], pass: &library::write::KeyPass, out: &[(String, Json)], dry: bool) -> Result<(), Error> {
    let by: HashMap<&str, &Pick> = todo.iter().map(|(p, k)| (p.as_str(), k)).collect();
    let mut con = plan_db()?;
    if !dry {
        if let Some((_, b @ Json::Str(_))) = out.iter().find(|(k, _)| k == "backup") {
            let t = |v: &str| Json::Str(v.into());
            let was = pass.changed.iter().map(|p| (p.clone(), Json::List(vec![t(&by[p.as_str()].dj), t(&by[p.as_str()].key), t(&by[p.as_str()].at)]))).collect();
            keep_written(KEYS_WRITTEN, Json::Object(vec![("backup".into(), b.clone()), ("plans".into(), Json::Object(was))]))?;
        }
        for p in &pass.changed {
            let k = &by[p.as_str()].key;
            save(&mut con, p, &Pick { dj: k.clone(), key: k.clone(), at: crate::web::local_now() })?;
            set_key(&mut con, p, Some(k))?;
        }
    }
    // Traktor's key is another than the last scan read: ours is brought up to date, so the choice no longer stands (or is done)
    for p in &pass.already {
        let k = &by[p.as_str()].key;
        save(&mut con, p, &Pick { dj: k.clone(), key: k.clone(), at: by[p.as_str()].at.clone() })?;
        set_key(&mut con, p, Some(k))?;
    }
    for (p, now) in &pass.other {
        set_key(&mut con, p, now.as_deref())?;
    }
    con.commit().map_err(sql)?;
    Ok(())
}

fn tracks(n: usize) -> String {
    if n == 1 { "1 track".into() } else { format!("{n} tracks") }
}

/// The choices the write that made this backup had taken wait again: it was undone. A keys-last-written.json that isn't
/// there, is another write's or can't be read brings nothing back.
pub(super) fn back(backup: &str) -> Result<(), Error> {
    let Some(was) = written_of(KEYS_WRITTEN, backup) else { return Ok(()) };
    if let Some(Json::Object(plans)) = jget(&was, "plans") {
        let mut con = plan_db()?;
        for (p, v) in plans {
            let Json::List(l) = v else { continue };
            let [Json::Str(dj), Json::Str(key), Json::Str(at)] = &l[..] else { continue };
            save(&mut con, p, &Pick { dj: dj.clone(), key: key.clone(), at: at.clone() })?;
            set_key(&mut con, p, Some(dj))?;
        }
        con.commit().map_err(sql)?;
    }
    forget_written(KEYS_WRITTEN, backup)
}
