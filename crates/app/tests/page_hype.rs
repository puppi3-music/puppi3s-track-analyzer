//! The Hype list (/api/hype): every track, and the gems' order.

mod common;
use common::*;

#[test]
fn the_hype_list_has_every_track_and_least_turns_the_gems_round() {
    let lib = library();
    lib.scan();
    let c = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap();
    c.execute("DELETE FROM tracks", []).unwrap();
    for i in 0..620 {
        c.execute("INSERT INTO tracks (path, filename, type, hype) VALUES (?1, ?1, 'track', ?2)",
            rusqlite::params![lib.music.join(format!("h{i}.flac")).to_str().unwrap(), i % 10 + 1]).unwrap();
    }
    drop(c);
    let web = lib.web();
    let ask = |more: &str| web.get(&format!("/api/hype?lib=native{more}"));
    let hypes = |d: &Json| list(at(d, "tracks")).iter().map(|t| int(at(t, "hype"))).collect::<Vec<_>>();
    // the page asked for 500, and the answer alone stopped at 100: a bigger library's last ones were nowhere
    let d = ask("");
    assert_eq!((int(at(&d, "scored")), int(at(&d, "matches")), int(at(&d, "showing")), hypes(&d).len()), (620, 620, 620, 620));
    assert_eq!(hypes(&ask("&limit=7")).len(), 7);
    let ends = |d: &Json| { let h = hypes(d); (h.len(), h[0], h[h.len() - 1], str_of(at(d, "order")).to_string()) };
    assert_eq!(ends(&ask("&gems=1")), (186, 10, 8, "most hype first".into()));
    assert_eq!(ends(&ask("&gems=1&least=1")), (186, 8, 10, "least hype first".into()));
    assert!(hypes(&ask("&gems=1&least=1")).is_sorted());
    assert_eq!(ends(&ask("&least=1")), (620, 1, 10, "least hype first".into()));
}
