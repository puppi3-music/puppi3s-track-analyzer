//! `traktor.sync_tracks`'s two passes over the collection (docs/RUST.md stage 9b-2): the scan for
//! `trackfiles.plan` (present files, missing ones, the volumes Traktor knows) and the edit (relinks, added
//! entries, ENTRIES). Python keeps the plan, the stats and `_save`.

use crate::py;
use crate::text::nfc;
use crate::traktor::{Error, Result, attrs, esc, get, is_drive, location_paths, search_tag, set_attr};
use std::collections::HashMap;

pub struct Scan {
    /// NFC paths of the files that exist, in the order found (Python's set takes them)
    pub present: Vec<String>,
    /// (LOCATION tag, FILE, size in bytes from INFO FILESIZE)
    pub missing: Vec<(String, String, Option<i128>)>,
    /// `vols` as `setdefault` fills it: (key, "VOLUME\0VOLUMEID"), first one per key
    pub vols: Vec<(String, String)>,
}

/// Python's `text[c0:c1]` for `c0, c1 = text.find("<COLLECTION"), text.find("</COLLECTION>")`, where both are found
/// in that order (anything else: Python's code).
fn body(t: &str) -> Result<&str> {
    match (t.find("<COLLECTION"), t.find("</COLLECTION>")) {
        (Some(a), Some(b)) if a <= b => Ok(&t[a..b]),
        _ => Err(Error::Unsupported("no COLLECTION, or </COLLECTION> before it".into())),
    }
}

/// `re.finditer(r"<ENTRY\b.*?</ENTRY>", t, flags=re.S)`.
fn entries(t: &str) -> Vec<&str> {
    crate::traktor::entries(t)
}

pub fn scan(t: &str) -> Result<Scan> {
    let mut s = Scan { present: vec![], missing: vec![], vols: vec![] };
    let mut seen: HashMap<String, ()> = HashMap::new();
    for e in entries(body(t)?) {
        let Some((a, b)) = search_tag(e, "LOCATION", 0) else { continue };
        let tag = &e[a..b];
        let loc = attrs(tag);
        let cands = location_paths(&loc);
        if cands.iter().any(|c| crate::traktor::in_traktor_content(c)) {
            continue;
        }
        if let Some(found) = cands.iter().find(|c| std::path::Path::new(c.as_str()).is_file()) {
            s.present.push(nfc(found));
            let v = get(&loc, "VOLUME").unwrap_or("");
            let key = if is_drive(v) || found.starts_with("/Volumes/") { v } else { "" };
            if seen.insert(key.to_string(), ()).is_none() {
                s.vols.push((key.to_string(), format!("{v}\0{}", get(&loc, "VOLUMEID").unwrap_or(""))));
            }
        } else if let Some(f) = get(&loc, "FILE").filter(|f| !f.is_empty()) {
            let kb = search_tag(e, "INFO", 0).and_then(|(a, b)| get(&attrs(&e[a..b]), "FILESIZE").map(str::to_string));
            let size = match kb.as_deref() {
                Some(k) if !k.is_empty() && py::isdigit(k) => {
                    let n = py::int(k).ok_or_else(|| Error::Unsupported("int() of a digit that isn't decimal".into()))?;
                    Some(n.checked_mul(1024).ok_or_else(|| Error::Unsupported("FILESIZE too big".into()))?)
                }
                _ => None,
            };
            s.missing.push((tag.to_string(), f.to_string(), size));
        }
    }
    Ok(s)
}

/// `_location_for(path, vols)` as (DIR, FILE, VOLUME, VOLUMEID), or None for a volume Traktor doesn't know.
fn location_for(path: &str, vols: &HashMap<String, String>) -> Result<Option<[String; 4]>> {
    let head: String = path.chars().take(2).collect();
    let (vol, rest) = if is_drive(&head) {
        let k = head.len();
        (head.clone(), path[k..].replace('\\', "/"))
    } else if let Some(r) = path.strip_prefix("/Volumes/") {
        let (v, r) = r.split_once('/').unwrap_or((r, ""));
        (v.to_string(), format!("/{r}"))
    } else {
        (String::new(), path.to_string())
    };
    let Some(vid) = vols.get(&vol) else { return Ok(None) };
    let (vol_name, vid) = if vid.contains('\0') {
        let mut p = vid.split('\0');
        let (a, b) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
        if p.next().is_some() {
            return Err(Error::Unsupported("a volume value with two NULs".into()));
        }
        (a.to_string(), b.to_string())
    } else {
        (vol.clone(), vid.clone())
    };
    let (d, f) = rest.rsplit_once('/').unwrap_or(("", rest.as_str()));
    let dir: String = d.split('/').filter(|p| !p.is_empty()).map(|p| format!("/:{p}")).collect::<String>() + "/:";
    Ok(Some([dir, f.to_string(), vol_name, vid]))
}

fn loc_tag(l: &[String; 4]) -> String {
    format!("<LOCATION DIR=\"{}\" FILE=\"{}\" VOLUME=\"{}\" VOLUMEID=\"{}\">", esc(&l[0]), esc(&l[1]), esc(&l[2]), esc(&l[3]))
}

/// `_pkey(attrs(tag))`.
fn pkey_of(tag: &str) -> String {
    let a = attrs(tag);
    format!("{}{}{}", get(&a, "VOLUME").unwrap_or(""), get(&a, "DIR").unwrap_or(""), get(&a, "FILE").unwrap_or(""))
}

/// `os.path.splitext(os.path.basename(p))[0]`.
fn stem(p: &str) -> &str {
    let base = crate::plans::basename(p);
    let ext = py::splitext_ext(base);
    &base[..base.len() - ext.len()]
}

/// `re.sub(r'(<COLLECTION\b[^>]*\bENTRIES=")(\d+)"', +n, t, count=1)`.
fn bump_entries(t: &str, n: usize) -> Result<String> {
    let mut at = 0;
    while let Some(k) = t[at..].find("<COLLECTION") {
        let s = at + k;
        let e = s + "<COLLECTION".len();
        at = s + 1;
        if !py::boundary_at(t, e) {
            continue;
        }
        let end = t[e..].find('>').map_or(t.len(), |k| e + k);
        // [^>]* is greedy: the last place in the tag where \bENTRIES="\d+" fits
        let mut best = None;
        let mut i = e;
        while let Some(k) = t[i..end].find("ENTRIES=\"") {
            let p = i + k;
            i = p + 1;
            let before_ok = t[..p].chars().next_back().is_none_or(|c| !py::is_word(c));
            if !before_ok {
                continue;
            }
            let q = p + "ENTRIES=\"".len();
            let digits: usize = t[q..].chars().take_while(|&c| py::decimal(c).is_some()).map(char::len_utf8).sum();
            if digits > 0 && t[q + digits..].starts_with('"') {
                best = Some((q, q + digits));
            }
        }
        if let Some((a, b)) = best {
            let v = py::int(&t[a..b]).ok_or_else(|| Error::Unsupported("ENTRIES int()".into()))?;
            let v = v.checked_add(n as i128).ok_or_else(|| Error::Unsupported("ENTRIES too big".into()))?;
            return Ok(format!("{}{v}{}", &t[..a], &t[b..]));
        }
    }
    Ok(t.to_string())
}

#[derive(Clone, Debug, Default)]
pub struct Add {
    pub path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub size: Option<i128>,
    /// more of the ENTRY's attributes, before TITLE (a lock: `lock_attrs`)
    pub attrs: Vec<(String, String)>,
    /// INFO's attributes before FILESIZE (Traktor's KEY)
    pub info: Vec<(String, String)>,
    /// elements after INFO, as they are (TEMPO, MUSICAL_KEY, the grid's CUE_V2: `copied`)
    pub body: String,
}

pub struct Edit {
    pub text: String,
    pub no_volume: Vec<String>,
    pub added: usize,
    /// the added entries' keys in playlists (VOLUME + DIR + FILE), in the order added
    pub keys: Vec<String>,
}

/// The edit after `trackfiles.plan`: moves (old LOCATION tag, new path) in the plan's order, then the adds.
pub fn edit(t: &str, moves: &[(String, String)], adds: &[Add], vols: &[(String, String)]) -> Result<Edit> {
    let vols: HashMap<String, String> = vols.iter().cloned().collect();
    let mut text = t.to_string();
    let mut no_volume = vec![];
    for (old, new_path) in moves {
        let Some(loc) = location_for(new_path, &vols)? else {
            no_volume.push(new_path.clone());
            continue;
        };
        let old_key = pkey_of(old);
        text = text.replacen(old.as_str(), &loc_tag(&loc), 1);
        let new_key = format!("{}{}{}", loc[2], loc[0], loc[1]);
        // the playlists' keys as Traktor writes them (">" raw) and as this app's writes do ("&gt;")
        let new_attr = format!("KEY=\"{}\"", esc(&new_key));
        for old_attr in [format!("KEY=\"{}\"", esc(&old_key).replace("&gt;", ">")), format!("KEY=\"{}\"", esc(&old_key))] {
            text = text.replace(&old_attr, &new_attr);
        }
    }
    let mut entries = String::new();
    let mut added = 0;
    let mut keys = vec![];
    let pairs = |v: &[(String, String)]| v.iter().map(|(k, x)| format!(" {k}=\"{}\"", esc(x))).collect::<String>();
    for a in adds {
        let Some(loc) = location_for(&a.path, &vols)? else {
            no_volume.push(a.path.clone());
            continue;
        };
        let title = a.title.as_deref().filter(|s| !s.is_empty()).map_or_else(|| stem(&a.path).to_string(), str::to_string);
        let artist = a.artist.as_deref().filter(|s| !s.is_empty()).map_or(String::new(), |s| format!(" ARTIST=\"{}\"", esc(s)));
        let size = match a.size {
            Some(s) if s != 0 => format!(" FILESIZE=\"{}\"", s.div_euclid(1024)),
            _ => String::new(),
        };
        let info = if a.info.is_empty() && size.is_empty() { String::new() } else { format!("<INFO{}{size}></INFO>", pairs(&a.info)) };
        entries.push_str(&format!("<ENTRY{} TITLE=\"{}\"{artist}>{}</LOCATION>{info}{}</ENTRY>\n", pairs(&a.attrs), esc(&title),
                                  loc_tag(&loc), a.body));
        keys.push(format!("{}{}{}", loc[2], loc[0], loc[1]));
        added += 1;
    }
    if added > 0 {
        let Some(at) = text.find("</COLLECTION>") else {
            return Err(Error::Unsupported("no </COLLECTION> to add before".into()));
        };
        text = format!("{}{entries}{}", &text[..at], &text[at..]);
        text = bump_entries(&text, added)?;
    }
    Ok(Edit { text, no_volume, added, keys })
}

/// The collection's entry for the file at `path` (its LOCATION, either spelling of an accent), if Traktor has it.
pub fn entry_at<'a>(t: &'a str, path: &str) -> Option<&'a str> {
    let want = nfc(path);
    entries(body(t).ok()?).into_iter().find(|e| {
        search_tag(e, "LOCATION", 0).is_some_and(|(a, b)| location_paths(&attrs(&e[a..b])).iter().any(|p| nfc(p) == want))
    })
}

/// What a file made from a track takes from the track's entry (a stem the DJ-tools export wrote): Traktor's key
/// (INFO's KEY, MUSICAL_KEY), its tempo (TEMPO) and its beat grid (the CUE_V2 markers of TYPE 4), the markers moved
/// by `shift_ms` (a marker that would land before the start goes whole beats later, the grid the same).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copied {
    pub info: Vec<(String, String)>,
    pub body: String,
    /// TEMPO's BPM
    pub bpm: Option<f64>,
    /// a tempo and at least one grid marker: what a lock keeps
    pub grid: bool,
}

pub fn copied(entry: &str, shift_ms: f64) -> Result<Copied> {
    let mut c = Copied::default();
    let whole = |name: &str, from: usize| -> Option<(usize, usize)> {
        let (a, b) = search_tag(entry, name, from)?;
        let close = format!("</{name}>");
        let end = entry[b..].find(&close).map_or(b, |k| b + k + close.len());
        Some((a, end))
    };
    if let Some((a, b)) = search_tag(entry, "INFO", 0)
        && let Some(k) = get(&attrs(&entry[a..b]), "KEY").filter(|k| !k.is_empty())
    {
        c.info.push(("KEY".into(), k.to_string()));
    }
    if let Some((a, b)) = whole("TEMPO", 0) {
        c.bpm = get(&attrs(&entry[a..b]), "BPM").and_then(py::float).filter(|v| v.is_finite() && *v > 0.0);
        c.body.push_str(&entry[a..b]);
        c.body.push('\n');
    }
    if let Some((a, b)) = whole("MUSICAL_KEY", 0) {
        c.body.push_str(&entry[a..b]);
        c.body.push('\n');
    }
    let mut at = 0;
    while let Some((a, b)) = whole("CUE_V2", at) {
        at = b;
        let Some((_, h)) = search_tag(entry, "CUE_V2", a) else { break };
        let head = &entry[a..h];
        let at_ = attrs(head);
        if get(&at_, "TYPE") != Some("4") {
            continue;
        }
        let Some(start) = get(&at_, "START").and_then(py::float).filter(|v| v.is_finite()) else { continue };
        let beat = c.bpm.map_or(0.0, |b| 60_000.0 / b);
        let mut ms = start + shift_ms;
        if ms < 0.0 && beat > 0.0 {
            ms += (-ms / beat).ceil() * beat;
        }
        let ms = ms.max(0.0);
        c.body.push_str(&set_attr(head, "START", &format!("{ms:.6}"))?);
        c.body.push_str(&entry[h..b]);
        c.body.push('\n');
        c.grid = true;
    }
    c.grid &= c.bpm.is_some();
    Ok(c)
}

/// An entry's lock, as Traktor writes it when you lock a track's grid (`stamp`: local time, "2026-12-18T01:06:00").
pub fn lock_attrs(stamp: &str) -> Vec<(String, String)> {
    vec![("LOCK".into(), "1".into()), ("LOCK_MODIFICATION_TIME".into(), stamp.into())]
}

/// `keys` added to the playlist `name` (a root playlist made when there's none: `setplan::playlist_node` with
/// `seed`), the keys it has already left out. (new text, tracks it had, tracks it has now; None: it was made).
pub fn into_playlist(t: &str, name: &str, keys: &[String], seed: &str) -> Result<(String, Option<usize>, usize)> {
    let head = format!("<NODE TYPE=\"PLAYLIST\" NAME=\"{}\">", esc(name));
    let Some(i) = t.find(&head) else {
        let node = crate::setplan::playlist_node(name, keys, seed);
        return Ok((crate::traktor::insert_root_node(t, &node)?, None, keys.len()));
    };
    let end = crate::traktor::node_span(t, i)?;
    let node = &t[i..end];
    let Some((pa, pb)) = search_tag(node, "PLAYLIST", head.len()) else {
        return Err(Error::Unsupported(format!("the playlist {name} has no PLAYLIST element")));
    };
    let has: Vec<String> = crate::traktor::findall_tags(node, "PRIMARYKEY").iter().filter_map(|k| get(&attrs(k), "KEY").map(str::to_string)).collect();
    let mut new: Vec<&String> = vec![];
    for k in keys {
        if !has.contains(k) && !new.contains(&k) {
            new.push(k);
        }
    }
    let n = has.len() + new.len();
    let entries: String = new.iter().map(|k| format!("<ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"{}\"></PRIMARYKEY>\n</ENTRY>\n", esc(k))).collect();
    let tag = crate::traktor::set_attr(&node[pa..pb], "ENTRIES", &n.to_string())?;
    let node2 = match node.rfind("</PLAYLIST>") {
        Some(close) => format!("{}{tag}{}{entries}{}", &node[..pa], &node[pb..close], &node[close..]),
        // Traktor saves a playlist with no tracks as `<PLAYLIST ENTRIES="0" … />`: opened for the new ones
        None if tag.ends_with("/>") => {
            if new.is_empty() {
                return Ok((t.to_string(), Some(has.len()), n));
            }
            format!("{}{}>\n{entries}</PLAYLIST>{}", &node[..pa], tag[..tag.len() - 2].trim_end(), &node[pb..])
        }
        None => return Err(Error::Unsupported(format!("the playlist {name} has no </PLAYLIST>"))),
    };
    Ok((format!("{}{node2}{}", &t[..i], &t[end..]), Some(has.len()), n))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A moved file with ">" in its name: Traktor writes the playlist's KEY with ">" raw, so the rewrite looked for
    /// "&gt;" and left the playlist pointing at the old place.
    #[test]
    fn a_move_rewrites_playlist_keys_traktor_wrote_raw() {
        let old = r#"<LOCATION DIR="/:Music/:" FILE="a &gt; b.mp3" VOLUME="HD" VOLUMEID="v1">"#;
        let nml = format!("<COLLECTION ENTRIES=\"1\"><ENTRY>{old}</LOCATION></ENTRY></COLLECTION>\n<PLAYLISTS>\
            <ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"HD/:Music/:a > b.mp3\"></PRIMARYKEY></ENTRY>\
            <ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"HD/:Music/:a &gt; b.mp3\"></PRIMARYKEY></ENTRY></PLAYLISTS>");
        let e = edit(&nml, &[(old.to_string(), "/New/a > b.mp3".to_string())], &[], &[(String::new(), "HD\0v1".to_string())]).unwrap();
        assert!(!e.text.contains("/:Music/:"), "{}", e.text);
        assert_eq!(e.text.matches("KEY=\"HD/:New/:a &gt; b.mp3\"").count(), 2, "{}", e.text);
    }

    const TRACK: &str = r#"<ENTRY MODIFIED_DATE="2026/8/26" LOCK="1" LOCK_MODIFICATION_TIME="2026-08-26T10:41:02" TITLE="Song"><LOCATION DIR="/:Music/:" FILE="Cafe&#x301; &amp; co.flac" VOLUME="HD" VOLUMEID="v1"></LOCATION>
<MODIFICATION_INFO AUTHOR_TYPE="user"></MODIFICATION_INFO>
<INFO BITRATE="1411" GENRE="House" KEY="F#" PLAYTIME="300" FILESIZE="144"></INFO>
<TEMPO BPM="125.000000" BPM_QUALITY="100.000000"></TEMPO>
<MUSICAL_KEY VALUE="6"></MUSICAL_KEY>
<CUE_V2 NAME="AutoGrid" DISPL_ORDER="0" TYPE="4" START="100.000000" LEN="0.000000" REPEATS="-1" HOTCUE="-1"><GRID BPM="125.000000"></GRID>
</CUE_V2>
<CUE_V2 NAME="Drop" DISPL_ORDER="0" TYPE="0" START="30100.000000" LEN="0.000000" REPEATS="-1" HOTCUE="1"></CUE_V2>
</ENTRY>
"#;

    /// A stem's entry takes the track's key, tempo and grid (not its cues, genre or lock), the grid moved by the two
    /// files' offsets, whole beats later when that would put it before the start.
    #[test]
    fn a_stem_copies_key_tempo_and_grid() {
        let track = TRACK.replace("&#x301;", "\u{301}"); // the decomposed spelling, as macOS may hand it over
        let nml = format!("<NML><COLLECTION ENTRIES=\"1\">{track}</COLLECTION></NML>");
        assert!(entry_at(&nml, "/Volumes/HD/Music/Caf\u{e9} & co.flac").is_some()); // the composed spelling finds it
        assert!(entry_at(&nml, "/Music/Cafe\u{301} & co.flac").is_some());
        assert!(entry_at(&nml, "/Music/other.flac").is_none());
        let e = entry_at(&nml, "/Music/Caf\u{e9} & co.flac").unwrap();
        let c = copied(e, -50.0).unwrap();
        assert_eq!(c.info, vec![("KEY".to_string(), "F#".to_string())]);
        assert_eq!(c.bpm, Some(125.0));
        assert!(c.grid);
        assert!(c.body.contains("<TEMPO BPM=\"125.000000\" BPM_QUALITY=\"100.000000\"></TEMPO>\n<MUSICAL_KEY VALUE=\"6\"></MUSICAL_KEY>\n"), "{}", c.body);
        assert!(c.body.contains("TYPE=\"4\" START=\"50.000000\""), "{}", c.body);
        assert!(c.body.contains("<GRID BPM=\"125.000000\"></GRID>\n</CUE_V2>"), "{}", c.body);
        assert!(!c.body.contains("Drop") && !c.body.contains("LOCK") && !c.body.contains("GENRE"), "{}", c.body);
        // 100 - 580 ms is before the start: one beat (480 ms) later
        assert!(copied(e, -580.0).unwrap().body.contains("START=\"0.000000\""));
        assert!(copied(e, -581.0).unwrap().body.contains("START=\"479.000000\""));
        // no tempo: nothing to lock
        let bare = copied(&e.replace("<TEMPO BPM=\"125.000000\" BPM_QUALITY=\"100.000000\"></TEMPO>", ""), 0.0).unwrap();
        assert!(!bare.grid && bare.bpm.is_none());
    }

    /// Adds as before keep their bytes; a stem's add carries its lock, key and the copied parts.
    #[test]
    fn an_add_with_a_lock_and_copied_parts() {
        let nml = "<NML><COLLECTION ENTRIES=\"0\"></COLLECTION></NML>";
        let vols = [(String::new(), "HD\0v1".to_string())];
        let plain = Add { path: "/Music/a.wav".into(), title: Some("A".into()), artist: Some("B".into()), size: Some(4096), ..Default::default() };
        let e = edit(nml, &[], std::slice::from_ref(&plain), &vols).unwrap();
        assert_eq!(e.text, "<NML><COLLECTION ENTRIES=\"1\"><ENTRY TITLE=\"A\" ARTIST=\"B\"><LOCATION DIR=\"/:Music/:\" FILE=\"a.wav\" VOLUME=\"HD\" VOLUMEID=\"v1\"></LOCATION><INFO FILESIZE=\"4\"></INFO></ENTRY>\n</COLLECTION></NML>");
        assert_eq!(e.keys, vec!["HD/:Music/:a.wav".to_string()]);
        let stem = Add { attrs: lock_attrs("2026-12-18T01:06:00"), info: vec![("KEY".into(), "F#".into())], body: "<TEMPO BPM=\"125\"></TEMPO>\n".into(), ..plain };
        let e = edit(nml, &[], &[stem], &vols).unwrap();
        assert!(e.text.contains("<ENTRY LOCK=\"1\" LOCK_MODIFICATION_TIME=\"2026-12-18T01:06:00\" TITLE=\"A\" ARTIST=\"B\"><LOCATION "), "{}", e.text);
        assert!(e.text.contains("</LOCATION><INFO KEY=\"F#\" FILESIZE=\"4\"></INFO><TEMPO BPM=\"125\"></TEMPO>\n</ENTRY>"), "{}", e.text);
        assert!(crate::write::check_xml(&e.text).is_ok());
    }

    /// The stems' playlist: made at the root the first time, then only the new keys added (a key Traktor saved with
    /// ">" raw is the same key).
    #[test]
    fn the_stems_playlist_grows() {
        let nml = "<NML><COLLECTION ENTRIES=\"0\"></COLLECTION>\n<PLAYLISTS><NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"0\"></SUBNODES></NODE></PLAYLISTS></NML>";
        let k = |s: &str| s.to_string();
        let (t, was, now) = into_playlist(nml, "Track Analyzer stems", &[k("HD/:a > b.wav"), k("HD/:c.wav")], "stems").unwrap();
        assert_eq!((was, now), (None, 2));
        assert!(t.contains("<SUBNODES COUNT=\"1\"><NODE TYPE=\"PLAYLIST\" NAME=\"Track Analyzer stems\"><PLAYLIST ENTRIES=\"2\""), "{t}");
        // as Traktor saves it
        let saved = t.replace("KEY=\"HD/:a &gt; b.wav\"", "KEY=\"HD/:a > b.wav\"");
        let (t2, was, now) = into_playlist(&saved, "Track Analyzer stems", &[k("HD/:a > b.wav"), k("HD/:d.wav"), k("HD/:d.wav")], "stems").unwrap();
        assert_eq!((was, now), (Some(2), 3));
        assert!(t2.contains("<PLAYLIST ENTRIES=\"3\""), "{t2}");
        assert_eq!(t2.matches("PRIMARYKEY TYPE").count(), 3, "{t2}");
        assert!(t2.contains("KEY=\"HD/:d.wav\"></PRIMARYKEY>\n</ENTRY>\n</PLAYLIST>"), "{t2}");
        assert!(crate::write::check_xml(&t2).is_ok());
    }

    /// Emptied in Traktor, the playlist is saved self-closing: the sync's Stems step failed with "has no </PLAYLIST>"
    /// on every run. It's opened for the new keys; with none to add, nothing changes.
    #[test]
    fn the_stems_playlist_saved_empty_by_traktor() {
        let nml = "<NML><COLLECTION ENTRIES=\"0\"></COLLECTION>\n<PLAYLISTS><NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"1\">\n\
            <NODE TYPE=\"PLAYLIST\" NAME=\"Track Analyzer stems\">\n<PLAYLIST ENTRIES=\"0\" TYPE=\"LIST\" UUID=\"7295\"/>\n</NODE>\n\
            </SUBNODES></NODE></PLAYLISTS></NML>";
        let (t, was, now) = into_playlist(nml, "Track Analyzer stems", &["HD/:c.wav".to_string()], "stems").unwrap();
        assert_eq!((was, now), (Some(0), 1));
        assert!(t.contains("<PLAYLIST ENTRIES=\"1\" TYPE=\"LIST\" UUID=\"7295\">\n<ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"HD/:c.wav\"></PRIMARYKEY>\n</ENTRY>\n</PLAYLIST>\n</NODE>"), "{t}");
        assert!(crate::write::check_xml(&t).is_ok());
        assert_eq!(into_playlist(nml, "Track Analyzer stems", &[], "stems").unwrap(), (nml.to_string(), Some(0), 0));
    }
}
