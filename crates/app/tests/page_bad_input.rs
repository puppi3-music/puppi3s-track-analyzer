//! What the page's addresses refuse: a tempo view that isn't there, and numbers that aren't any.

mod common;
use common::*;

fn at_folders(lib: &Lib) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(&lib.data).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("at-")).collect();
    v.sort();
    v
}

/// Any ?lib= made an empty data/at-<n>, a library of its own in the View menu from then on.
#[test]
fn a_view_that_isnt_there_is_refused_and_not_made() {
    let lib = library();
    lib.scan();
    let web = lib.web();
    let path = qs(&lib.files[0].display().to_string());
    for v in ["at-999", "999", "at-nan", "nan", "at-inf", "at--inf", "at--5", "at-0", "at-1e400", "at-x"] {
        for url in ["stats?", "tracks?", "hype?", &format!("suggest?path={path}&")] {
            let (st, r) = web.request("GET", &format!("/api/{url}lib={v}"), None);
            assert!(st == if v == "at-x" { 400 } else { 409 }, "{url} {v}: {st} {r}");
            assert!(r.contains("\"error\""), "{url} {v}: {r}");
        }
        assert_eq!(at_folders(&lib), [] as [&str; 0], "{v}");
    }
    // one that's there is read; a folder the app wouldn't read it from isn't listed
    let copy = |n: &str| {
        std::fs::create_dir(lib.data.join(n)).unwrap();
        std::fs::copy(lib.data.join("collection.db"), lib.data.join(n).join("collection.db")).unwrap();
    };
    for n in ["at-145", "at-150.0", "at-nan"] {
        copy(n);
    }
    let libs = web.get("/api/libraries");
    assert_eq!(list(at(&libs, "libraries")).iter().map(|l| str_of(at(l, "id")).to_string()).collect::<Vec<_>>(), ["native", "at-145"]);
    for url in ["stats", "tracks", "hype"] {
        let (st, r) = web.request("GET", &format!("/api/{url}?lib=at-145"), None);
        assert_eq!(st, 200, "{url}: {r}");
    }
    assert_eq!(at_folders(&lib), ["at-145", "at-150.0", "at-nan"]);
}

/// float() takes nan and inf: they were a 500, the suggestions' tolerance a panic.
#[test]
fn numbers_that_arent_any_are_bad_input() {
    let lib = library();
    lib.scan();
    rusqlite::Connection::open(lib.data.join("collection.db")).unwrap()
        .execute("UPDATE tracks SET traktor_bpm = 126, traktor_camelot = '8A'", []).unwrap(); // what suggestions need
    let web = lib.web();
    let path = qs(&lib.files[0].display().to_string());
    for n in ["nan", "inf", "-inf", "-Infinity", "1e400", "x"] {
        for url in [format!("suggest?path={path}&tolerance={n}"), format!("suggest?path={path}&limit={n}"), format!("hype?limit={n}"),
                    format!("hype?bpm={n}"), format!("hype?bpm=126&tolerance={n}"), format!("jobs?since={n}"), format!("wave?path={path}&n={n}"),
                    format!("wave?path={path}&t0={n}&t1=2"), format!("tempo/report?bpm={n}"), format!("tempo/report?limit={n}"),
                    format!("colours/review?limit={n}"), format!("audio?path={path}&bpm={n}"), format!("deck/stretch?path={path}&bpm={n}"), format!("deck/ratio?path={path}&bpm={n}"),
                    format!("loop?path={path}&start={n}&len=2"), format!("loop?path={path}&start=1&len={n}")] {
            let (st, r) = web.request("GET", &format!("/api/{url}"), None);
            assert!(st == 400 && r.contains("\"error\""), "{url}: {st} {r}");
        }
    }
    // huge but finite ones are only big
    for url in [format!("suggest?path={path}&tolerance=1e308"), format!("suggest?path={path}&limit=1e300"), "hype?limit=-1e300".into(),
                "jobs?since=1e300".into(), "jobs?since=-1e300".into()] {
        let (st, r) = web.request("GET", &format!("/api/{url}"), None);
        assert_eq!(st, 200, "{url}: {r}");
    }
}
