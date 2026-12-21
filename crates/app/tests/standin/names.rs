//! `names`: the DJ app's artist/title into files without those tags, Traktor stamped, and undo (tests/test_names.py
//! ported, docs/RUST-tests.md).

use crate::common;
use common::*;

#[test]
fn names_written_stamped_and_undone() {
    let mut lib = library();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    let nml = lib.nml.clone();
    let (a, b) = (lib.files[0].clone(), lib.files[1].clone());
    set_tag(&b, "artist", "Own Artist"); // a name the file has is never replaced
    // The made-up collection says ARTIST="Test" and the file name as TITLE (Traktor's filler for no tag)
    let text = std::fs::read_to_string(&nml).unwrap();
    let a_stem = a.file_stem().unwrap().to_str().unwrap();
    let text = text.replacen(&format!("TITLE=\"{}\"", esc(a_stem)), "TITLE=\"Real Name\"", 1);
    // Traktor's split of "Ayū - Song" dropped the ū: the artist comes whole from the file's name
    let old = lib.files[2].clone();
    let c = old.with_file_name("Ayū - Song.flac");
    std::fs::rename(&old, &c).unwrap();
    lib.files[2] = c.clone();
    let text = text
        .replace(&format!("TITLE=\"{}\" ARTIST=\"Test\"", esc(old.file_stem().unwrap().to_str().unwrap())),
                 "TITLE=\"Song\" ARTIST=\"Ay\"")
        .replace(&format!("FILE=\"{}\"", esc(old.file_name().unwrap().to_str().unwrap())),
                 &format!("FILE=\"{}\"", c.file_name().unwrap().to_str().unwrap()));
    std::fs::write(&nml, text).unwrap();
    lib.scan();
    let before = std::fs::read(&nml).unwrap();

    // the Tracks tab shows Traktor's names where the file has none (not a title that's only the file name)
    {
        let web = lib.web();
        let tracks = web.get("/api/tracks");
        let row = |p: &std::path::Path| {
            list(at(&tracks, "tracks")).iter().find(|r| str_of(at(r, "path")) == p.to_str().unwrap()).unwrap().clone()
        };
        let names = |r: &Json| get(r, "names_from_dj").map(|l| list(l).iter().map(|x| str_of(x).to_string()).collect::<Vec<_>>());
        let ra = row(&a);
        assert_eq!((str_of(at(&ra, "artist")), str_of(at(&ra, "title"))), ("Test", "Real Name"));
        assert_eq!(names(&ra), Some(vec!["artist".to_string(), "title".to_string()]));
        let rb = row(&b);
        assert_eq!(str_of(at(&rb, "artist")), "Own Artist");
        assert!(get(&rb, "title").is_none() && names(&rb).is_none());
        let rc = row(&c);
        assert_eq!((str_of(at(&rc, "artist")), str_of(at(&rc, "title"))), ("Ayū", "Song"));
        assert_eq!(names(&rc), Some(vec!["artist".to_string(), "title".to_string()]));
    }

    let n = lib.files.len() as i64;
    assert!(get(&lib.cli(&["names", "--dry-run"]).json(), "track_changes").is_none()); // not in the terminal
    let out = lib.job_json(&["names", "--dry-run"]);
    assert_eq!(int(at(&out, "would_write")), n - 1); // b keeps its own artist and has no title but its name
    assert!(list(at(&out, "examples")).iter().any(|x| str_of(x).contains("Real Name")));
    assert_eq!(int(at(&out, "would_rename_in_traktor")), 1);
    assert!(list(at(&out, "examples")).iter().any(|x| str_of(x).contains("artist (empty) → “Ayū”, title (empty) → “Song”, artist in Traktor “Ay” → “Ayū”")));
    // file by file for the page: which field, where, from what to what
    let changes = |out: &Json| -> Vec<[String; 4]> {
        let f = list(at(out, "track_changes")).iter().find(|f| str_of(at(f, "file")) == "Ayū - Song.flac").unwrap().clone();
        list(at(&f, "changes")).iter().map(|c| ["in", "field", "from", "to"].map(|k| str_of(at(c, k)).to_string())).collect()
    };
    let going = [["file", "artist", "", "Ayū"], ["file", "title", "", "Song"], ["Traktor", "artist", "Ay", "Ayū"]].map(|c| c.map(String::from));
    assert_eq!(list(at(&out, "track_changes")).len() as i64, n - 1);
    assert_eq!(changes(&out), going);
    assert_eq!(std::fs::read(&nml).unwrap(), before);
    assert_eq!(tag(&a, "artist"), None);

    let out = lib.job_json(&["names"]);
    assert_eq!(int(at(&out, "written")), n - 1);
    assert_eq!(changes(&out), going);
    assert_eq!(int(at(&out, "stamped_in_traktor")), n - 1);
    assert_eq!((tag(&a, "artist").as_deref(), tag(&a, "title").as_deref()), (Some("Test"), Some("Real Name")));
    assert_eq!(tag(&b, "artist").as_deref(), Some("Own Artist"));
    assert_eq!(tag(&b, "title"), None); // its Traktor title is only the file name
    assert_eq!((tag(&c, "title").as_deref(), tag(&c, "artist").as_deref()), (Some("Song"), Some("Ayū")));
    // Traktor's cut name is made whole too, and no other
    assert_eq!(int(at(&out, "renamed_in_traktor")), 1);
    assert_eq!((entry_attr(&nml, &c, "ARTIST").as_deref(), entry_attr(&nml, &c, "TITLE").as_deref()), (Some("Ayū"), Some("Song")));
    assert_eq!(entry_attr(&nml, &a, "ARTIST").as_deref(), Some("Test"));
    let stamp = |p: &std::path::Path| {
        format!("{} {}", entry_attr(&nml, p, "MODIFIED_DATE").unwrap(), entry_attr(&nml, p, "MODIFIED_TIME").unwrap())
    };
    assert_eq!(stamp(&a), library::traktor::file_stamp(a.to_str().unwrap()).unwrap());
    assert_eq!(entry_attr(&nml, &b, "MODIFIED_TIME").as_deref(), Some("40000")); // untouched
    let row: (String, String) = lib.db()
        .query_row("SELECT artist, title FROM tracks WHERE path=?1", [a.to_str().unwrap()], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!(row, ("Test".to_string(), "Real Name".to_string()));
    assert!(get(&out, "backup").is_some_and(Json::truthy));
    assert_eq!(int(at(&lib.cli(&["names", "--dry-run"]).json(), "would_write")), 0);

    let coming = going.map(|[place, field, from, to]| [place, field, to, from]);
    assert_eq!(changes(&lib.job_json(&["names", "--undo", "--dry-run"])), coming);
    let out = lib.job_json(&["names", "--undo"]);
    assert_eq!(changes(&out), coming);
    assert_eq!(int(at(&out, "restored")), n - 1);
    assert_eq!((entry_attr(&nml, &c, "ARTIST").as_deref(), tag(&c, "artist")), (Some("Ay"), None));
    assert_eq!(stamp(&c), library::traktor::file_stamp(c.to_str().unwrap()).unwrap());
    assert_eq!((tag(&a, "artist"), tag(&a, "title")), (None, None));
    assert_eq!(tag(&b, "artist").as_deref(), Some("Own Artist"));
    assert_eq!(stamp(&a), library::traktor::file_stamp(a.to_str().unwrap()).unwrap());
    assert_eq!(int(at(&lib.cli(&["names", "--undo", "--dry-run"]).json(), "would_restore")), 0);
}

/// Files named some other way since their scan: the bar still counts them, so the write has something to do (the
/// analyzer's rows, Traktor's stamps, a name Traktor cut short) and leaves the files' tags alone, as its undo does.
#[test]
fn names_the_files_got_since_the_scan() {
    let mut lib = library();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    let old = lib.files[0].clone();
    let f = old.with_file_name("Ayū - Song.flac");
    std::fs::rename(&old, &f).unwrap();
    lib.files[0] = f.clone();
    let nml = lib.nml.clone();
    let text = std::fs::read_to_string(&nml).unwrap()
        .replace(&format!("TITLE=\"{}\" ARTIST=\"Test\"", esc(old.file_stem().unwrap().to_str().unwrap())), "TITLE=\"Song\" ARTIST=\"Ay\"")
        .replace(&format!("FILE=\"{}\"", esc(old.file_name().unwrap().to_str().unwrap())), "FILE=\"Ayū - Song.flac\"");
    std::fs::write(&nml, text).unwrap();
    lib.scan();
    for p in &lib.files {
        set_tag(p, "artist", if *p == f { "Ayū" } else { "Test" });
    }
    set_tag(&f, "title", "Song");
    let n = lib.files.len() as i64;
    let waiting = || list(at(&lib.web().get("/api/tracks"), "tracks")).iter().filter(|t| get(t, "names_from_dj").is_some()).count() as i64;
    assert_eq!(waiting(), n);

    let out = lib.job_json(&["names", "--dry-run"]);
    assert_eq!((int(at(&out, "would_write")), int(at(&out, "would_mark_up_to_date"))), (0, n));
    let told = store::pyjson::dumps(at(&out, "track_changes"));
    assert!(told.matches("\"field\"").count() == 1 && told.contains(r#""field": "artist", "from": "Ay""#) && told.contains(r#""in": "Traktor""#), "{told}");
    let bytes = std::fs::read(&f).unwrap();
    let out = lib.job_json(&["names"]);
    assert_eq!((int(at(&out, "written")), int(at(&out, "marked_up_to_date")), int(at(&out, "stamped_in_traktor"))), (0, n, n));
    assert!(std::fs::read(&f).unwrap() == bytes, "the file was touched");
    assert_eq!(entry_attr(&nml, &f, "ARTIST").as_deref(), Some("Ayū"));
    assert_eq!(waiting(), 0);

    let out = lib.job_json(&["names", "--undo"]);
    assert_eq!(int(at(&out, "restored")), 1);
    assert_eq!((entry_attr(&nml, &f, "ARTIST").as_deref(), tag(&f, "artist").as_deref()), (Some("Ay"), Some("Ayū")));
}

/// With Rekordbox: its artist cut short is made whole there too (a new artist row), with one backup, and the undo puts
/// the old one back, as Traktor's entry is.
#[test]
fn names_renamed_in_rekordbox() {
    let mut lib = library();
    if rekordbox_running() {
        eprintln!("skipped: Rekordbox is running on this computer");
        return;
    }
    let old = lib.files[2].clone();
    let c = old.with_file_name("Ayū - Song.flac");
    std::fs::rename(&old, &c).unwrap();
    lib.files[2] = c.clone();
    let db = lib.master_db(&[], None, &[]);
    let con = rb_open(&db);
    rb_insert(&con, "djmdArtist", &[("ID", rusqlite::types::Value::Text("77".into())), ("Name", rusqlite::types::Value::Text("Ay".into()))]);
    con.execute("UPDATE djmdContent SET ArtistID = '77', Title = 'Song' WHERE ID = '3'", []).unwrap();
    drop(con);
    lib.choose_rekordbox(&db);
    lib.scan();
    let names = || rb_query(&db, "SELECT a.Name, c.Title FROM djmdContent c LEFT JOIN djmdArtist a ON a.ID = c.ArtistID WHERE c.ID = '3'").remove(0);
    let before = std::fs::read(&db).unwrap();
    let prev = lib.job_json(&["names", "--dry-run"]);
    assert_eq!(int(at(&prev, "would_rename_in_traktor")), 1, "{}", store::pyjson::dumps(&prev));
    assert!(list(at(&prev, "examples")).iter().any(|x| str_of(x).contains("artist in Rekordbox “Ay” → “Ayū”")), "{}", store::pyjson::dumps(&prev));
    assert_eq!(std::fs::read(&db).unwrap(), before);
    let out = lib.job_json(&["names"]);
    assert_eq!(int(at(&out, "renamed_in_traktor")), 1, "{}", store::pyjson::dumps(&out));
    assert_eq!(names(), ["Ayū", "Song"]);
    assert_eq!(tag(&c, "artist").as_deref(), Some("Ayū"));
    assert_eq!(lib.rb_backups().len(), 1);
    lib.job_json(&["names", "--undo"]);
    assert_eq!(names(), ["Ay", "Song"]);
    assert_eq!(tag(&c, "artist"), None);
}
