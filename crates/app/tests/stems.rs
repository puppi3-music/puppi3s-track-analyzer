//! Traktor's generated stems through the page's jobs: the check (GET /api/stems), a relink of an orphan stem (picked by
//! its tick) with the stems flag set, its undo, and a left-over stem sent to the Trash only when ticked.

mod common;
use common::*;
use std::path::{Path, PathBuf};
use store::pyjson::Json;

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64(d: &[u8]) -> String {
    let mut out = String::new();
    for c in d.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// A made-up AUDIO_ID (64 bytes, as the stem name's hash takes them) and the stem ID Traktor gives it.
fn audio_id(seed: u8) -> (String, String) {
    let a = b64(&[seed; 64]);
    let id = library::stems::stem_id(&a).unwrap().1;
    (a, id)
}

fn atom(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    [&((body.len() + 8) as u32).to_be_bytes()[..], name, body].concat()
}

/// A small MP4 as a stem file is to the check: an artist and a title tag, and a length (`seconds`, from mvhd).
fn stem_mp4(path: &Path, artist: &str, title: &str, seconds: u32) {
    let text = |name: &[u8; 4], v: &str| atom(name, &atom(b"data", &[&[0, 0, 0, 1, 0, 0, 0, 0][..], v.as_bytes()].concat()));
    let mvhd = atom(b"mvhd", &[&[0u8; 12][..], &1000u32.to_be_bytes(), &(seconds * 1000).to_be_bytes(), &[0u8; 80]].concat());
    let ilst = atom(b"ilst", &[text(b"\xa9ART", artist), text(b"\xa9nam", title)].concat());
    let hdlr = atom(b"hdlr", &[&[0u8; 8][..], b"mdirappl", &[0u8; 9]].concat());
    let meta = atom(b"meta", &[&[0u8; 4][..], &hdlr, &ilst].concat());
    let moov = atom(b"moov", &[mvhd, atom(b"udta", &meta)].concat());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, [atom(b"ftyp", b"isom\0\0\x02\0isomiso2mp41"), moov].concat()).unwrap();
}

fn stem_path(root: &Path, id: &str) -> PathBuf {
    root.join(library::stems::shard_of_id(id).unwrap()).join(format!("{id}.stem.mp4"))
}

fn strs(j: &Json, key: &str) -> Vec<String> {
    list(at(j, key)).iter().map(|x| str_of(x).to_string()).collect()
}

/// Track 0 lost its stem (the file still has an old ID's name), track 1 has its stem but no flag, and a stem of a
/// track that isn't in the collection is left over.
#[test]
fn an_orphan_stem_is_relinked_and_put_back() {
    let lib = library();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    let tk = lib.nml.parent().unwrap().to_path_buf();
    let root = lib.tmp.0.join("Stems");
    let settings = tk.join("Traktor Settings.tsi");
    let tsi = std::fs::read_to_string(&settings).unwrap().replace("</TraktorSettings>",
        &format!("<Entry Name=\"Browser.Dir.GeneratedStems\" Type=\"3\" Value=\"{}\"></Entry></TraktorSettings>", esc(&settings_path(&root))));
    std::fs::write(&settings, tsi).unwrap();
    let ids: Vec<(String, String)> = (0..3).map(|i| audio_id(i + 1)).collect();
    let mut nml = std::fs::read_to_string(&lib.nml).unwrap();
    for (a, _) in &ids {
        nml = nml.replacen("<ENTRY MODIFIED_DATE=", &format!("<ENTRY AUDIO_ID=\"{a}\" MODIFIED_DATE="), 1);
    }
    std::fs::write(&lib.nml, &nml).unwrap();
    let title = |i: usize| lib.files[i].file_stem().unwrap().to_string_lossy().into_owned();
    let (_, old) = audio_id(9);
    let (_, gone) = audio_id(10);
    stem_mp4(&stem_path(&root, &old), "Test", &title(0), 3);
    stem_mp4(&stem_path(&root, &ids[1].1), "Test", &title(1), 3);
    stem_mp4(&stem_path(&root, &gone), "Somebody", "Not Here", 3);
    let flags = |i: usize| attr(info_of(&entries(&lib.nml), &lib.files[i]), "FLAGS").unwrap().parse::<i64>().unwrap();
    assert_eq!((flags(0) & 64, flags(1) & 64), (0, 0));

    let web = lib.web();
    let st = web.get("/api/setup");
    assert!(!at(at(&st, "stems"), "undo").truthy());
    let c = web.get("/api/stems");
    assert_eq!((int(at(&c, "tracks")), int(at(&c, "orphans")), list(at(&c, "flag_missing")).len()), (4, 2, 1));
    let moves = list(at(&c, "moves"));
    assert_eq!(moves.len(), 1, "{}", store::pyjson::dumps(&c));
    assert_eq!((str_of(at(&moves[0], "id")), str_of(at(&moves[0], "to_id"))), (old.as_str(), ids[0].1.as_str()));
    let left = list(at(&c, "leftovers"));
    assert_eq!((left.len(), str_of(at(&left[0], "id")), str_of(at(&left[0], "why"))), (1, gone.as_str(), "no_match"));

    // no tick: only the flag is set, nothing moves
    let pick = Json::List(vec![Json::Str(format!("{old}={}", ids[0].1))]);
    let only = |l: Json| Json::Object(vec![("only".into(), l)]);
    let j = job(&web, "stems_fix", only(Json::List(vec![])), true);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    let r = at(&j, "result");
    assert_eq!((int(at(r, "relinked")), int(at(r, "flags_set"))), (0, 1));
    // the tick: a preview, then the write
    let r = at(&job(&web, "stems_fix", only(pick.clone()), true), "result").clone();
    assert_eq!((int(at(&r, "relinked")), list(at(&r, "track_changes")).len()), (1, 2));
    assert!(stem_path(&root, &old).exists() && flags(0) & 64 == 0, "a preview changes nothing");
    let j = job(&web, "stems_fix", only(pick), false);
    assert_eq!(str_of(at(&j, "undo")), "stems_undo", "{}", store::pyjson::dumps(&j));
    assert!(!stem_path(&root, &old).exists() && stem_path(&root, &ids[0].1).is_file());
    assert_eq!((flags(0) & 64, flags(1) & 64, flags(2) & 64), (64, 64, 0));
    assert!(at(at(&web.get("/api/setup"), "stems"), "undo").truthy());
    let h = web.get("/api/history");
    let top = &list(at(&h, "changes"))[0];
    assert_eq!((str_of(at(top, "undo")), str_of(at(top, "size"))), ("stems_undo", "1 stem relinked, 2 stems flags set"));
    assert!(list(at(&web.get("/api/stems"), "moves")).is_empty());

    let j = job(&web, "stems_undo", Json::Object(vec![]), false);
    assert!(!at(&j, "error").truthy(), "{}", store::pyjson::dumps(&j));
    assert!(stem_path(&root, &old).is_file() && !stem_path(&root, &ids[0].1).exists());
    assert_eq!((flags(0) & 64, flags(1) & 64), (0, 0));
    assert_eq!(std::fs::read_to_string(&lib.nml).unwrap(), nml);
    assert!(!at(at(&web.get("/api/setup"), "stems"), "undo").truthy());
    let h = web.get("/api/history");
    assert!(at(&list(at(&h, "changes"))[0], "undone").truthy());

    // the Trash: only what's ticked, never all of them by default
    let (code, _) = web.post("/api/jobs/start", &body(vec![("action", Json::Str("stems_trash".into())), ("options", Json::Object(vec![])),
                                                              ("dry_run", Json::Bool(true))]));
    assert_eq!(code, 400);
    let r = at(&job(&web, "stems_trash", only(Json::List(vec![Json::Str(gone.clone())])), true), "result").clone();
    assert_eq!(int(at(&r, "would_trash")), 1);
    assert!(stem_path(&root, &gone).is_file());
    if cfg!(target_os = "macos") {
        std::fs::create_dir_all(lib.home.join(".Trash")).unwrap();
        let r = at(&job(&web, "stems_trash", only(Json::List(vec![Json::Str(gone.clone())])), false), "result").clone();
        assert_eq!(int(at(&r, "trashed")), 1, "{}", store::pyjson::dumps(&r));
        assert!(!stem_path(&root, &gone).exists() && lib.home.join(".Trash").join(format!("{gone}.stem.mp4")).is_file());
        assert_eq!(strs(&web.get("/api/stems"), "leftovers"), Vec::<String>::new());
    }
}
