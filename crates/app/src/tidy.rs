//! The old backups beside Traktor's collection: every write leaves one (and a tempo view one of Traktor's settings too), and
//! nothing took them away. Once the page has asked, each write keeps the newest few of each kind, as Rekordbox's and
//! Lexicon's backups always did. The ones the last sync's or copy's undo goes by stay whatever their age.

use super::webread::{obj, s};
use super::*;
use crate::web::Ctx;
use library::write::Own;

/// settings.json: how many of each kind to keep, or "all". Not there: not asked yet, and nothing is deleted.
const SETTING: &str = "traktor_backups";
/// What the page offers. A sync makes fewer than the first of one kind, so its undo has them all while it runs.
const CHOICES: [usize; 3] = [10, 20, 50];
const KINDS: [&str; 5] = [tk::BACKUP_PREFIX, sp::BACKUP_PREFIX, TEMPO_BACKUP_PREFIX, "Traktor Settings.tsi.before-tempo-view-", stems::BACKUP_PREFIX];

#[derive(Clone, Copy, PartialEq)]
enum Keep {
    NotAsked,
    All,
    Newest(usize),
}

impl Keep {
    /// A saved value or the page's; one that can't be (edited by hand) is None.
    fn read(v: &Json) -> Option<Keep> {
        match v {
            Json::Str(x) if x == "all" => Some(Keep::All),
            Json::Int(n) => usize::try_from(*n).ok().filter(|n| CHOICES.contains(n)).map(Keep::Newest),
            _ => None,
        }
    }

    fn saved() -> Result<Keep, Error> {
        Ok(bundle::setting(SETTING)?.as_ref().and_then(Keep::read).unwrap_or(Keep::NotAsked))
    }

    fn json(self) -> Json {
        match self {
            Keep::NotAsked => Json::Null,
            Keep::All => s("all"),
            Keep::Newest(n) => Json::Int(n as i64),
        }
    }
}

/// The backups the last sync's, the last copy's and the last stem fix's undo go by.
fn needed() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = [SYNC_LAST, COPY_LAST].iter().filter_map(|f| pyjson::loads(&std::fs::read_to_string(host::home().join(f)).ok()?).ok())
        .filter_map(|l| sync_steps(&l)).flatten().map(|(_, b)| PathBuf::from(b)).collect();
    let stem_fix = pyjson::loads(&std::fs::read_to_string(host::home().join(stems::LAST)).unwrap_or_default()).ok();
    if let Some(Json::Str(b)) = stem_fix.as_ref().and_then(|r| field(r, "backup")) {
        out.push(PathBuf::from(b));
    }
    out
}

fn spare(path: &Path, keep: Keep) -> Vec<Own> {
    match keep {
        Keep::Newest(n) => library::write::spare_backups(path, &KINDS, n, &needed()),
        _ => vec![],
    }
}

/// Deletes them; one that can't be is logged and left. How many went.
fn remove(old: &[Own]) -> usize {
    if old.iter().any(|b| b.restored) {
        webhistory::settle("traktor");
    }
    old.iter().filter(|b| match library::write::remove_backup(b) {
        Ok(()) => true,
        Err(e) => {
            host::log(&format!("Couldn't delete the old backup {}: {e}", b.path.display()));
            false
        }
    }).count()
}

/// After a write to this collection. Never fails the write.
pub(crate) fn after_write(path: &Path) {
    let Ok(keep @ Keep::Newest(n)) = Keep::saved() else { return };
    let gone = remove(&spare(path, keep));
    if gone > 0 {
        host::log(&format!("Old backups: {gone} deleted, the newest {n} of each kind stay"));
    }
}

fn bytes(l: &[Own]) -> Json {
    Json::Int(l.iter().map(|b| b.size as i64).sum())
}

fn status(path: &Path, keep: Keep) -> Vec<(&'static str, Json)> {
    let all: Vec<Own> = KINDS.iter().flat_map(|k| library::write::own_backups(path, k)).collect();
    // not asked yet: what the first choice would delete
    let mut old = spare(path, if keep == Keep::NotAsked { Keep::Newest(CHOICES[0]) } else { keep });
    old.sort_by(|a, b| a.stamp.cmp(&b.stamp));
    let at = |b: Option<&Own>| b.map_or(Json::Null, |b| s(&b.stamp));
    vec![("keep", keep.json()), ("choices", Json::List(CHOICES.iter().map(|n| Json::Int(*n as i64)).collect())),
         ("count", Json::Int(all.len() as i64)), ("bytes", bytes(&all)), ("folder", s(path.parent().unwrap_or(path).display().to_string())),
         ("spare", Json::Int(old.len() as i64)), ("spare_bytes", bytes(&old)), ("from", at(old.first())), ("to", at(old.last()))]
}

/// Setup's row; null without a collection of Traktor's.
pub(super) fn row() -> Json {
    let read = || -> Result<Json, Error> { Ok(obj(status(&tk::find_collection(None)?, Keep::saved()?))) };
    read().unwrap_or(Json::Null)
}

/// POST /api/traktor/backups: {keep: 10 | 20 | 50 | "all", dry_run?}: what that would delete, or the choice saved and the
/// old ones deleted.
pub fn set_keep(_: &Ctx, b: &[(String, Json)]) -> Result<Json, Error> {
    let field = |k: &str| b.iter().find(|(n, _)| n == k).map(|(_, v)| v);
    let Some(keep) = field("keep").and_then(Keep::read) else { return webwrite::value_err("Keep how many backups? 10, 20, 50 or all.") };
    let path = tk::find_collection(None)?;
    let mut out = status(&path, keep);
    if field("dry_run").is_some_and(Json::truthy) {
        return Ok(obj(out));
    }
    webjobs::refuse_busy("Wait for it to finish first.")?;
    let _l = webread::lib_lock();
    store::settings::save(&tk::settings(), SETTING, Some(keep.json())).map_err(|e| Error::Unsupported(format!("{e:?}")))?;
    let gone = remove(&spare(&path, keep));
    out = status(&path, keep);
    out.push(("deleted", Json::Int(gone as i64)));
    Ok(obj(out))
}
