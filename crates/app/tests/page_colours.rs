//! The Colours tab's keep-always list: Forget takes exactly one track off it (tests/test_colour_kept.py ported,
//! docs/RUST-tests.md), and names its tracks by title and artist (docs/UX.md L4). The Tracks tab's Set colour (A5).

mod common;
use common::*;

/// Marks `paths` on the page: a colour's name picks it, null takes a mark back.
fn mark(web: &Web, paths: &[&std::path::Path], action: Json) -> (u16, Json) {
    let paths = Json::List(paths.iter().map(|p| Json::Str(p.to_str().unwrap().into())).collect());
    web.post("/api/colours/mark", &body(vec![("paths", paths), ("action", action)]))
}

/// The colour picked for a track and not written yet, as the Tracks tab's list has it.
fn picked(web: &Web, path: &std::path::Path) -> Option<String> {
    list(at(&web.get("/api/tracks?lib=native"), "tracks")).iter().find(|t| str_of(at(t, "path")) == path.to_str().unwrap())
        .and_then(|t| get(t, "colour_set")).map(|c| str_of(c).to_string())
}

/// Set colour on the Tracks tab, with no colour model: marked, previewed, written with the marks, undone.
#[test]
fn colours_picked_on_the_tracks_tab() {
    if traktor_running() {
        return;
    }
    let lib = library();
    lib.scan();
    let web = lib.web();
    let (a, b) = (&lib.files[0], &lib.files[1]);
    let colour = |f: &std::path::Path| attr(info_of(&entries(&lib.nml), f), "COLOR").map(str::to_string).filter(|c| c != "0");
    let red = || Json::Str("Red".into());
    let (st, r) = mark(&web, &[a, b], red());
    assert_eq!((st, int(at(&r, "set")), int(at(&r, "already"))), (200, 2, 0));
    assert_eq!((picked(&web, a).as_deref(), picked(&web, b).as_deref()), (Some("Red"), Some("Red")));
    assert_eq!(mark(&web, &[b], Json::Null).0, 200);
    assert_eq!(picked(&web, b), None);
    assert_eq!(colour(a), None); // nothing written yet

    let j = job(&web, "colors_write_marked", Json::Object(vec![]), true);
    assert!(at(at(at(&j, "result"), "traktor"), "changes") == &Json::List(vec![Json::Str(format!("{}: (none) → Red", a.file_name().unwrap().to_str().unwrap()))]),
            "{}", store::pyjson::dumps(&j));
    let told = |r: &Json| store::pyjson::dumps(get(r, "track_changes").unwrap_or(&Json::Null));
    let row = |from: &str, to: &str| format!(r#"[{{"path": {}, "file": {}, "changes": [{{"field": "colour", "from": "{from}", "to": "{to}"}}]}}]"#,
        store::pyjson::dumps(&Json::Str(a.to_str().unwrap().into())), store::pyjson::dumps(&Json::Str(a.file_name().unwrap().to_str().unwrap().into())));
    assert_eq!(told(at(at(&j, "result"), "traktor")), row("", "Red"));
    assert_eq!((colour(a), picked(&web, a).as_deref()), (None, Some("Red"))); // a preview keeps the mark
    let j = job(&web, "colors_write_marked", Json::Object(vec![]), false);
    assert!(at(at(&j, "result"), "changed").truthy(), "{}", store::pyjson::dumps(&j));
    assert_eq!((colour(a).as_deref(), colour(b), picked(&web, a)), (Some("1"), None, None));
    assert_eq!(told(&web.get("/api/undo/preview?action=traktor_undo")), row("Red", "")); // what its undo puts back

    // it has that colour now: nothing to write; another one goes from Red
    let (_, r) = mark(&web, &[a], red());
    assert_eq!((int(at(&r, "set")), int(at(&r, "already")), picked(&web, a)), (0, 1, None));
    mark(&web, &[a], Json::Str("Blue".into()));
    assert_eq!(picked(&web, a).as_deref(), Some("Blue"));
    // the last write undone: the colour isn't the one it was picked over, so the pick is gone
    job(&web, "traktor_undo", Json::Object(vec![]), false);
    assert_eq!((colour(a), picked(&web, a)), (None, None));
    let j = job(&web, "colors_write_marked", Json::Object(vec![]), false);
    assert_eq!((colour(a), at(at(&j, "result"), "changed").truthy()), (None, false), "{}", store::pyjson::dumps(&j));

    let (st, r) = mark(&web, &[std::path::Path::new("/nowhere.flac")], red());
    assert!(st >= 400, "{}", store::pyjson::dumps(&r));
    assert!(mark(&web, &[a], Json::Str("Pink".into())).0 >= 400);
}

/// The same into Rekordbox, over no colour and over one.
#[test]
fn colours_picked_go_to_rekordbox() {
    if rekordbox_running() {
        return;
    }
    let lib = library();
    let db = lib.master_db(&[(1, 2)], None, &[]);
    lib.choose_rekordbox(&db);
    lib.scan();
    let web = lib.web();
    let colours = || rb_query(&db, "SELECT ColorID FROM djmdContent ORDER BY CAST(ID AS INTEGER) LIMIT 3").into_iter().map(|mut r| r.remove(0)).collect::<Vec<_>>();
    let was = colours();
    assert_eq!(mark(&web, &[&lib.files[0], &lib.files[1]], Json::Str("Blue".into())).0, 200);
    let j = job(&web, "colors_write_marked", Json::Object(vec![]), false);
    let now = colours();
    assert!(now[0] == now[1] && now[0] != was[0] && now[1] != was[1] && now[2] == was[2], "{was:?} {now:?} {}", store::pyjson::dumps(&j));
    assert_eq!(picked(&web, &lib.files[0]), None);
}

#[test]
fn forget_takes_only_that_track_off() {
    let lib = library();
    for name in ["Song.flac", "Song.flac remix.flac"] { // the second's path contains the first's
        write_flac(&lib.music.join("Kept").join(name), 330.0, 3.0);
    }
    lib.scan();
    let mut kept: Vec<String> = lib.db().prepare("SELECT path FROM tracks WHERE path LIKE '%Kept%' ORDER BY path").unwrap()
        .query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(kept.len(), 2);
    let (a, b) = (kept.remove(0), kept.remove(0));
    assert!(b.contains(&a));
    rusqlite::Connection::open(lib.data.join("collection.db")).unwrap().execute("UPDATE tracks SET artist = 'Kalo Vane', title = 'Night Drive' WHERE path = ?1", [&b]).unwrap();
    let web = lib.web();
    let paths = |v: &[&str]| Json::List(v.iter().map(|p| Json::Str(p.to_string())).collect());
    let (st, r) = web.post("/api/hold", &body(vec![("paths", paths(&[&a, &b])), ("kind", Json::Str("colour".into())),
                                                   ("on", Json::Bool(true))]));
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&r));
    let (st, out) = web.post("/api/colours/forget", &body(vec![("paths", paths(&[&a]))]));
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&out));
    let names = |j: &Json, k: &str, f: &dyn Fn(&Json) -> String| list(at(j, k)).iter().map(f).collect::<Vec<_>>();
    assert_eq!(names(&out, "forgotten", &|x| str_of(x).to_string()), ["Song.flac"]);
    assert_eq!(names(&out, "always_kept", &|x| str_of(at(x, "path")).to_string()), [b.clone()]);
    let now = web.get("/api/colours/kept");
    assert_eq!(names(&now, "always_kept", &|x| str_of(at(x, "path")).to_string()), [b.clone()]);
    for j in [&out, &now] { // the page shows the name, the file on hover
        let row = &list(at(j, "always_kept"))[0];
        assert_eq!((str_of(at(row, "title")), str_of(at(row, "artist")), str_of(at(row, "file"))), ("Night Drive", "Kalo Vane", "Song.flac remix.flac"));
    }
}

// ---- the review -------------------------------------------------------------------------------------------------------

/// Gives each of `files` a colour in the collection ("": none), as Traktor would save it.
fn colour_in_traktor(lib: &Lib, files: &[(&std::path::Path, &str)]) {
    let mut all = lib.files.clone();
    all.extend(files.iter().map(|f| f.0.to_path_buf()).filter(|f| !lib.files.contains(f)));
    let nml: Vec<String> = collection_nml(&all, &[]).split("<ENTRY MODIFIED_DATE").map(str::to_string).collect();
    let mut out = nml[0].clone();
    for (i, entry) in nml[1..].iter().enumerate() {
        let colour = files.iter().find(|f| f.0 == all[i].as_path()).map_or("", |f| f.1);
        let with = if colour.is_empty() { "<INFO ".to_string() } else { format!("<INFO COLOR=\"{}\" ", traktor_colour(colour)) };
        out += &format!("<ENTRY MODIFIED_DATE{}", entry.replacen("<INFO ", &with, 1));
    }
    std::fs::write(&lib.nml, out).unwrap();
}

/// A colour model of your own that says each of `files`, Red to you, sounds Violet, over the recolour threshold.
fn review_model(lib: &Lib, files: &[&std::path::Path]) {
    let s = |t: &str| Json::Str(t.into());
    let o = |v: Vec<(&str, Json)>| Json::Object(v.into_iter().map(|(k, j)| (k.to_string(), j)).collect());
    let dis = files.iter().map(|f| o(vec![("file", s(f.file_name().unwrap().to_str().unwrap())), ("path", s(f.to_str().unwrap())), ("your_colour", s("Red")),
        ("sounds_like", s("Violet")), ("position", Json::Float(6.0)), ("gap", Json::Float(5.0))])).collect();
    let bundle = o(vec![("kind", s("scale")), ("name", s("test")), ("trained_at", s("2026-12-01 10:00")), ("metrics", o(vec![("exact", Json::Float(0.5))])),
        ("disagreements", Json::List(dis)), ("cv", o(vec![("position", Json::List(vec![Json::Float(6.0); 60])), ("truth", Json::List(vec![Json::Int(6); 60]))]))]);
    std::fs::write(lib.data.join("my_colors.json"), store::pyjson::dumps(&o(vec![("format", Json::Int(1)), ("bundle", bundle)]))).unwrap();
}

/// A library of `n` tracks, all Red in Traktor, that the model says sound Violet.
fn reviewed(n: usize) -> (Lib, Vec<std::path::PathBuf>) {
    let lib = library();
    let files: Vec<_> = (0..n).map(|i| lib.music.join("Review").join(format!("Track {i}.flac"))).collect();
    for (i, f) in files.iter().enumerate() {
        write_flac(f, 300.0 + 10.0 * i as f64, 3.0);
    }
    colour_in_traktor(&lib, &files.iter().map(|f| (f.as_path(), "Red")).collect::<Vec<_>>());
    lib.scan();
    review_model(&lib, &files.iter().map(|f| f.as_path()).collect::<Vec<_>>());
    (lib, files)
}

fn review(web: &Web) -> Json {
    web.get("/api/colours/review?limit=200")
}

fn row<'a>(review: &'a Json, f: &std::path::Path) -> &'a Json {
    list(at(review, "tracks")).iter().find(|t| str_of(at(t, "path")) == f.to_str().unwrap()).unwrap_or_else(|| panic!("{} not listed", f.display()))
}

fn meeting(review: &Json) -> i64 {
    int(at(at(review, "apply_threshold"), "tracks_meeting_it"))
}

/// The Tracks tab's own review of a track.
fn track_review(web: &Web, f: &std::path::Path) -> Option<Json> {
    list(at(&web.get("/api/tracks?lib=native"), "tracks")).iter().find(|t| str_of(at(t, "path")) == f.to_str().unwrap())
        .and_then(|t| get(t, "colour_review")).cloned()
}

fn hold(web: &Web, f: &std::path::Path) {
    let (st, r) = web.post("/api/hold", &body(vec![("paths", Json::List(vec![Json::Str(f.to_str().unwrap().into())])), ("kind", Json::Str("colour".into())), ("on", Json::Bool(true))]));
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&r));
}

/// "Recolour them" leaves the tracks you decided on (marked Keep, a colour picked, kept always), and the count and the
/// "over threshold" chip say the same.
#[test]
fn recolour_them_leaves_what_you_decided() {
    if traktor_running() {
        return;
    }
    let (lib, f) = reviewed(5);
    let web = lib.web();
    let r = review(&web);
    assert_eq!((meeting(&r), at(row(&r, &f[0]), "meets_apply_threshold").truthy()), (5, true), "{}", store::pyjson::dumps(&r));
    assert_eq!(mark(&web, &[&f[1]], Json::Str("keep".into())).0, 200);
    assert_eq!(mark(&web, &[&f[2]], Json::Str("Blue".into())).0, 200);
    hold(&web, &f[3]);
    assert_eq!(mark(&web, &[&f[4]], Json::Str("approve".into())).0, 200);

    let r = review(&web);
    let meets: Vec<bool> = f.iter().map(|p| at(row(&r, p), "meets_apply_threshold").truthy()).collect();
    assert_eq!((meeting(&r), meets), (2, vec![true, false, false, false, true]), "{}", store::pyjson::dumps(&r));
    assert!(at(row(&r, &f[3]), "kept").truthy());
    assert_eq!(str_of(at(row(&r, &f[2]), "colour_set")), "Blue");

    let colours = || f.iter().map(|p| attr(info_of(&lib.entries(), p), "COLOR").unwrap_or("").to_string()).collect::<Vec<_>>();
    let j = job(&web, "colors_recolour", Json::Object(vec![]), true);
    assert_eq!(list(at(at(&j, "result"), "tracks")).len(), 2, "{}", store::pyjson::dumps(&j));
    job(&web, "colors_recolour", Json::Object(vec![]), false);
    assert_eq!(colours(), ["6", "1", "1", "1", "6"]);
    // the marks are still there to write: the keep, and the colour picked
    let r = review(&web);
    assert_eq!((str_of(at(row(&r, &f[1]), "marked")), str_of(at(row(&r, &f[2]), "colour_set"))), ("keep", "Blue"));

    // named one by one, they're refused
    for p in [&f[1], &f[2]] {
        let out = lib.run(&["colors", "review", "--apply", "--yes", "--track", p.to_str().unwrap()]);
        assert!(out.code != 0 && out.both().contains("marked these to keep their colour"), "{}", out.both());
    }
    job(&web, "colors_write_marked", Json::Object(vec![]), false);
    assert_eq!(colours(), ["6", "1", "5", "1", "6"]);
}

/// A colour taken off in the DJ app since training: listed as removed, not counted, not recoloured, its mark dropped.
#[test]
fn a_colour_removed_in_the_dj_app() {
    if traktor_running() {
        return;
    }
    let (lib, f) = reviewed(3);
    let web = lib.web();
    assert_eq!(mark(&web, &[&f[0]], Json::Str("approve".into())).0, 200);
    assert!(track_review(&web, &f[0]).is_some());
    colour_in_traktor(&lib, &[(&f[0], ""), (&f[1], "Blue"), (&f[2], "Red")]);
    let r = review(&web);
    assert!(at(row(&r, &f[0]), "colour_removed").truthy(), "{}", store::pyjson::dumps(&r));
    assert!(get(row(&r, &f[0]), "recoloured").is_none() && get(row(&r, &f[0]), "marked").is_none());
    assert_eq!(str_of(at(row(&r, &f[1]), "recoloured")), "Blue");
    assert_eq!((meeting(&r), int(at(&r, "recoloured_since_training"))), (1, 2));
    assert!(get(row(&r, &f[2]), "colour_removed").is_none() && get(row(&r, &f[2]), "recoloured").is_none());
    let has: Vec<bool> = f.iter().map(|p| track_review(&web, p).is_some()).collect();
    assert_eq!(has, [false, false, true]);
    job(&web, "colors_recolour", Json::Object(vec![]), false);
    let colours: Vec<_> = f.iter().map(|p| attr(info_of(&lib.entries(), p), "COLOR").unwrap_or("").to_string()).collect();
    assert_eq!(colours, ["", "5", "6"]);
}

/// Unmark all takes off the colours picked on the Tracks tab too, also when the page hasn't got the normal library's
/// list: the review names them. A mark past the list's limit is listed all the same.
#[test]
fn the_review_lists_every_mark() {
    let (lib, f) = reviewed(3);
    let web = lib.web();
    let other = &lib.files[0]; // not one the review lists
    assert!(get(&review(&web), "picked_paths").is_none());
    mark(&web, &[other, &f[0]], Json::Str("Blue".into()));
    mark(&web, &[&f[2]], Json::Str("keep".into()));
    let picked: std::collections::HashSet<String> = list(at(&review(&web), "picked_paths")).iter().map(|p| str_of(p).to_string()).collect();
    assert_eq!(picked, [other, &f[0]].into_iter().map(|p| p.to_str().unwrap().to_string()).collect());
    let r = web.get("/api/colours/review?limit=1");
    let listed: Vec<&str> = list(at(&r, "tracks")).iter().map(|t| str_of(at(t, "path"))).collect();
    assert_eq!(listed, [f[0].to_str().unwrap(), f[2].to_str().unwrap()]);
    mark(&web, &[other, &f[0], &f[2]], Json::Null);
    let r = review(&web);
    assert!(get(&r, "picked_paths").is_none() && get(&r, "picked").is_none() && get(&r, "marked").is_none(), "{}", store::pyjson::dumps(&r));
}

/// With a tempo view loaded the profile can't be read, but the review and the kept list can; a held track's review is
/// gone from the Tracks list and back after Forget.
#[test]
fn kept_shows_with_a_view_loaded_and_forget_brings_the_review_back() {
    let (lib, f) = reviewed(2);
    let web = lib.web();
    hold(&web, &f[0]);
    assert!(track_review(&web, &f[0]).is_none() && track_review(&web, &f[1]).is_some());
    let state = Json::Object(vec![("bpm".into(), Json::Int(145)), ("collection".into(), Json::Str(lib.nml.to_str().unwrap().into())),
                                  ("loaded_at".into(), Json::Str("2026-12-01 10:00".into())), ("tracks".into(), Json::Object(vec![]))]);
    let loaded = lib.data.join("tempo-loaded.json");
    std::fs::write(&loaded, store::pyjson::dumps(&state)).unwrap();
    let (st, why) = web.request("GET", "/api/colours/explain", None);
    assert!(st >= 400 && why.contains("back to normal on the page, or: dj-track-analyzer tempo native)"), "{st} {why}"); // core.js forPage rewords it
    assert_eq!(str_of(at(&list(at(&web.get("/api/colours/kept"), "always_kept"))[0], "path")), f[0].to_str().unwrap());
    assert_eq!(meeting(&review(&web)), 1);
    std::fs::remove_file(&loaded).unwrap();
    let (st, _) = web.post("/api/colours/forget", &body(vec![("paths", Json::List(vec![Json::Str(f[0].to_str().unwrap().into())]))]));
    assert_eq!(st, 200);
    assert!(track_review(&web, &f[0]).is_some());
    assert_eq!(meeting(&review(&web)), 2);
}
