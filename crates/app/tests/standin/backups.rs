//! collection.nml's backups made within one second: a name undo freed is not taken again, and undo restores the
//! newest ("-10" after "-9"), so the next undo puts back the right file (tests/test_backup_names.py ported,
//! docs/RUST-tests.md).

use crate::common;
use common::*;
use std::path::Path;

/// `time.strftime("%Y%m%d-%H%M%S")` of `secs`, local time.
fn stamp(secs: i64) -> String {
    let tm = library::localtime::local(secs).unwrap();
    let [y, mo, d, h, mi, s] = library::localtime::fields(&tm);
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

fn names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(BACKUP_PREFIX)).collect()
}

/// pytest froze the clock; here every second of the next minute has the stamp's name freed by an undo
/// (".restored") and its "-2" taken, so the write's backup is "-3" whichever second it lands in. The clock is read
/// once: read again in the loop, a tick between two names skipped a second, and the write could land in it.
#[test]
fn a_name_undo_freed_is_skipped() {
    let lib = library();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    lib.scan();
    let dir = lib.nml.parent().unwrap();
    let t0 = library::localtime::now();
    for k in -1..60 {
        let p = format!("{BACKUP_PREFIX}{}", stamp(t0 + k));
        std::fs::write(dir.join(format!("{p}.restored")), "a").unwrap();
        std::fs::write(dir.join(format!("{p}-2")), "b").unwrap();
    }
    let before = names(dir);
    lib.cli(&["edit", lib.files[0].to_str().unwrap(), "--colour", "Red"]);
    let new: Vec<String> = names(dir).into_iter().filter(|n| !before.contains(n) && !n.contains(".written")).collect();
    assert_eq!(new.len(), 1, "{new:?}");
    assert!(new[0].ends_with("-3") && !new[0].ends_with("-2-3"), "{}", new[0]);
}

/// Undo takes the newest by its "-n" as a number: -10 after -9 (a name sort put -10 between "" and -2).
#[test]
fn undo_orders_same_second_backups_by_number() {
    let lib = library();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    let dir = lib.nml.parent().unwrap();
    let text = std::fs::read_to_string(&lib.nml).unwrap();
    let stamp = "20261128-120000";
    let made: Vec<String> = ["-10", "", "-9", "-2"].iter().map(|s| format!("{stamp}{s}"))
        .chain(["20261128-115959-3".to_string()]).collect();
    for m in &made {
        std::fs::write(dir.join(format!("{BACKUP_PREFIX}{m}")), format!("{text}<!-- {m} -->\n")).unwrap();
    }
    let mut got = vec![];
    for _ in &made {
        lib.cli(&["traktor", "--undo", "--force"]);
        let t = std::fs::read_to_string(&lib.nml).unwrap();
        got.push(t.rsplit("<!-- ").next().unwrap().trim_end().trim_end_matches(" -->").to_string());
    }
    assert_eq!(got, [format!("{stamp}-10"), format!("{stamp}-9"), format!("{stamp}-2"), stamp.to_string(),
                     "20261128-115959-3".to_string()]);
    assert!(lib.run(&["traktor", "--undo", "--force"]).both().contains("No Puppi3's Track Analyzer backups"));
}

/// Old backups stay until the page's question is answered; from then on every write keeps the newest 10 of each kind, and
/// the ones the last sync's undo goes by.
#[test]
fn old_backups_go_once_the_number_is_chosen() {
    let lib = library();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    lib.scan();
    let dir = lib.nml.parent().unwrap();
    let old = |k: usize| format!("{BACKUP_PREFIX}20261101-1000{k:02}");
    for k in 0..14 {
        std::fs::write(dir.join(old(k)), "old").unwrap();
        std::fs::write(dir.join(format!("{}.written-sha1", old(k))), "x").unwrap();
        std::fs::write(dir.join(format!("Traktor Settings.tsi.before-tempo-view-20261101-1000{k:02}")), "tsi").unwrap();
    }
    std::fs::write(dir.join("collection.nml.before-fix-20261101"), "mine").unwrap();
    let home = lib.db().path().map(|p| Path::new(p).parent().unwrap().to_path_buf()).unwrap();
    let step = Json::Object(vec![("step".into(), Json::Str("hype".into())), ("backup".into(), Json::Str(dir.join(old(1)).display().to_string()))]);
    std::fs::write(home.join("sync-last.json"), store::pyjson::dumps(&Json::Object(vec![("app".into(), Json::Str("traktor".into())),
        ("steps".into(), Json::List(vec![step]))]))).unwrap();
    let edit = |colour: &str| { lib.cli(&["edit", lib.files[0].to_str().unwrap(), "--colour", colour]); };
    let live = || names(dir).into_iter().filter(|n| !n.contains(".written")).count();
    edit("Red");
    assert_eq!(live(), 15, "nothing is deleted before the choice");

    let web = lib.web();
    let row = web.get("/api/setup");
    let row = at(&row, "backups");
    assert!(matches!(at(row, "keep"), Json::Null));
    // 15 writes (one the sync's) and 14 settings: 4 and 4 past the newest 10
    assert_eq!((int(at(row, "count")), int(at(row, "spare"))), (29, 8));
    let (st, dry) = web.post("/api/traktor/backups", r#"{"keep": 10, "dry_run": true}"#);
    assert_eq!((st, int(at(&dry, "spare")), live()), (200, 8, 15));
    assert_eq!(web.post("/api/traktor/backups", r#"{"keep": 3}"#).0, 400);
    let (st, r) = web.post("/api/traktor/backups", r#"{"keep": 10}"#);
    assert_eq!((st, int(at(&r, "deleted")), int(at(&r, "spare")), int(at(&r, "keep"))), (200, 8, 0, 10));
    let there = |k: usize| dir.join(old(k)).exists();
    assert!(there(1) && !there(0) && !there(2) && there(5), "{:?}", names(dir));
    assert!(!dir.join(format!("{}.written-sha1", old(0))).exists());

    edit("Blue");
    assert_eq!(live(), 11, "the newest 10 and the sync's");
    assert!(there(1) && !there(5) && there(6));
    web.post("/api/traktor/backups", r#"{"keep": "all"}"#);
    edit("Green");
    assert_eq!(live(), 12);
    assert!(dir.join("collection.nml.before-fix-20261101").exists());
    lib.cli(&["traktor", "--undo"]);
}

/// Rekordbox's backups follow the same choice: not asked yet, the newest 10 (as they always were); a choice made, that
/// many; "all", none deleted; the last sync's undo backup stays whatever its age.
#[test]
fn rekordbox_backups_follow_the_choice() {
    let lib = library();
    if rekordbox_running() {
        eprintln!("skipped: Rekordbox is running on this computer");
        return;
    }
    lib.scan();
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    let dir = lib.data.join("rekordbox-backups");
    let made: Vec<std::path::PathBuf> = (0..14).map(|k| library::rbwrite::backup(&db, &dir, &format!("20261101-1000{k:02}"), None, &[]).unwrap()).collect();
    let step = Json::Object(vec![("step".into(), Json::Str("hype".into())), ("backup".into(), Json::Str(made[1].display().to_string()))]);
    std::fs::write(lib.data.join("sync-last.json"), store::pyjson::dumps(&Json::Object(vec![("app".into(), Json::Str("rekordbox".into())),
        ("steps".into(), Json::List(vec![step]))]))).unwrap();
    let count = || std::fs::read_dir(&dir).unwrap().count();
    let web = lib.web();
    let row = web.get("/api/setup");
    let row = at(&row, "backups");
    assert!(matches!(at(row, "keep"), Json::Null));
    assert_eq!((int(at(row, "count")), int(at(row, "spare"))), (14, 3), "the sync's stays");
    let (st, r) = web.post("/api/traktor/backups", r#"{"keep": 10}"#);
    assert_eq!((st, int(at(&r, "deleted")), int(at(&r, "spare"))), (200, 3, 0));
    assert!(made[1].exists() && !made[0].exists() && !made[2].exists() && made[4].exists());
    let edit = |colour: &str| { lib.cli(&["edit", lib.files[0].to_str().unwrap(), "--colour", colour]); };
    edit("Red");
    assert_eq!(count(), 11, "the newest 10 and the sync's");
    assert!(made[1].exists() && !made[4].exists());
    web.post("/api/traktor/backups", r#"{"keep": "all"}"#);
    edit("Blue");
    assert_eq!(count(), 12);
}

/// Undo's preview on Rekordbox: what putting the newest backup back changes, as Traktor's says, and nothing left beside
/// master.db or in the backup by reading them.
#[test]
fn rekordbox_undo_preview() {
    let lib = library();
    if rekordbox_running() {
        eprintln!("skipped: Rekordbox is running on this computer");
        return;
    }
    lib.scan();
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    let web = lib.web();
    assert_eq!(web.get("/api/undo/preview"), Json::Object(vec![]), "no backup yet");
    let a = &lib.files[0];
    lib.cli(&["edit", a.to_str().unwrap(), "--colour", "Red", "--genre", "Acid Trance"]);
    let files = |d: &Path| { let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect(); v.sort(); v };
    let (beside, backup) = (files(db.parent().unwrap()), files(&lib.rb_backups()[0]));
    let p = web.get("/api/undo/preview?action=traktor_undo");
    let rows = list(at(&p, "track_changes"));
    assert_eq!(rows.len(), 1, "{}", store::pyjson::dumps(&p));
    assert_eq!(str_of(at(&rows[0], "path")), a.to_str().unwrap());
    let ch: Vec<(String, String, String)> = list(at(&rows[0], "changes")).iter()
        .map(|c| (str_of(at(c, "field")).into(), str_of(at(c, "from")).into(), str_of(at(c, "to")).into())).collect();
    assert!(ch.contains(&("colour".into(), "Red".into(), "".into())), "{ch:?}");
    assert!(ch.iter().any(|c| c.0 == "genre" && c.1 == "Acid Trance"), "{ch:?}");
    assert_eq!((files(db.parent().unwrap()), files(&lib.rb_backups()[0])), (beside, backup));
}
