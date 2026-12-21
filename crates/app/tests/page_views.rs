//! The Tracks tab's saved views (docs/UX.md A4): POST /api/views keeps them in settings.json, /api/libraries lists them.

mod common;
use common::*;

fn s(t: &str) -> Json {
    Json::Str(t.into())
}

fn change(web: &Web, pairs: Vec<(&str, Json)>) -> (u16, Json) {
    web.post("/api/views", &body(pairs))
}

fn save(web: &Web, name: &str, q: &str, sort: &str) -> (u16, Json) {
    change(web, vec![("do", s("save")), ("name", s(name)), ("q", s(q)), ("sort", s(sort))])
}

/// The views the page is given, as "name|q|sort".
fn views(web: &Web) -> Vec<String> {
    let l = web.get("/api/libraries");
    list(at(&l, "views")).iter().map(|v| ["name", "q", "sort"].map(|k| str_of(at(v, k))).join("|")).collect()
}

#[test]
fn saved_renamed_and_removed() {
    let lib = library();
    let web = lib.web();
    assert_eq!(views(&web), Vec::<String>::new());
    let (st, r) = save(&web, "  Peak   time ", "hype:>=8 genre:\"Tech House\"", "-bpm");
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&r));
    assert_eq!(list(at(&r, "views")).len(), 1);
    assert_eq!(save(&web, "Warm-up", "bpm:<=122", "track").0, 200);
    let (peak, warm) = ("Peak time|hype:>=8 genre:\"Tech House\"|-bpm", "Warm-up|bpm:<=122|track");
    assert_eq!(views(&web), [peak, warm]);
    // saved again under its name (whatever its case): replaced in its place
    assert_eq!(save(&web, "PEAK TIME", "hype:>=9", "key").0, 200);
    assert_eq!(views(&web), ["PEAK TIME|hype:>=9|key", warm]);
    let rename = |a: &str, b: &str| change(&web, vec![("do", s("rename")), ("name", s(a)), ("to", s(b))]).0;
    assert_eq!(rename("peak time", "Peak"), 200);
    assert_eq!(rename("peak", "warm-UP"), 400); // taken
    assert_eq!(rename("gone", "x"), 400);
    assert_eq!(views(&web), ["Peak|hype:>=9|key", warm]);
    // removed, and put back where it was (the page's Undo)
    assert_eq!(change(&web, vec![("do", s("remove")), ("name", s("Peak"))]).0, 200);
    assert_eq!(views(&web), [warm]);
    assert_eq!(change(&web, vec![("do", s("remove")), ("name", s("Peak"))]).0, 400);
    let back = vec![("do", s("save")), ("name", s("Peak")), ("q", s("hype:>=9")), ("sort", s("key")), ("at", Json::Int(0))];
    assert_eq!(change(&web, back).0, 200);
    assert_eq!(views(&web), ["Peak|hype:>=9|key", warm]);
    // the other settings stay, and a page started again has the views
    let t = std::fs::read_to_string(lib.data.join("settings.json")).unwrap();
    assert!(t.contains("\"mode\""), "{t}");
    drop(web);
    assert_eq!(views(&lib.web()), ["Peak|hype:>=9|key", warm]);
}

#[test]
fn checked() {
    let lib = library();
    let web = lib.web();
    let (long_name, long_q) = ("n".repeat(61), "q".repeat(1001));
    for (name, q, sort) in [("", "q", "bpm"), ("  ", "q", "bpm"), (long_name.as_str(), "q", "bpm"), ("n", long_q.as_str(), "bpm"), ("n", "q", "a b"), ("n", "a\nb", "bpm")] {
        assert_eq!(save(&web, name, q, sort).0, 400, "{name:?} {sort:?}");
    }
    assert_eq!(change(&web, vec![("do", s("drop"))]).0, 400);
    let b = body(vec![("do", s("save")), ("name", s("n")), ("q", s("q")), ("sort", s("bpm"))]);
    assert_eq!(web.request_from("http://evil.example", "POST", "/api/views", Some(&b)).0, 403);
    assert_eq!(views(&web), Vec::<String>::new());
    for i in 0..50 {
        assert_eq!(save(&web, &format!("v{i}"), "q", "").0, 200);
    }
    assert_eq!(save(&web, "one more", "q", "").0, 400);
    assert_eq!(save(&web, "v7", "other", "").0, 200); // replacing one isn't one more
    assert_eq!(views(&web).len(), 50);
    // a hand-edited file: what isn't a view is left out
    std::fs::write(lib.data.join("settings.json"), r#"{"mode": "full", "views": [1, {"name": "ok", "q": "a"}, {"q": "b"}, {"name": "x", "q": 3}]}"#).unwrap();
    assert_eq!(views(&web), ["ok|a|"]);
    std::fs::write(lib.data.join("settings.json"), r#"{"views": "none"}"#).unwrap();
    assert_eq!(views(&web), Vec::<String>::new());
}
