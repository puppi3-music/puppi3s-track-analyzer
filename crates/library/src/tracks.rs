//! `traktor.sync_tracks`'s two passes over the collection (docs/RUST.md stage 9b-2): the scan for
//! `trackfiles.plan` (present files, missing ones, the volumes Traktor knows) and the edit (relinks, added
//! entries, ENTRIES). Python keeps the plan, the stats and `_save`.

use crate::py;
use crate::text::nfc;
use crate::traktor::{Error, Result, attrs, esc, get, is_drive, location_paths, search_tag};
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

/// The name a present entry's volume is learned under: its own for a drive, a share or a disk in /Volumes, "" for the
/// boot volume (a share under "" would be the volume of every file that has no drive).
fn vol_key<'a>(v: &'a str, found: &str) -> &'a str {
    if is_drive(v) || crate::pathpy::is_share(v) || found.starts_with("/Volumes/") { v } else { "" }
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
            let key = vol_key(v, found);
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

/// What follows the share `vol` (`\\server\share`, either slash, any case) in `path`, from its `\`: None for a path
/// that isn't on that share.
fn after_share<'a>(path: &'a str, vol: &str) -> Option<&'a str> {
    crate::pathpy::nt_tail_under(path, vol)
}

/// `_location_for(path, vols)` as (DIR, FILE, VOLUME, VOLUMEID), or None for a volume Traktor doesn't know. A file on
/// a share (`\\server\share\…`, Windows) gets the volume an entry of the collection names that share by; Python
/// gave it the boot volume, with the whole path as its FILE.
fn location_for(path: &str, vols: &HashMap<String, String>) -> Result<Option<[String; 4]>> {
    let head: String = path.chars().take(2).collect();
    let (vol, rest) = if is_drive(&head) {
        let k = head.len();
        (head.clone(), path[k..].replace('\\', "/"))
    } else if path.starts_with("\\\\") {
        let known = vols.keys().filter(|k| crate::pathpy::is_share(k)).filter_map(|k| after_share(path, k).map(|t| (k, t)));
        let Some((k, tail)) = known.max_by_key(|(k, _)| k.len()) else { return Ok(None) };
        (k.clone(), tail.replace('\\', "/"))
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

pub struct Add {
    pub path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub size: Option<i128>,
}

pub struct Edit {
    pub text: String,
    pub no_volume: Vec<String>,
    pub added: usize,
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
    for a in adds {
        let Some(loc) = location_for(&a.path, &vols)? else {
            no_volume.push(a.path.clone());
            continue;
        };
        let title = a.title.as_deref().filter(|s| !s.is_empty()).map_or_else(|| stem(&a.path).to_string(), str::to_string);
        let artist = a.artist.as_deref().filter(|s| !s.is_empty()).map_or(String::new(), |s| format!(" ARTIST=\"{}\"", esc(s)));
        let size = match a.size {
            Some(s) if s != 0 => format!("<INFO FILESIZE=\"{}\"></INFO>", s.div_euclid(1024)),
            _ => String::new(),
        };
        entries.push_str(&format!("<ENTRY TITLE=\"{}\"{artist}>{}</LOCATION>{size}</ENTRY>\n", esc(&title), loc_tag(&loc)));
        added += 1;
    }
    if added > 0 {
        let Some(at) = text.find("</COLLECTION>") else {
            return Err(Error::Unsupported("no </COLLECTION> to add before".into()));
        };
        text = format!("{}{entries}{}", &text[..at], &text[at..]);
        text = bump_entries(&text, added)?;
    }
    Ok(Edit { text, no_volume, added })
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

    /// A file on a share gets the volume the collection's own entries name that share by, in Traktor's spelling;
    /// a share no entry is on is a volume Traktor doesn't know (never the boot volume with the whole path as FILE).
    #[test]
    fn a_file_on_a_share() {
        let vols: HashMap<String, String> = [("C:", "C:\0c1"), ("\\\\NAS\\music", "\\\\NAS\\music\0n1"), ("//nas/other", "//nas/other\0n2"), ("", "HD\0v1")]
            .iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let at = |p: &str| location_for(p, &vols).unwrap();
        let s = |v: [&str; 4]| Some(v.map(str::to_string));
        assert_eq!(at("\\\\nas\\Music\\Sets\\2026\\x.mp3"), s(["/:Sets/:2026/:", "x.mp3", "\\\\NAS\\music", "n1"]));
        assert_eq!(at("\\\\nas\\music\\x.mp3"), s(["/:", "x.mp3", "\\\\NAS\\music", "n1"]));
        assert_eq!(at("\\\\nas\\other\\a\\x.mp3"), s(["/:a/:", "x.mp3", "//nas/other", "n2"]));
        assert_eq!(at("\\\\nas\\musical\\x.mp3"), None);
        assert_eq!(at("\\\\elsewhere\\music\\x.mp3"), None);
        assert_eq!(at("C:\\Music\\x.mp3"), s(["/:Music/:", "x.mp3", "C:", "c1"]));
        assert_eq!(at("/Music/x.mp3"), s(["/:Music/:", "x.mp3", "HD", "v1"]));
        // the scan learns a share under its own name
        assert_eq!(vol_key("\\\\nas\\music", "\\\\nas\\music\\x\\a.mp3"), "\\\\nas\\music");
        assert_eq!((vol_key("C:", "C:\\a.mp3"), vol_key("USB", "/Volumes/USB/a.mp3"), vol_key("Macintosh HD", "/Users/a.mp3")), ("C:", "USB", ""));
    }
}
