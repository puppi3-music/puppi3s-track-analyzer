//! Traktor 4's generated stems (docs/notes/core.md, "Generated stems"): a track's stem file is
//! `<stems folder>/<shard>/<ID>.stem.mp4`, where ID is Traktor's MD5 variant of the entry's AUDIO_ID. Nothing in the
//! NML points at the file, so a changed audio file that gets a new AUDIO_ID leaves its stem behind under the old ID.

/// INFO FLAGS bit: "this track has stems".
pub const HAS_STEMS: i64 = 64;
/// A stem file's name ends in this.
pub const STEM_EXT: &str = ".stem.mp4";

const S: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
    4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];

/// MD5's constants: floor(|sin(i + 1)| * 2^32).
fn k(i: usize) -> u32 {
    (((i + 1) as f64).sin().abs() * 4294967296.0) as u32
}

/// MD5's compression of one 64-byte block into the state.
fn compress(st: &mut [u32; 4], block: &[u8]) {
    let m: Vec<u32> = block.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let [mut a, mut b, mut c, mut d] = *st;
    for i in 0..64 {
        let (f, g) = match i / 16 {
            0 => ((b & c) | (!b & d), i),
            1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
            2 => (b ^ c ^ d, (3 * i + 5) % 16),
            _ => (c ^ (b | !d), (7 * i) % 16),
        };
        let f = f.wrapping_add(a).wrapping_add(k(i)).wrapping_add(m[g]);
        a = d;
        d = c;
        c = b;
        b = b.wrapping_add(f.rotate_left(S[i]));
    }
    for (s, v) in st.iter_mut().zip([a, b, c, d]) {
        *s = s.wrapping_add(v);
    }
}

/// Traktor's MD5 variant: MD5's compression over each 64-byte block, then one more over 64 zero bytes in place of
/// MD5's padding. None for data that isn't whole blocks (an AUDIO_ID is 256 bytes).
pub fn traktor_md5(data: &[u8]) -> Option<[u32; 4]> {
    if data.is_empty() || !data.len().is_multiple_of(64) {
        return None;
    }
    let mut st = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];
    for b in data.chunks_exact(64) {
        compress(&mut st, b);
    }
    compress(&mut st, &[0; 64]);
    Some(st)
}

/// Standard base64 (with or without `=` padding; whitespace skipped). None on any other character.
pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (vec![], 0u32, 0);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace()) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ012345";

/// The stem's (shard folder, file ID) for an AUDIO_ID as the NML holds it (base64), or None for one that doesn't
/// decode to whole 64-byte blocks. Each state word is 7 characters, low 5 bits first; the shard is word 0 & 127.
pub fn stem_id(audio_id: &str) -> Option<(String, String)> {
    let st = traktor_md5(&b64_decode(audio_id)?)?;
    let mut id = String::with_capacity(28);
    for w in st {
        for i in 0..7 {
            id.push(ALPHABET[((w as u64 >> (5 * i)) & 31) as usize] as char);
        }
    }
    Some((format!("{:03}", st[0] & 127), id))
}

/// The ID of a stem file's name (`<ID>.stem.mp4`), if it has the shape Traktor gives it: 28 characters of the
/// alphabet with A-D at each word's last place.
pub fn id_of_name(name: &str) -> Option<&str> {
    let id = name.strip_suffix(STEM_EXT)?;
    let ok = id.len() == 28
        && id.bytes().enumerate().all(|(i, c)| if i % 7 == 6 { (b'A'..=b'D').contains(&c) } else { ALPHABET.contains(&c) });
    ok.then_some(id)
}

/// The shard folder an ID belongs in: its first word & 127, from the ID's own characters.
pub fn shard_of_id(id: &str) -> Option<String> {
    let mut w = 0u64;
    for (i, c) in id.bytes().take(7).enumerate() {
        w |= (ALPHABET.iter().position(|&a| a == c)? as u64) << (5 * i);
    }
    Some(format!("{:03}", w & 127))
}

/// A collection entry as the check sees it: names already normalised by the caller (lower case letters and digits).
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub path: String,
    pub artist: String,
    pub title: String,
    pub length: Option<f64>,
    pub flags: i64,
    /// None: no AUDIO_ID (Traktor hasn't analysed it), so no stem name either
    pub id: Option<String>,
    /// the AUDIO_ID itself (base64), for a stem file's record of the track it was made from
    pub audio_id: Option<String>,
}

/// A stem file in the stems folder.
#[derive(Clone, Debug, Default)]
pub struct StemFile {
    pub path: std::path::PathBuf,
    pub id: String,
    pub artist: String,
    pub title: String,
    pub length: Option<f64>,
}

/// An orphan moved to the name a track's AUDIO_ID gives now: the entries that get the flag (one AUDIO_ID can be on
/// more than one entry).
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub orphan: usize,
    pub to_id: String,
    pub entries: Vec<usize>,
}

/// Why an orphan has no move.
#[derive(Clone, Debug, PartialEq)]
pub enum Leftover {
    /// no track without a stem has its names and length
    NoMatch,
    /// its track has a stem under its current ID already (Traktor made a new one)
    Replaced(Vec<usize>),
}

/// What the check finds (indices into its entries and files).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Check {
    /// stem there, flag set
    pub linked: Vec<usize>,
    /// stem there, flag missing: the fix sets it
    pub flag_missing: Vec<usize>,
    /// no stem under the entry's ID (flag set or not; the flag is never cleared)
    pub no_stem: Vec<usize>,
    /// entries without an AUDIO_ID
    pub no_id: Vec<usize>,
    /// files no entry's ID names
    pub orphans: Vec<usize>,
    /// orphans with one track to go to, and no other orphan wanting it
    pub moves: Vec<Move>,
    /// orphans with more than one way to go, or sharing their one way with another orphan: picked by hand
    pub ambiguous: Vec<(usize, Vec<Move>)>,
    pub leftovers: Vec<(usize, Leftover)>,
}

/// How far a stem's length may be from its track's (seconds).
pub const LENGTH_SLACK: f64 = 1.0;

fn same_sound(f: &StemFile, e: &Entry) -> bool {
    let names = !f.title.is_empty() && f.title == e.title && f.artist == e.artist;
    names && match (f.length, e.length) {
        (Some(a), Some(b)) => (a - b).abs() <= LENGTH_SLACK,
        _ => true,
    }
}

/// Each entry's state, the orphans and where they go.
pub fn check(entries: &[Entry], files: &[StemFile]) -> Check {
    use std::collections::{BTreeMap, HashSet};
    let mut c = Check::default();
    let on_disk: HashSet<&str> = files.iter().map(|f| f.id.as_str()).collect();
    let ids: HashSet<&str> = entries.iter().filter_map(|e| e.id.as_deref()).collect();
    for (i, e) in entries.iter().enumerate() {
        match e.id.as_deref() {
            None => c.no_id.push(i),
            Some(id) if !on_disk.contains(id) => c.no_stem.push(i),
            Some(_) if e.flags & HAS_STEMS == 0 => c.flag_missing.push(i),
            Some(_) => c.linked.push(i),
        }
    }
    c.orphans = (0..files.len()).filter(|&i| !ids.contains(files[i].id.as_str())).collect();
    // each orphan's ways: the IDs of the stemless tracks it sounds like (entries of one ID together)
    let mut ways: Vec<(usize, Vec<Move>)> = vec![];
    for &o in &c.orphans {
        let mut by_id: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for &i in &c.no_stem {
            if same_sound(&files[o], &entries[i]) {
                by_id.entry(entries[i].id.as_deref().unwrap_or_default()).or_default().push(i);
            }
        }
        if by_id.is_empty() {
            let had: Vec<usize> = c.linked.iter().chain(&c.flag_missing).copied().filter(|&i| same_sound(&files[o], &entries[i])).collect();
            c.leftovers.push((o, if had.is_empty() { Leftover::NoMatch } else { Leftover::Replaced(had) }));
            continue;
        }
        ways.push((o, by_id.into_iter().map(|(id, entries)| Move { orphan: o, to_id: id.to_string(), entries }).collect()));
    }
    let wanted = |id: &str| ways.iter().filter(|(_, w)| w.iter().any(|m| m.to_id == id)).count();
    for (o, w) in ways.iter() {
        if w.len() == 1 && wanted(&w[0].to_id) == 1 {
            c.moves.push(w[0].clone());
        } else {
            c.ambiguous.push((*o, w.clone()));
        }
    }
    c
}

use crate::traktor::{self as tr, Result};

/// An attribute of the entry's first `name` tag.
fn tag_attr(entry: &str, name: &str, key: &str) -> Option<String> {
    let (a, b) = tr::search_tag(entry, name, 0)?;
    tr::get(&tr::attrs(&entry[a..b]), key).map(str::to_string)
}

/// The stem file's (shard folder, ID) Traktor gives a collection entry, from its AUDIO_ID.
pub fn entry_stem(entry: &str) -> Option<(String, String)> {
    tag_attr(entry, "ENTRY", "AUDIO_ID").and_then(|a| stem_id(&a))
}

/// The INFO FLAGS of an entry (0 without one, or one that isn't a number).
pub fn entry_flags(entry: &str) -> i64 {
    tag_attr(entry, "INFO", "FLAGS").and_then(|f| f.trim().parse().ok()).unwrap_or(0)
}

/// The collection's entries as the check reads them (not the playlists' references); `norm` turns names into what's
/// compared.
pub fn read_entries(t: &str, norm: &dyn Fn(&str) -> String) -> Vec<Entry> {
    let body = t.find("<COLLECTION").and_then(|a| Some(&t[a..a + t[a..].find("</COLLECTION>")?])).unwrap_or("");
    tr::entries(body).into_iter().map(|e| {
        let loc = tr::search_tag(e, "LOCATION", 0).map(|(a, b)| tr::attrs(&e[a..b])).unwrap_or_default();
        let length = tag_attr(e, "INFO", "PLAYTIME_FLOAT").or_else(|| tag_attr(e, "INFO", "PLAYTIME"))
            .and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0);
        Entry {
            path: tr::location_paths(&loc).into_iter().next().unwrap_or_default(),
            artist: norm(&tag_attr(e, "ENTRY", "ARTIST").unwrap_or_default()),
            title: norm(&tag_attr(e, "ENTRY", "TITLE").unwrap_or_default()),
            length,
            flags: entry_flags(e),
            id: tag_attr(e, "ENTRY", "AUDIO_ID").and_then(|a| stem_id(&a)).map(|(_, id)| id),
            audio_id: tag_attr(e, "ENTRY", "AUDIO_ID"),
        }
    }).collect()
}

/// The text with FLAGS bit 64 set on every entry whose AUDIO_ID names one of `ids`, and those entries' paths (None:
/// no COLLECTION).
pub fn set_has_stems(t: &str, ids: &std::collections::HashSet<String>) -> Result<(Option<String>, Vec<String>)> {
    let mut paths = vec![];
    let text = crate::write::each_entry(t, |e| {
        let id = tag_attr(e, "ENTRY", "AUDIO_ID").and_then(|a| stem_id(&a)).map(|(_, id)| id);
        let flags = entry_flags(e);
        if !id.is_some_and(|id| ids.contains(&id)) || flags & HAS_STEMS != 0 {
            return Ok(e.to_string());
        }
        let loc = tr::search_tag(e, "LOCATION", 0).map(|(a, b)| tr::attrs(&e[a..b])).unwrap_or_default();
        paths.push(tr::location_paths(&loc).into_iter().next().unwrap_or_default());
        Ok(crate::write::set_info_attr(e, "FLAGS", &(flags | HAS_STEMS).to_string())?.0)
    })?;
    Ok((text, paths))
}

/// The text with FLAGS bit 64 cleared on every entry whose AUDIO_ID names one of `ids` (the undo of stems made for
/// Traktor: only the flags that run set), and those entries' paths (None: no change).
pub fn clear_has_stems(t: &str, ids: &std::collections::HashSet<String>) -> Result<(Option<String>, Vec<String>)> {
    let mut paths = vec![];
    let text = crate::write::each_entry(t, |e| {
        let id = tag_attr(e, "ENTRY", "AUDIO_ID").and_then(|a| stem_id(&a)).map(|(_, id)| id);
        let flags = entry_flags(e);
        if !id.is_some_and(|id| ids.contains(&id)) || flags & HAS_STEMS == 0 {
            return Ok(e.to_string());
        }
        let loc = tr::search_tag(e, "LOCATION", 0).map(|(a, b)| tr::attrs(&e[a..b])).unwrap_or_default();
        paths.push(tr::location_paths(&loc).into_iter().next().unwrap_or_default());
        Ok(crate::write::set_info_attr(e, "FLAGS", &(flags & !HAS_STEMS).to_string())?.0)
    })?;
    Ok((text, paths))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three entries of a real Traktor 4 collection and the stem files NUO Stems 4 made for them.
    const REAL: [(&str, &str, &str); 3] = [
            ("ASsURFVVRFVVVVVVVVZVZ3Z3Z3d3d3d3d3d4iIiIiImZqqqqqqvN3v7////////////////////////////////////////////////////////////+u5eruqq+/////////////////5h3iHeIiImamZmqqXr/////////////////QREREiM0RWZ4nf/d7///////////////3v/////t///u3O287tl1IRUgAA////////////////////////////////////////////////////////////+Xd3d3iav/////////////////92VmVlZmVVVVVVVVVTEAAA==",
             "022", "W2ZTJVCUMAXNMDANKIPSALPDDXDD"),
            ("AeoCMzMzQ0REREREREREREVI//////////////////+Uz//////////////////3f////////////////////qqqqqqqqpmYh3ZVVUNERd//////////////////+r///////////////////Y3///////////////////+FREREVURER5iIiIiYiYiZmZmZmaqpqrqqqrq7u7zIIjMzMzM+//////////////////6L///////////////ZmpmJ7///////////////////////////////////////////////////////////////////////////////9SAAAA==",
             "038", "GJJONQCRRL1ZDBRSAUP5DKH01HRA"),
            ("ARR8zLu7zLu7zLu7zMuDNP/+////7////v//////////////////////zMt3dlZ3iGV2VodGiIh4dndmmJmYaHZ2R4mqmHebvJvd7uzcu7yby7u2aP////////////////////////////////////yZp6mrzLupmpmqupiJrP7d7+zLvv7v7d283+7//////////////////////////////////////////////////////////////////////////////////////////////////////////v////zczMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMpUEAAAAA==",
             "102", "GTC2XKDXCSBAOB0RJCIODBPYLTMD"),
    ];

    fn e(artist: &str, title: &str, len: f64, id: Option<&str>, flags: i64) -> Entry {
        Entry { path: format!("/m/{title}.mp3"), artist: artist.into(), title: title.into(), length: Some(len), flags, id: id.map(String::from), audio_id: None }
    }

    fn f(id: &str, artist: &str, title: &str, len: f64) -> StemFile {
        StemFile { path: format!("/s/{id}.stem.mp4").into(), id: id.into(), artist: artist.into(), title: title.into(), length: Some(len) }
    }

    #[test]
    fn check_sorts_entries_and_moves_a_clear_orphan() {
        let es = [e("a", "one", 300.0, Some("ID1"), 64), e("a", "two", 200.0, Some("ID2"), 0), e("b", "three", 250.0, Some("NEW3"), 64),
                  e("c", "four", 100.0, None, 0)];
        let fs = [f("ID1", "a", "one", 300.0), f("ID2", "a", "two", 200.0), f("OLD3", "b", "three", 250.4)];
        let c = check(&es, &fs);
        assert_eq!((c.linked, c.flag_missing, c.no_stem, c.no_id, c.orphans.clone()), (vec![0], vec![1], vec![2], vec![3], vec![2]));
        assert_eq!(c.moves, vec![Move { orphan: 2, to_id: "NEW3".into(), entries: vec![2] }]);
        assert!(c.ambiguous.is_empty() && c.leftovers.is_empty());
    }

    #[test]
    fn check_never_picks_between_ways() {
        // two stemless tracks of the same names and length (two IDs): the orphan could be either's
        let es = [e("a", "x", 300.0, Some("N1"), 0), e("a", "x", 300.5, Some("N2"), 0)];
        let c = check(&es, &[f("O1", "a", "x", 300.0)]);
        assert!(c.moves.is_empty());
        assert_eq!(c.ambiguous.len(), 1);
        assert_eq!(c.ambiguous[0].1.iter().map(|m| m.to_id.as_str()).collect::<Vec<_>>(), ["N1", "N2"]);
        // two orphans for one track: neither is moved by itself
        let c = check(&es[..1], &[f("O1", "a", "x", 300.0), f("O2", "a", "x", 299.5)]);
        assert!(c.moves.is_empty());
        assert_eq!(c.ambiguous.len(), 2);
    }

    #[test]
    fn check_groups_entries_of_one_audio_id() {
        let es = [e("a", "x", 300.0, Some("N1"), 0), e("a", "x", 300.0, Some("N1"), 0)];
        let c = check(&es, &[f("O1", "a", "x", 300.0)]);
        assert_eq!(c.moves, vec![Move { orphan: 0, to_id: "N1".into(), entries: vec![0, 1] }]);
    }

    #[test]
    fn check_leftovers_say_why() {
        let es = [e("a", "x", 300.0, Some("N1"), 64), e("b", "y", 200.0, Some("N2"), 0)];
        let fs = [f("N1", "a", "x", 300.0), f("O1", "a", "x", 300.0), f("O2", "z", "z", 10.0), f("O3", "b", "y", 260.0), f("O4", "", "", 200.0)];
        let c = check(&es, &fs);
        assert!(c.moves.is_empty());
        // a length 60 s off is another track; a stem without a title matches nothing
        assert_eq!(c.leftovers, vec![(1, Leftover::Replaced(vec![0])), (2, Leftover::NoMatch), (3, Leftover::NoMatch), (4, Leftover::NoMatch)]);
    }



    fn nml(entries: &str) -> String {
        format!("<NML VERSION=\"20\"><COLLECTION ENTRIES=\"2\">{entries}</COLLECTION></NML>")
    }

    #[test]
    fn entries_read_and_flag_set_in_the_text() {
        let (_, id) = stem_id(REAL[0].0).unwrap();
        let a = format!("<ENTRY TITLE=\"T &amp; U\" ARTIST=\"A\" AUDIO_ID=\"{}\"><LOCATION DIR=\"/:m/:\" FILE=\"a.mp3\" VOLUME=\"\"></LOCATION>\
            <INFO BITRATE=\"320000\" PLAYTIME=\"301\" PLAYTIME_FLOAT=\"300.5\" FLAGS=\"12\"></INFO></ENTRY>", REAL[0].0);
        let b = "<ENTRY TITLE=\"B\"><LOCATION DIR=\"/:m/:\" FILE=\"b.mp3\" VOLUME=\"\"></LOCATION></ENTRY>";
        let t = format!("{}<PLAYLISTS><NODE><ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"x\"/></ENTRY></NODE></PLAYLISTS>", nml(&format!("{a}\n{b}")));
        let es = read_entries(&t, &|s: &str| s.to_lowercase());
        assert_eq!(es.len(), 2);
        assert_eq!((es[0].title.as_str(), es[0].artist.as_str(), es[0].length, es[0].flags), ("t & u", "a", Some(300.5), 12));
        assert_eq!(es[0].id.as_deref(), Some(id.as_str()));
        assert_eq!((es[1].id.clone(), es[1].flags, es[1].length), (None, 0, None));
        let (new, paths) = set_has_stems(&t, &[id.clone()].into_iter().collect()).unwrap();
        let new = new.unwrap();
        assert_eq!(new, t.replace("FLAGS=\"12\"", "FLAGS=\"76\""));
        assert_eq!(paths.len(), 1);
        // set already: nothing changes
        let (again, paths) = set_has_stems(&new, &[id.clone()].into_iter().collect()).unwrap();
        assert_eq!((again.unwrap(), paths.len()), (new.clone(), 0));
        // cleared again (an undo): the text as it was; cleared already: nothing changes
        let (back, paths) = clear_has_stems(&new, &[id.clone()].into_iter().collect()).unwrap();
        assert_eq!((back.unwrap(), paths.len()), (t.clone(), 1));
        let (same, paths) = clear_has_stems(&t, &[id].into_iter().collect()).unwrap();
        assert_eq!((same.unwrap(), paths.len()), (t, 0));
    }

    #[test]
    fn flag_added_to_an_info_without_flags() {
        let (_, id) = stem_id(REAL[0].0).unwrap();
        let t = nml(&format!("<ENTRY AUDIO_ID=\"{}\"><LOCATION DIR=\"/:m/:\" FILE=\"a.mp3\" VOLUME=\"\"></LOCATION><INFO PLAYTIME=\"3\"></INFO></ENTRY>", REAL[0].0));
        let (new, _) = set_has_stems(&t, &[id].into_iter().collect()).unwrap();
        assert!(new.unwrap().contains("FLAGS=\"64\""));
    }

    #[test]
    fn md5_compression_matches_md5_on_a_padded_block() {
        // MD5("") is one compression of the padding block 0x80, 0...: the compression itself is MD5's
        let mut st = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];
        let mut b = [0u8; 64];
        b[0] = 0x80;
        compress(&mut st, &b);
        let hex: String = st.iter().flat_map(|w| w.to_le_bytes()).map(|x| format!("{x:02x}")).collect();
        assert_eq!(hex, "d41d8cd98f00b204e9800998ecf8427e");
    }

    #[test]
    fn base64_decodes_with_and_without_padding() {
        assert_eq!(b64_decode("TWFu").unwrap(), b"Man");
        assert_eq!(b64_decode("TWE=").unwrap(), b"Ma");
        assert_eq!(b64_decode("TQ").unwrap(), b"M");
        assert_eq!(b64_decode("T Q==\n").unwrap(), b"M");
        assert!(b64_decode("T*Q=").is_none());
    }

    #[test]
    fn audio_id_not_in_whole_blocks_has_no_stem_id() {
        assert!(stem_id("").is_none());
        assert!(stem_id("TWFu").is_none());
    }

    #[test]
    fn id_names_and_shards() {
        assert_eq!(id_of_name("ABCDEFAGHIJKLBMNOPQRCSTUVWXD.stem.mp4"), Some("ABCDEFAGHIJKLBMNOPQRCSTUVWXD"));
        assert_eq!(id_of_name("ABCDEFEGHIJKLBMNOPQRCSTUVWXD.stem.mp4"), None); // E at a word's last place
        assert_eq!(id_of_name("ABCDEFAGHIJKLBMNOPQRCSTUVWXD.mp4"), None);
        assert_eq!(shard_of_id("BAAAAAA"), Some("001".into()));
        assert_eq!(shard_of_id("5DAAAAA"), Some("127".into())); // 31 + 3*32 = 127
        assert_eq!(shard_of_id("AEAAAAA"), Some("000".into())); // 4*32 = 128 -> 0
    }

    #[test]
    fn real_audio_ids_name_their_stems() {
        for (audio_id, shard, id) in REAL {
            assert_eq!(stem_id(audio_id), Some((shard.to_string(), id.to_string())));
            assert_eq!(id_of_name(&format!("{id}{STEM_EXT}")), Some(id));
            assert_eq!(shard_of_id(id).as_deref(), Some(shard));
        }
    }
}
