//! The Overview's numbers (/api/stats): every key for the page's fold (docs/UX.md L7), the CLI's top 8 unchanged.

mod common;
use common::*;

#[test]
fn stats_lists_every_key_for_the_overview() {
    let lib = library();
    lib.scan();
    let c = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap();
    c.execute("UPDATE tracks SET camelot = NULL, cnn_camelot = NULL, traktor_camelot = NULL", []).unwrap();
    // ten keys: 1A has 3 tracks, 2A 2, the rest 1 each; a Traktor key wins over the analysis' own
    let mut n = 0;
    for (key, count) in [("1A", 3), ("2A", 2), ("3A", 1), ("4A", 1), ("5A", 1), ("6A", 1), ("7A", 1), ("8A", 1), ("9A", 1), ("10A", 1)] {
        for _ in 0..count {
            n += 1;
            c.execute("INSERT INTO tracks (path, type, camelot, traktor_camelot) VALUES (?1, 'track', '12B', ?2)",
                rusqlite::params![lib.music.join(format!("k{n}.flac")).to_str().unwrap(), key]).unwrap();
        }
    }
    drop(c);
    let web = lib.web();
    let d = web.get("/api/stats?lib=native");
    let keys = |k: &str| match at(&d, k) {
        Json::Object(o) => o.iter().map(|(k, v)| (k.clone(), int(v))).collect::<Vec<_>>(),
        other => panic!("{k} isn't an object: {other:?}"),
    };
    let all = keys("camelot_keys");
    assert_eq!(all.len(), 10);
    assert_eq!(all[..3], [("1A".into(), 3), ("2A".into(), 2), ("10A".into(), 1)]); // most first, then by key
    assert_eq!(all.iter().map(|e| e.1).sum::<i64>(), 13);
    let top = keys("top_camelot_keys");
    assert_eq!(top.len(), 8); // the CLI's stats keeps its top 8
    assert_eq!(top[..2], all[..2]);
}
