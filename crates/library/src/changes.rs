//! What a write changes, for the page's previews: a row per track (`track_changes`) and per playlist (`list_changes`).
//! Read from the collection before and after, so a preview says what is written and nothing else, whichever writer it is.
//!
//! track_changes: [{path, file, changes: [{field, from, to}]}], "" for nothing there. `field`: artist, title, genre,
//! colour, hype, comment, comment2, rating, key, bpm, grid, cues, file (moved), track (added or taken out). A cue's change
//! is {field: "cues", do: add | remove | move | slot | change, cue, name, from, to}. list_changes: [{name, kind: playlist |
//! smartlist, do: new | changed | removed, tracks, was}] (a Smartlist's tracks: null).

use crate::cues::clock;
use crate::pathpy as pp;
use crate::py;
use crate::tempo::COLOR_NAMES;
use crate::text::{hype_at, hype_sub};
use crate::traktor::{attrs, entries, get, location_paths, match_tag, search_tag, Attrs};
use crate::xml;
use std::collections::{HashMap, HashSet};
use store::pyjson::Json;

fn s(v: impl Into<String>) -> Json {
    Json::Str(v.into())
}

fn obj(l: Vec<(&str, Json)>) -> Json {
    Json::Object(l.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

pub fn change(field: &str, from: &str, to: &str) -> Json {
    obj(vec![("field", s(field)), ("from", s(from)), ("to", s(to))])
}

pub fn row(path: &str, changes: Vec<Json>) -> Json {
    let file = pp::name(path, pp::WIN).unwrap_or_else(|_| path.to_string());
    obj(vec![("path", s(path)), ("file", s(file)), ("changes", Json::List(changes))])
}

/// Our 1-7 colour's name, "" for none.
pub fn colour(n: Option<i64>) -> &'static str {
    n.and_then(|n| usize::try_from(n - 1).ok()).and_then(|i| COLOR_NAMES.get(i).copied()).unwrap_or("")
}

/// A comment's change: `hype` where only the "Hype NN" at its end differs.
pub fn comment(from: &str, to: &str) -> Json {
    let num = |v: &str| hype_at(v).map_or(String::new(), |i| v[i..].chars().filter(char::is_ascii_digit).collect::<String>().trim_start_matches('0').to_string());
    if py::strip(hype_sub(from)) == py::strip(hype_sub(to)) && num(from) != num(to) {
        return change("hype", &num(from), &num(to));
    }
    change("comment", from, to)
}

/// A cue or loop as the previews compare them; `hotcue` from 0, -1 for none.
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub loop_: bool,
    pub ms: f64,
    pub len: f64,
    pub hotcue: i64,
    pub name: String,
}

fn cue_change(what: &str, c: &Cue, from: String, to: String) -> Json {
    let kind = if c.loop_ { "Loop" } else { "Cue" };
    let label = if c.hotcue >= 0 { format!("{kind} {}", c.hotcue + 1) } else { kind.to_string() };
    // the DJ app's own filler names say nothing
    let own = c.name != label && c.name != "n.n." && c.name != format!("Cue {}", c.hotcue + 1);
    obj(vec![("field", s("cues")), ("do", s(what)), ("cue", s(label)), ("name", s(if own { c.name.as_str() } else { "" })), ("from", s(from)), ("to", s(to))])
}

fn at(c: &Cue) -> String {
    clock(c.ms / 1000.0).unwrap_or_default()
}

pub fn cue_added(c: &Cue) -> Json {
    cue_change("add", c, String::new(), at(c))
}

/// What differs between two lists of cues: each is the same, in another slot, moved, renamed or resized, taken out or new.
pub fn cues(old: &[Cue], new: &[Cue]) -> Vec<Json> {
    let near = |a: &Cue, b: &Cue| a.loop_ == b.loop_ && (a.ms - b.ms).abs() < 1.0;
    let (mut was, mut now): (Vec<&Cue>, Vec<&Cue>) = (old.iter().collect(), new.iter().collect());
    let mut pairs = |same: &dyn Fn(&Cue, &Cue) -> bool| {
        let mut out = vec![];
        was.retain(|a| match now.iter().position(|b| same(a, b)) {
            Some(i) => {
                out.push((*a, now.remove(i)));
                false
            }
            None => true,
        });
        out
    };
    pairs(&|a, b| near(a, b) && a.hotcue == b.hotcue && a.name == b.name && (a.len - b.len).abs() < 1.0);
    let changed = pairs(&|a, b| near(a, b) && a.hotcue == b.hotcue);
    let slots = pairs(&|a, b| near(a, b));
    let moved = pairs(&|a, b| a.loop_ == b.loop_ && a.hotcue >= 0 && a.hotcue == b.hotcue);
    let slot = |c: &Cue| if c.hotcue >= 0 { (c.hotcue + 1).to_string() } else { String::new() };
    let mut out: Vec<Json> = was.iter().map(|c| cue_change("remove", c, at(c), String::new())).collect();
    out.extend(moved.iter().map(|(a, b)| cue_change("move", b, at(a), at(b))));
    out.extend(slots.iter().map(|(a, b)| cue_change("slot", a, slot(a), slot(b))));
    out.extend(changed.iter().map(|(a, b)| cue_change("change", b, a.name.clone(), b.name.clone())));
    out.extend(now.iter().map(|c| cue_added(c)));
    out
}

/// The first `name` tag's attributes in the entry.
fn tag(entry: &str, name: &str) -> Attrs {
    search_tag(entry, name, 0).map(|(a, b)| attrs(&entry[a..b])).unwrap_or_default()
}

fn num(a: &Attrs, k: &str) -> f64 {
    get(a, k).and_then(|v| v.trim().parse().ok()).unwrap_or(0.0)
}

/// Traktor's fields of an entry, as they read: (field, value).
fn fields(entry: &str) -> Vec<(&'static str, String)> {
    let head = match_tag(entry, "ENTRY").map(|k| attrs(&entry[..k])).unwrap_or_default();
    let (info, bpm, key) = (tag(entry, "INFO"), tag(entry, "TEMPO"), tag(entry, "MUSICAL_KEY"));
    let text = |a: &Attrs, k: &str| get(a, k).unwrap_or("").to_string();
    let stars = (num(&info, "RANKING") / 51.0).round() as i64;
    let keys = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
    let key = get(&key, "VALUE").and_then(|v| v.parse::<usize>().ok()).filter(|k| *k < 24)
        .map_or(String::new(), |k| format!("{}{}", keys[k % 12], if k < 12 { "" } else { "m" }));
    let key = [text(&info, "KEY"), key].into_iter().filter(|k| !k.is_empty()).collect::<Vec<_>>().join(" ");
    let bpm = num(&bpm, "BPM");
    vec![
        ("artist", text(&head, "ARTIST")), ("title", text(&head, "TITLE")), ("genre", text(&info, "GENRE")),
        ("colour", colour(get(&info, "COLOR").and_then(|c| c.parse().ok())).into()),
        ("comment", text(&info, "COMMENT")), ("comment2", text(&info, "RATING")),
        ("rating", if stars > 0 { "★".repeat(stars as usize) } else { String::new() }), ("key", key),
        ("bpm", if bpm > 0.0 { format!("{bpm:.2}").trim_end_matches('0').trim_end_matches('.').to_string() } else { String::new() }),
    ]
}

/// The grid marker's place (the first) and the cues and loops of an entry.
fn cue_list(entry: &str) -> (Option<f64>, Vec<Cue>) {
    let (mut grid, mut out, mut i) = (None, vec![], 0);
    while let Some((a, b)) = search_tag(entry, "CUE_V2", i) {
        i = b;
        let t = attrs(&entry[a..b]);
        if get(&t, "TYPE") == Some("4") {
            grid = grid.or(Some(num(&t, "START")));
            continue;
        }
        out.push(Cue { loop_: get(&t, "TYPE") == Some("5"), ms: num(&t, "START"), len: num(&t, "LEN"),
                       hotcue: get(&t, "HOTCUE").and_then(|h| h.parse().ok()).unwrap_or(-1), name: get(&t, "NAME").unwrap_or("").into() });
    }
    (grid, out)
}

/// How a grid's move reads: "12.3 ms later".
pub fn shift(ms: f64) -> String {
    format!("{:.1} ms {}", ms.abs(), if ms < 0.0 { "earlier" } else { "later" })
}

fn entry_changes(old: &str, new: &str) -> Vec<Json> {
    let mut out: Vec<Json> = fields(old).into_iter().zip(fields(new)).filter(|(a, b)| a.1 != b.1)
        .map(|(a, b)| if a.0 == "comment" { comment(&a.1, &b.1) } else { change(a.0, &a.1, &b.1) }).collect();
    let ((g0, mut c0), (g1, c1)) = (cue_list(old), cue_list(new));
    match (g0, g1) {
        (Some(a), Some(b)) if (a - b).abs() >= 0.01 => {
            let (bpm, mut d) = (num(&tag(old, "TEMPO"), "BPM"), b - a);
            if bpm > 0.0 {
                let bar = 240_000.0 / bpm; // a marker moved before the start comes back in by whole bars
                d -= bar * (d / bar).round();
            }
            out.push(change("grid", "", &shift(d)));
            c0.iter_mut().for_each(|c| c.ms += d); // the cues go with it
        }
        (None, Some(_)) => out.push(change("grid", "", "set")),
        (Some(_), None) => out.push(change("grid", "set", "")),
        _ => {}
    }
    out.extend(cues(&c0, &c1));
    out
}

struct Entry<'a> {
    text: &'a str,
    /// Traktor's key for it, as the playlists name it
    key: String,
    path: String,
}

fn collection_entries(t: &str) -> Vec<Entry<'_>> {
    let (Some(a), Some(b)) = (t.find("<COLLECTION"), t.find("</COLLECTION>")) else { return vec![] };
    if b < a {
        return vec![];
    }
    entries(&t[a..b]).into_iter().map(|text| {
        let l = tag(text, "LOCATION");
        let v = |k: &str| get(&l, k).unwrap_or("");
        let path = location_paths(&l).into_iter().next().unwrap_or_else(|| v("FILE").to_string());
        Entry { text, key: format!("{}{}{}", v("VOLUME"), v("DIR"), v("FILE")), path }
    }).collect()
}

/// A playlist or Smartlist: (its folders and name, "playlist" or "smartlist", its tracks or its search).
type List = (String, &'static str, Vec<String>);

fn lists(text: &str) -> Vec<List> {
    fn walk(d: &xml::Doc, node: usize, under: &str, out: &mut Vec<List>) {
        let name = d.els[node].get("NAME").unwrap_or("");
        let path = if name == "$ROOT" { String::new() } else if under.is_empty() { name.to_string() } else { format!("{under} / {name}") };
        match d.els[node].get("TYPE") {
            Some("FOLDER") => for sub in d.findall(node, "SUBNODES") {
                for n in d.findall(sub, "NODE") {
                    walk(d, n, &path, out);
                }
            },
            Some("PLAYLIST") => out.push((path, "playlist", d.iter(node, "PRIMARYKEY").into_iter().map(|k| d.els[k].get("KEY").unwrap_or("").to_string()).collect())),
            Some("SMARTLIST") => out.push((path, "smartlist", d.iter(node, "SEARCH_EXPRESSION").into_iter().map(|k| d.els[k].get("QUERY").unwrap_or("").to_string()).collect())),
            _ => {}
        }
    }
    let mut out = vec![];
    if let Ok(d) = xml::parse(text.as_bytes()) {
        for p in d.findall(d.root, "PLAYLISTS") {
            for n in d.findall(p, "NODE") {
                walk(&d, n, "", &mut out);
            }
        }
    }
    out
}

/// A list_changes row without its track counts (a Smartlist has none).
pub fn list_row(name: &str, kind: &str, what: &str) -> Json {
    obj(vec![("name", s(name)), ("kind", s(kind)), ("do", s(what)), ("was", Json::Null), ("tracks", Json::Null)])
}

pub fn list(name: &str, kind: &str, was: Option<usize>, tracks: Option<usize>) -> Json {
    let n = |x: Option<usize>| x.filter(|_| kind == "playlist").map_or(Json::Null, |x| Json::Int(x as i64));
    let what = if was.is_none() { "new" } else if tracks.is_none() { "removed" } else { "changed" };
    obj(vec![("name", s(name)), ("kind", s(kind)), ("do", s(what)), ("was", n(was)), ("tracks", n(tracks))])
}

/// What differs between two texts of Traktor's collection: (track_changes, list_changes). An entry's modified stamp
/// isn't a change: nothing you'd see in Traktor.
pub fn collection(old: &str, new: &str) -> (Vec<Json>, Vec<Json>) {
    let (was, now) = (collection_entries(old), collection_entries(new));
    let same: HashSet<&str> = was.iter().map(|e| e.text).collect();
    let by_key: HashMap<&str, &Entry> = was.iter().map(|e| (e.key.as_str(), e)).collect();
    let kept: HashSet<&str> = now.iter().map(|e| e.key.as_str()).collect();
    let (mut out, mut moved): (Vec<Json>, HashMap<&str, &str>) = (vec![], HashMap::new());
    for (i, e) in now.iter().enumerate() {
        if same.contains(e.text) {
            continue;
        }
        let changes = match by_key.get(e.key.as_str()) {
            Some(o) => entry_changes(o.text, e.text),
            // its file is elsewhere now: the entry in the same place, gone under its old key
            None => match was.get(i).filter(|o| !kept.contains(o.key.as_str())) {
                Some(o) => {
                    moved.insert(&o.key, &e.key);
                    [vec![change("file", &o.path, &e.path)], entry_changes(o.text, e.text)].concat()
                }
                None => vec![change("track", "", "added")],
            },
        };
        if !changes.is_empty() {
            out.push(row(&e.path, changes));
        }
    }
    out.extend(was.iter().filter(|o| !kept.contains(o.key.as_str()) && !moved.contains_key(o.key.as_str()))
        .map(|o| row(&o.path, vec![change("track", "there", "")])));
    let part = |t: &str| t.find("<PLAYLISTS").map(|a| t[a..].to_string());
    if part(old) == part(new) {
        return (out, vec![]);
    }
    let (mut l0, l1) = (lists(old), lists(new));
    for l in &mut l0 {
        if l.1 == "playlist" {
            for k in &mut l.2 {
                if let Some(n) = moved.get(k.as_str()) {
                    *k = n.to_string(); // the same track: not a change to the playlist
                }
            }
        }
    }
    let mut changed = vec![];
    for (name, kind, tracks) in &l1 {
        match l0.iter().position(|l| l.0 == *name && l.1 == *kind) {
            Some(i) => {
                let o = l0.remove(i);
                if o.2 != *tracks {
                    changed.push(list(name, kind, Some(o.2.len()), Some(tracks.len())));
                }
            }
            None => changed.push(list(name, kind, None, Some(tracks.len()))),
        }
    }
    changed.extend(l0.iter().map(|l| list(&l.0, l.1, Some(l.2.len()), None)));
    (out, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = r#"<NML><COLLECTION ENTRIES="2"><ENTRY MODIFIED_TIME="1" TITLE="A" ARTIST="B"><LOCATION DIR="/:m/:" FILE="a.mp3" VOLUME="V"></LOCATION>
<INFO GENRE="House" COLOR="5" COMMENT="mine · Hype 04"></INFO><TEMPO BPM="120.000000"></TEMPO>
<CUE_V2 NAME="AutoGrid" TYPE="4" START="50.0" LEN="0" HOTCUE="-1"></CUE_V2>
<CUE_V2 NAME="Cue 1" TYPE="0" START="1000.0" LEN="0" HOTCUE="0"></CUE_V2>
<CUE_V2 NAME="Drop" TYPE="0" START="61500.0" LEN="0" HOTCUE="1"></CUE_V2>
</ENTRY><ENTRY TITLE="C"><LOCATION DIR="/:m/:" FILE="c.mp3" VOLUME="V"></LOCATION></ENTRY></COLLECTION>
<PLAYLISTS><NODE TYPE="FOLDER" NAME="$ROOT"><SUBNODES><NODE TYPE="PLAYLIST" NAME="P"><PLAYLIST><ENTRY><PRIMARYKEY KEY="V/:m/:c.mp3"></PRIMARYKEY></ENTRY></PLAYLIST></NODE></SUBNODES></NODE></PLAYLISTS></NML>"#;

    fn said(old: &str, new: &str) -> String {
        let (t, l) = collection(old, new);
        let each = |v: &[Json]| v.iter().map(store::pyjson::dumps).collect::<Vec<_>>().join("\n");
        [each(&t), each(&l)].concat()
    }

    #[test]
    fn every_kind_of_change_is_told() {
        assert_eq!(said(ONE, ONE), "");
        assert_eq!(said(ONE, &ONE.replace("MODIFIED_TIME=\"1\"", "MODIFIED_TIME=\"2\"")), ""); // a stamp shows nowhere
        let has = |new: String, want: &[&str]| {
            let got = said(ONE, &new);
            for w in want {
                assert!(got.contains(w), "{w} in {got}");
            }
        };
        has(ONE.replace("COLOR=\"5\"", "COLOR=\"1\"").replace("House", "Techno"),
            &[r#"{"field": "genre", "from": "House", "to": "Techno"}"#, r#"{"field": "colour", "from": "Blue", "to": "Red"}"#, r#""file": "a.mp3""#]);
        has(ONE.replace(" COLOR=\"5\"", ""), &[r#"{"field": "colour", "from": "Blue", "to": ""}"#]);
        has(ONE.replace("Hype 04", "Hype 10"), &[r#"{"field": "hype", "from": "4", "to": "10"}"#]);
        has(ONE.replace("mine", "yours"), &[r#""field": "comment""#]);
        has(ONE.replace("120.000000", "121.500000"), &[r#"{"field": "bpm", "from": "120", "to": "121.5"}"#]);
        has(ONE.replace("FILE=\"c.mp3\"", "FILE=\"d.mp3\"").replace("/:c.mp3", "/:d.mp3"), &[r#""field": "file""#]);
        assert!(!said(ONE, &ONE.replace("c.mp3", "d.mp3")).contains("playlist")); // the same track in it
        has(ONE.replace("</COLLECTION>", "<ENTRY TITLE=\"N\"><LOCATION DIR=\"/:m/:\" FILE=\"n.mp3\" VOLUME=\"V\"></LOCATION></ENTRY></COLLECTION>"),
            &[r#""file": "n.mp3", "changes": [{"field": "track", "from": "", "to": "added"}]"#]);
        has(ONE.replace("NAME=\"P\"", "NAME=\"Q\""), &[r#"{"name": "Q", "kind": "playlist", "do": "new", "was": null, "tracks": 1}"#, r#""do": "removed""#]);
        has(ONE.replace("<ENTRY><PRIMARYKEY KEY=\"V/:m/:c.mp3\"></PRIMARYKEY></ENTRY>", ""), &[r#""do": "changed", "was": 1, "tracks": 0"#]);
    }

    #[test]
    fn cues_and_the_grid() {
        // the grid moves and its cues with it: one change, not three
        let got = said(ONE, &ONE.replace("START=\"50.0\"", "START=\"38.0\"").replace("\"1000.0\"", "\"988.0\"").replace("\"61500.0\"", "\"61488.0\""));
        assert!(got.contains(r#"{"field": "grid", "from": "", "to": "12.0 ms earlier"}"#) && !got.contains("cues"), "{got}");
        let got = said(ONE, &ONE.replace("\"61500.0\"", "\"63500.0\""));
        assert!(got.contains(r#"{"field": "cues", "do": "move", "cue": "Cue 2", "name": "Drop", "from": "1:01.5", "to": "1:03.5"}"#), "{got}");
        let got = said(ONE, &ONE.replace("HOTCUE=\"1\"", "HOTCUE=\"4\""));
        assert!(got.contains(r#""do": "slot", "cue": "Cue 2", "name": "Drop", "from": "2", "to": "5""#), "{got}");
        let got = said(&ONE.replace("<CUE_V2 NAME=\"Cue 1\" TYPE=\"0\" START=\"1000.0\" LEN=\"0\" HOTCUE=\"0\"></CUE_V2>\n", ""), ONE);
        assert!(got.contains(r#""do": "add", "cue": "Cue 1", "name": "", "from": "", "to": "0:01.0""#), "{got}");
        let got = said(ONE, &ONE.replace("<CUE_V2 NAME=\"Cue 1\" TYPE=\"0\" START=\"1000.0\" LEN=\"0\" HOTCUE=\"0\"></CUE_V2>\n", ""));
        assert!(got.contains(r#""do": "remove", "cue": "Cue 1""#), "{got}");
    }
}
