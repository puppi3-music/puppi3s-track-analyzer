//! names.py's pure parts (docs/RUST.md stage 13-6): `usable`, `plan` and the NML rewrite of `_stamp`. Writing the
//! tags, the record and `traktor._save` stay in Python (they call code already in Rust).

use crate::pathpy as pp;
use crate::py;
use crate::text::nfc;
use crate::traktor::{attrs, get, location_paths, match_tag, set_attr, Error, Result};
use crate::write::{file_tags, stamp_if_unchanged};
use store::{Sql, Value};

pub const FIELDS: [&str; 2] = ["artist", "title"];

/// `Path(p).stem` (POSIX).
pub fn stem(p: &str) -> Result<String> {
    let name = pp::name(p, pp::WIN)?;
    Ok(match name.rfind('.') {
        Some(i) if i > 0 && i < name.len() - 1 => name[..i].to_string(),
        _ => name,
    })
}

/// `re.search(rf"(?<!\w){re.escape(v)}(?!\w)", stem)` for a non-empty v.
fn whole(v: &str, stem: &str) -> bool {
    stem.match_indices(v).map(|(i, _)| i).chain(
        // overlapping starts too: re.search tries every position
        (1..stem.len()).filter(|&i| stem.is_char_boundary(i) && stem[i..].starts_with(v)),
    ).any(|i| {
        let before = stem[..i].chars().next_back().is_none_or(|c| !py::is_word(c));
        let after = stem[i + v.len()..].chars().next().is_none_or(|c| !py::is_word(c));
        before && after
    })
}

/// A name cut short at a letter outside ASCII, whole again: the part of the file's name ("Artist - Title") it starts. Traktor
/// makes "Ay" of "Ayū - Space to Come.mp3" (it keeps ö and é). None: cut some other way, so not to be trusted.
fn uncut<'a>(v: &str, stem: &'a str) -> Option<&'a str> {
    let parts: Vec<&str> = stem.split(" - ").map(str::trim).collect();
    let rest_is = |p: &str| p.strip_prefix(v).and_then(|r| r.chars().next()).is_some_and(|c| !c.is_ascii() && c.is_alphanumeric());
    parts.iter().copied().find(|p| parts.len() > 1 && rest_is(p))
}

/// `usable(path, dj)`: [(field, value)] with dj's artist and title (None: missing or not truthy).
pub fn usable(path: &str, dj: &[(&str, Option<&str>)]) -> Result<Vec<(&'static str, String)>> {
    let stem = nfc(&stem(path)?);
    let mut out = vec![];
    for k in FIELDS {
        let raw = dj.iter().find(|(f, _)| *f == k).and_then(|x| x.1).unwrap_or("");
        let v = nfc(py::strip(raw));
        if v.is_empty() || (k == "title" && v == stem) {
            continue;
        }
        if stem.contains(&v) && !whole(&v, &stem) {
            let Some(v) = uncut(&v, &stem) else { continue };
            out.push((k, v.to_string()));
            continue;
        }
        out.push((k, v));
    }
    Ok(out)
}

/// A track the last scan found without a name the DJ app has.
pub struct Nameless {
    pub path: String,
    /// the names its file still lacks, to write
    pub want: Vec<(&'static str, String)>,
    /// the names its file got since, some other way: (field, the file's, the DJ app's made whole)
    pub have: Vec<(&'static str, String, String)>,
}

/// `plan(meta)` on Python's connection; `meta(path)`: the DJ app's (artist, title), None for a path it lacks. As the Tracks
/// list counts them (`names_from_dj`), so a file named since its scan is one of them too.
pub fn plan(sql: &mut dyn Sql, meta: &mut dyn FnMut(&str) -> Result<Option<[Option<String>; 2]>>) -> Result<Vec<Nameless>> {
    let rows = sql.query("SELECT path, artist, title FROM tracks WHERE COALESCE(artist, '') = '' OR COALESCE(title, '') = ''", &[])
        .map_err(Error::Raised)?;
    let mut out = vec![];
    let mut count = crate::counter::Counter::new(rows.len(), "reading the names in your files");
    for (i, r) in rows.into_iter().enumerate() {
        count.at(i);
        let path = match &r[0] {
            Value::Text(s) => s.clone(),
            _ => return Err(Error::Unsupported("a path that isn't text".into())),
        };
        let dj = meta(&path)?.unwrap_or_default();
        if !dj.iter().any(|v| v.as_deref().is_some_and(|s| !s.is_empty())) || !crate::ondisk::is_file(&path) {
            continue;
        }
        let Some(tags) = file_tags(&path) else { continue };
        let has = |k: &str| tags.iter().find(|(f, _)| *f == k).and_then(|(_, v)| v.as_deref()).map(py::strip).filter(|s| !s.is_empty());
        let scanned = |k: &str| matches!(&r[if k == "artist" { 1 } else { 2 }], Value::Text(s) if !s.is_empty());
        let pairs = [("artist", dj[0].as_deref()), ("title", dj[1].as_deref())];
        let (mut want, mut have) = (vec![], vec![]);
        for (k, v) in usable(&path, &pairs)? {
            match has(k) {
                None => want.push((k, v)),
                Some(now) if !scanned(k) => have.push((k, now.to_string(), v)),
                Some(_) => {}
            }
        }
        if !want.is_empty() || !have.is_empty() {
            out.push(Nameless { path, want, have });
        }
    }
    Ok(out)
}

/// `<ENTRY\b.*?</ENTRY>` (DOTALL) matches: byte ranges.
fn entries(t: &str) -> Vec<(usize, usize)> {
    let (mut out, mut i) = (vec![], 0);
    while let Some(k) = t[i..].find("<ENTRY") {
        let s = i + k;
        let a = s + 6;
        if !t[a..].chars().next().is_none_or(|c| !py::is_word(c)) {
            i = s + 1;
            continue;
        }
        let Some(e) = t[a..].find("</ENTRY>") else { break };
        let e = a + e + 8;
        out.push((s, e));
        i = e;
    }
    out
}

/// `re.search(r"<LOCATION\b(?:[^>\x22]|\x22[^\x22]*\x22)*>", entry)`.
fn location(entry: &str) -> Option<&str> {
    let b = entry.as_bytes();
    let mut i = 0;
    while let Some(k) = entry[i..].find("<LOCATION") {
        let s = i + k;
        let mut j = s + 9;
        if entry[j..].chars().next().is_none_or(|c| !py::is_word(c)) {
            loop {
                match b.get(j) {
                    None => break,
                    Some(b'>') => return Some(&entry[s..=j]),
                    Some(b'"') => match entry[j + 1..].find('"') {
                        Some(q) => j += q + 2,
                        None => break,
                    },
                    Some(_) => j += 1,
                }
            }
        }
        i = s + 1;
    }
    None
}

/// A track's artist or title (`field`) to change in Traktor, where it still is `from`.
pub struct Rename {
    pub path: String,
    pub field: &'static str,
    pub from: String,
    pub to: String,
}

/// The entry with `set`'s names for a track at one of `found`, and how many changed.
fn renamed(entry: &str, found: &[String], set: &[Rename]) -> Result<(String, usize)> {
    let (mut out, mut n) = (entry.to_string(), 0);
    for r in set.iter().filter(|r| found.contains(&r.path)) {
        let Some(k) = match_tag(&out, "ENTRY") else { continue };
        let name = if r.field == "artist" { "ARTIST" } else { "TITLE" };
        if get(&attrs(&out[..k]), name) == Some(r.from.as_str()) {
            out = format!("{}{}", set_attr(&out[..k], name, &r.to)?, &out[k..]);
            n += 1;
        }
    }
    Ok((out, n))
}

/// `_stamp`'s edit of the text, after `set`'s names: (new text, stamped, not stamped, names changed). `nml`: the file's
/// name for the error.
pub fn stamp_text(text: &str, paths: &[String], set: &[Rename], nml: &str) -> Result<(String, usize, usize, usize)> {
    let (Some(c0), Some(c1)) = (text.find("<COLLECTION"), text.find("</COLLECTION>")) else {
        return Err(Error::Py(format!("SystemExit: {nml} doesn't look like a Traktor collection (no COLLECTION section).")));
    };
    let (mut stamped, mut not, mut names) = (0, 0, 0);
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..c0]);
    if c0 <= c1 {
        let body = &text[c0..c1];
        let mut last = 0;
        for (s, e) in entries(body) {
            out.push_str(&body[last..s]);
            let entry = &body[s..e];
            let found = location(entry).map(|l| location_paths(&attrs(l))).unwrap_or_default();
            if found.iter().any(|f| paths.contains(f)) {
                let (entry, n) = renamed(entry, &found, set)?;
                names += n;
                let (new, how) = stamp_if_unchanged(&entry, &found)?;
                stamped += (how == "stamped") as usize;
                not += (how == "tags_changed") as usize;
                out.push_str(&new);
            } else {
                out.push_str(entry);
            }
            last = e;
        }
        out.push_str(&body[last..]);
    }
    // text[c0:c1] is empty when </COLLECTION> comes first; text[c1:] then repeats what lies between
    out.push_str(&text[c1..]);
    Ok((out, stamped, not, names))
}

#[cfg(test)]
mod tests {
    /// A name Traktor cut at a letter it can't take comes whole from the file's name; one cut any other way isn't used.
    #[test]
    fn a_cut_name_is_made_whole() {
        let names = |file: &str, artist: &str, title: &str| super::usable(&format!("/m/{file}.mp3"), &[("artist", Some(artist)), ("title", Some(title))])
            .unwrap().into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" | ");
        assert_eq!(names("Ayū - 03 - Space to Come", "Ay", "Space to Come"), "artist=Ayū | title=Space to Come");
        assert_eq!(names("Ayu\u{304} - Song", "Ay", "Song"), "artist=Ayū | title=Song"); // a Mac's spelling of ū
        assert_eq!(names("Bedřich & Łona - Vltava", "Bed", "Vltava"), "artist=Bedřich & Łona | title=Vltava");
        assert_eq!(names("Ann - Moře klidu", "Ann", "Mo"), "artist=Ann | title=Moře klidu");
        assert_eq!(names("Kölsch - Grey", "Kölsch", "Grey"), "artist=Kölsch | title=Grey"); // not cut
        assert_eq!(names("Ayla - Song", "Ay", "Song"), "title=Song"); // cut, but at no such letter
        assert_eq!(names("DJ Ayū - Song", "Ay", "Song"), "title=Song"); // not the start of that part
        assert_eq!(names("Ayū", "Ay", ""), ""); // no artist and title in the file's name
    }
}
