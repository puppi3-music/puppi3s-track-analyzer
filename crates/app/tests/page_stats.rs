//! The Overview's numbers (/api/stats): every key for the page's fold (docs/UX.md L7), the CLI's top 8 unchanged; its
//! findings (B2; each one's bar is tested in src/webfindings.rs).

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

/// The track panel's wheel: every key's count within the BPM range (and genre), the list narrowed to one key, the track
/// itself never counted; without `keys` and `key` the answer is as it was.
#[test]
fn suggest_counts_every_key_and_narrows_to_one() {
    let lib = library();
    lib.scan();
    let c = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap();
    c.execute("DELETE FROM tracks", []).unwrap();
    // 45 at 120 BPM in 8A sort before the asked one (7A, 125), so it is past the 30 rows a list shows
    let mut n = 0;
    for (key, bpm, genre, count) in [("8A", 120.0, "House", 45), ("7A", 125.0, "House", 3), ("9A", 126.0, "House", 4), ("9A", 126.0, "Techno", 2), ("2B", 125.0, "House", 5), ("8A", 140.0, "House", 6)] {
        for _ in 0..count {
            n += 1;
            c.execute("INSERT INTO tracks (path, filename, type, bpm, camelot, genre) VALUES (?1, ?1, 'track', ?2, ?3, ?4)",
                rusqlite::params![lib.music.join(format!("k{n}.flac")).to_str().unwrap(), bpm, key, genre]).unwrap();
        }
    }
    let bare = lib.music.join("bare.flac"); // no genre
    c.execute("INSERT INTO tracks (path, filename, type, bpm, camelot) VALUES (?1, ?1, 'track', 100, '5A')", [bare.to_str().unwrap()]).unwrap();
    drop(c);
    let web = lib.web();
    let me = lib.music.join("k46.flac");
    let ask = |more: &str| web.get(&format!("/api/suggest?lib=native&tolerance=4&path={}{more}", qs(me.to_str().unwrap())));
    let count = |d: &Json, k: &str| get(at(d, "keys"), k).map_or(0, int);
    let d = ask("&same_genre=1&keys=1");
    assert_eq!([count(&d, "8A"), count(&d, "7A"), count(&d, "9A"), count(&d, "2B")], [45, 2, 4, 5]);
    assert_eq!((int(at(&d, "matches")), int(at(&d, "showing"))), (47, 30)); // 8A and 7A, not itself
    assert_eq!(count(&ask("&same_genre=0&keys=1"), "9A"), 6);
    let d = ask("&same_genre=1&keys=1&key=9A");
    assert_eq!((int(at(&d, "matches")), list(at(&d, "tracks")).len(), count(&d, "8A")), (4, 4, 45));
    assert_eq!(str_of(at(&d, "rule")), "BPM within ±4%, Camelot 9A, genre House");
    let d = ask("&same_genre=1");
    assert!(get(&d, "keys").is_none());
    assert_eq!(str_of(at(&d, "rule")), "BPM within ±4%, Camelot 7A, 6A, 8A, 7B, genre House");
    // a track with no genre has none to match: the rule doesn't name one
    let d = web.get(&format!("/api/suggest?lib=native&tolerance=4&same_genre=1&path={}", qs(bare.to_str().unwrap())));
    assert_eq!(str_of(at(&d, "rule")), "BPM within ±4%, Camelot 5A, 4A, 6A, 5B");
}

/// The Overview's sentences: none for a handful of tracks; each with the filter it links to once its bar is passed.
#[test]
fn findings() {
    let lib = library();
    lib.scan();
    let web = lib.web();
    let found = || list(at(&web.get("/api/stats?lib=native"), "findings")).iter()
        .map(|f| (str_of(at(f, "id")).to_string(), str_of(at(f, "q")).to_string(), int(at(f, "n")))).collect::<Vec<_>>();
    let tracks = || list(at(&web.get("/api/tracks?lib=native"), "tracks")).iter().filter(|t| get(t, "type") == Some(&Json::Str("track".into())))
        .cloned().collect::<Vec<_>>();
    let c = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap();
    c.execute("DELETE FROM tracks WHERE path <> (SELECT MIN(path) FROM tracks WHERE type = 'track')", []).unwrap();
    assert_eq!((tracks().len(), found()), (1, vec![]));
    let add = |n: usize, kind: &str, key: &str, genre: &str, colour: &str| for i in 0..n {
        let p = lib.music.join(format!("{kind}-{key}-{genre}-{i}.flac"));
        c.execute("INSERT INTO tracks (path, type, traktor_bpm, bpm, camelot, genre, color) VALUES (?1, ?2, 126.4, 63, ?3, ?4, ?5)",
            rusqlite::params![p.to_str().unwrap(), kind, key, genre, colour]).unwrap();
    };
    add(10, "track", "4B", "Trance", "Violet");
    add(12, "track", "6B", "House", "Green");
    add(30, "dj_mix", "5B", "House", "Violet"); // a recording counts in none of them
    let f = found();
    let of = |id: &str| f.iter().filter(|x| x.0 == id).map(|x| (x.1.as_str(), x.2)).collect::<Vec<_>>();
    assert!(of("tempo").iter().any(|(q, n)| *q == "bpm:120-129" && *n >= 22), "{f:?}"); // Traktor's 126, not our 63
    assert_eq!(of("key"), [("key:5B~", 22)]);
    assert!(of("colour").contains(&("colour:violet topgenre:\"Trance\"", 10)), "{f:?}");
    assert!(of("cues").is_empty() || of("cues") == [("cues:none", tracks().len() as i64)], "{f:?}");
    assert!(of("differs").is_empty());
}
