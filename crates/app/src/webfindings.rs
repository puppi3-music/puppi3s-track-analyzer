//! What the Overview says about your music in sentences (docs/UX.md B2): the stats answer's `findings`. Each passes a
//! fixed bar or isn't there, so the list can be empty. Each is {id, text, q, n}: the Tracks tab's filter it links to
//! (js/query.js) and how many tracks that lists; a colour's also names the colour.

use super::*;

/// Fewer tracks than this with a BPM say nothing about tempo, nor fewer of one colour about that colour.
const MIN_TEMPO: usize = 20;
const MIN_COLOUR: usize = 10;
/// A key with under FEW tracks, both its neighbours on the wheel with MANY or more.
const FEW: usize = 3;
const MANY: usize = 10;
const MIN_NO_CUES: usize = 5;

/// One track, as the Tracks tab's filters see it.
#[derive(Default, Clone)]
struct Track {
    bpm: Option<i64>,
    key: String,
    genre: String,
    colour: String,
    cues: i64,
    /// the colour model disagrees with your colour, over the recolour threshold, and you haven't decided
    differs: bool,
}

/// The findings of a library.
pub(super) fn all(lib: &str, con: &mut Con) -> Result<Vec<Json>, Error> {
    let have: Vec<String> = con.query("PRAGMA table_info(tracks)", &[]).map_err(sql)?.into_iter()
        .filter_map(|r| if let Value::Text(n) = &r[1] { Some(n.clone()) } else { None }).collect();
    let cols = ["path", "genre", "traktor_color", "color", "traktor_bpm", "bpm", "traktor_camelot", "cnn_camelot", "camelot"]
        .map(|c| if have.iter().any(|h| h == c) { c } else { "NULL" });
    let rows = con.query(&format!("SELECT {} FROM tracks WHERE type='track'", cols.join(", ")), &[]).map_err(sql)?;
    let view = is_view(lib);
    let shifted = if view { view_colours(con)? } else { HashMap::new() };
    let text = |v: &Value| if let Value::Text(t) = v { Some(t.clone()).filter(|t| !t.is_empty()) } else { None };
    let yours: HashMap<String, Option<String>> = rows.iter().filter_map(|r| Some((text(&r[0])?, text(&r[2])))).collect();
    let (review, picks) = if view { Default::default() } else { (review_marks(&yours)?, colors::picks()?) };
    let grids: HashMap<String, std::rc::Rc<rbsync::TkTrack>> = match cues::cue_grids(None) {
        Ok(g) => g.into_iter().collect(),
        Err(e) if system_exit(&e).is_some() => HashMap::new(), // no DJ app's library to read
        Err(e) => return Err(e),
    };
    let mut tracks = vec![];
    for r in &rows {
        let p = text(&r[0]).unwrap_or_default();
        let bpm = match vnum(&r[4])?.filter(|b| *b != 0.0) { Some(b) => Some(b), None => vnum(&r[5])? };
        let mine = if view { shifted.get(&p).cloned() } else { text(&r[2]) };
        tracks.push(Track {
            bpm: analysis::round_bpm(bpm),
            key: text(&r[6]).or(text(&r[7])).or(text(&r[8])).unwrap_or_default(),
            genre: text(&r[1]).unwrap_or_default(),
            colour: mine.or(text(&r[3])).unwrap_or_default(),
            cues: grids.get(&p).map_or(0, |d| d.cues.len() as i64),
            differs: review.get(&p).is_some_and(|m| jkey(m, "meets").is_some() && jkey(m, "marked").is_none())
                && !picks.iter().any(|x| x.0 == p && colors::pick_stands(x.1.0, yours[&p].as_deref())),
        });
    }
    Ok(from(&tracks, !grids.is_empty(), view))
}

/// The findings of these tracks; `app`: the DJ app's library could be read, so a track without cues is known to have none;
/// `view`: a tempo view, where every track is at the view's BPM, so the tempo says nothing.
fn from(tracks: &[Track], app: bool, view: bool) -> Vec<Json> {
    let mut out = vec![];
    let mut add = |id: &str, text: String, q: String, n: usize, colour: Option<&str>| {
        let mut o = vec![("id", s(id)), ("text", s(text)), ("q", s(q)), ("n", Json::Int(n as i64))];
        if let Some(c) = colour {
            o.push(("colour", s(c)));
        }
        out.push(obj(o));
    };
    // tempo: the 10 BPM (two 5-BPM bins, as the Overview's tile) with the most tracks, half of them or more
    let bpms: Vec<i64> = tracks.iter().filter_map(|t| t.bpm).collect();
    let inside = |lo: i64| bpms.iter().filter(|b| (lo..lo + 10).contains(*b)).count();
    let best = bpms.iter().flat_map(|b| [b / 5 * 5 - 5, b / 5 * 5]).map(|lo| (inside(lo), std::cmp::Reverse(lo))).max();
    if let Some((n, std::cmp::Reverse(lo))) = best.filter(|(n, _)| !view && bpms.len() >= MIN_TEMPO && 2 * n >= bpms.len()) {
        add("tempo", format!("Most of your tracks ({n} of {}) are {lo}–{} BPM, close enough in tempo to mix with each other.", bpms.len(), lo + 9),
            format!("bpm:{lo}-{}", lo + 9), n, None);
    }
    // colour and genre: two genres hold 60% of a colour, and 1.25 times their share of every track (else it's only what
    // most of the collection is)
    let with_genre: Vec<&Track> = tracks.iter().filter(|t| !t.genre.is_empty()).collect();
    for c in COLOR_NAMES {
        let of: Vec<&&Track> = with_genre.iter().filter(|t| t.colour == c).collect();
        let mut by: HashMap<&str, usize> = HashMap::new();
        for t in &of {
            *by.entry(&t.genre).or_default() += 1;
        }
        let mut by: Vec<(&str, usize)> = by.into_iter().collect();
        by.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        by.truncate(2);
        let n: usize = by.iter().map(|g| g.1).sum();
        let of_all = with_genre.iter().filter(|t| by.iter().any(|g| g.0 == t.genre)).count();
        // n/of ≥ 60%, and n/of ≥ 1.25 · of_all/with_genre
        if of.len() < MIN_COLOUR || 10 * n < 6 * of.len() || 4 * n * with_genre.len() < 5 * of_all * of.len() || by.iter().any(|g| g.0.contains('"')) {
            continue;
        }
        let quoted: Vec<String> = by.iter().map(|g| format!("\"{}\"", g.0)).collect();
        let names: Vec<&str> = by.iter().map(|g| g.0).collect();
        add("colour", format!("Most of your {c} tracks ({n} of {}) are {}.", of.len(), names.join(" or ")),
            format!("colour:{} topgenre:{}", c.to_lowercase(), quoted.join(",")), n, Some(c));
    }
    // what's left to do
    let none = tracks.iter().filter(|t| t.cues == 0).count();
    if app && none >= MIN_NO_CUES {
        add("cues", format!("{none} tracks have no cue points yet."), "cues:none".into(), none, None);
    }
    match tracks.iter().filter(|t| t.differs).count() {
        0 => {}
        1 => add("differs", "1 track sounds like a different colour from the one you gave it.".into(), "colour:differs".into(), 1, None),
        n => add("differs", format!("{n} tracks sound like a different colour from the one you gave them."), "colour:differs".into(), n, None),
    }
    // a gap on the wheel
    let mut keys: HashMap<&str, usize> = HashMap::new();
    for t in tracks {
        *keys.entry(&t.key).or_default() += 1;
    }
    for letter in ["A", "B"] {
        for k in 1..=12 {
            let name = |k: i32| format!("{}{letter}", (k - 1).rem_euclid(12) + 1);
            let count = |k: i32| keys.get(name(k).as_str()).copied().unwrap_or(0);
            let (n, below, above) = (count(k), count(k - 1), count(k + 1));
            if n < FEW && below >= MANY && above >= MANY {
                let have = match n { 0 => "no tracks".to_string(), 1 => "1 track".into(), n => format!("{n} tracks") };
                let here = name(k);
                let listed: usize = library::colledit::camelot_neighbors(&here).unwrap_or_default().iter()
                    .map(|x| keys.get(x.as_str()).copied().unwrap_or(0)).sum();
                add("key", format!("You have {have} in {here}, the key between {} ({below} tracks) and {} ({above}).", name(k - 1), name(k + 1)),
                    format!("key:{here}~"), listed, None);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// n tracks made from `t`
    fn some(n: usize, t: Track) -> Vec<Track> {
        vec![t; n]
    }
    fn bpm(b: i64) -> Track {
        Track { bpm: Some(b), ..Default::default() }
    }
    fn coloured(colour: &str, genre: &str) -> Track {
        Track { colour: colour.into(), genre: genre.into(), ..Default::default() }
    }
    fn keyed(k: &str) -> Track {
        Track { key: k.into(), ..Default::default() }
    }
    /// (id, text, filter, tracks) of each finding
    fn said(t: &[Vec<Track>], app: bool) -> Vec<(String, String, String, i64)> {
        from(&t.concat(), app, false).iter().map(|f| {
            let g = |k: &str| match jkey(f, k) { Some(Json::Str(x)) => x.clone(), _ => panic!("{k}") };
            (g("id"), g("text"), g("q"), jkey(f, "n").and_then(jnum).unwrap() as i64)
        }).collect()
    }

    #[test]
    fn nothing_to_say() {
        assert_eq!(said(&[], true), vec![]);
        assert_eq!(said(&[some(4, Track::default())], true), vec![]);
    }

    #[test]
    fn tempo_band() {
        let f = said(&[some(8, bpm(124)), some(7, bpm(129)), some(15, bpm(150))], false);
        assert_eq!(f, vec![("tempo".into(), "Most of your tracks (15 of 30) are 120–129 BPM, close enough in tempo to mix with each other.".into(),
                            "bpm:120-129".into(), 15)]);
        assert_eq!(said(&[some(7, bpm(124)), some(7, bpm(129)), some(8, bpm(150)), some(8, bpm(170))], false), vec![]); // 14 of 30
        assert_eq!(said(&[some(19, bpm(124))], false), vec![]); // too few to say
        assert_eq!(said(&[some(20, bpm(124)), some(90, Track::default())], false).len(), 1); // of the tracks with a BPM
        // 130 is the next window's, and 125–134 is two bins as well as 120–129 is
        assert_eq!(said(&[some(10, bpm(126)), some(10, bpm(130)), some(4, bpm(121))], false)[0].2, "bpm:125-134");
    }

    #[test]
    fn no_tempo_in_a_view() {
        let t = [some(10, Track { key: "4B".into(), ..bpm(145) }), some(10, Track { key: "6B".into(), ..bpm(145) })].concat();
        let ids = |view| from(&t, false, view).iter().map(|f| jkey(f, "id").cloned()).collect::<Vec<_>>();
        assert_eq!(ids(false), [Some(s("tempo")), Some(s("key"))]);
        assert_eq!(ids(true), [Some(s("key"))]); // every track is at the view's BPM
    }

    #[test]
    fn colour_and_genre() {
        let rest = || some(40, coloured("Blue", "House"));
        let f = said(&[some(4, coloured("Red", "Hard Techno")), some(2, coloured("Red", "Acid")), some(2, coloured("Red", "Trance")),
                       some(2, coloured("Red", "Psy")), rest()], false);
        // second place is a tie: the first by name. Blue is all House: 100% is just 1.25 × its 80% of every track
        assert_eq!(f[0], ("colour".into(), "Most of your Red tracks (6 of 10) are Hard Techno or Acid.".into(), "colour:red topgenre:\"Hard Techno\",\"Acid\"".into(), 6));
        assert_eq!((f.len(), f[1].2.as_str(), f[1].3), (2, "colour:blue topgenre:\"House\"", 40));
        let blue_too_common = said(&[rest(), some(9, coloured("Red", "Techno"))], false); // House 82% of all; Red too few
        assert_eq!(blue_too_common, vec![]);
        let under = said(&[some(3, coloured("Red", "A")), some(2, coloured("Red", "B")), some(2, coloured("Red", "C")), some(2, coloured("Red", "D")),
                           some(1, coloured("Red", "E"))], false);
        assert_eq!(under, vec![]); // 50%
        // the same genres all over: says nothing about the colour
        assert_eq!(said(&[some(10, coloured("Red", "House")), some(10, coloured("Green", "House")), some(10, coloured("", "House"))], false), vec![]);
        let odd = said(&[some(10, coloured("Red", "12\" mix")), some(40, coloured("", "House"))], false);
        assert_eq!(odd, vec![]); // no filter can name it
    }

    #[test]
    fn no_cues() {
        let with = |n| Track { cues: n, ..Default::default() };
        assert_eq!(said(&[some(5, with(0)), some(5, with(3))], true),
                   vec![("cues".into(), "5 tracks have no cue points yet.".into(), "cues:none".into(), 5)]);
        assert_eq!(said(&[some(4, with(0)), some(5, with(3))], true), vec![]);
        assert_eq!(said(&[some(50, with(0))], false), vec![]); // the DJ app's library can't be read
    }

    #[test]
    fn other_colours() {
        let d = Track { differs: true, ..Default::default() };
        assert_eq!(said(&[some(1, d.clone())], false)[0].1, "1 track sounds like a different colour from the one you gave it.");
        assert_eq!(said(&[some(7, d)], false), vec![("differs".into(), "7 tracks sound like a different colour from the one you gave them.".into(),
                                                      "colour:differs".into(), 7)]);
    }

    #[test]
    fn key_gaps() {
        let f = said(&[some(10, keyed("12A")), some(2, keyed("1A")), some(11, keyed("2A")), some(3, keyed("1B"))], false);
        assert_eq!(f, vec![("key".into(), "You have 2 tracks in 1A, the key between 12A (10 tracks) and 2A (11).".into(), "key:1A~".into(), 26)]);
        assert_eq!(said(&[some(10, keyed("4B")), some(10, keyed("6B"))], false)[0].1, "You have no tracks in 5B, the key between 4B (10 tracks) and 6B (10).");
        assert_eq!(said(&[some(10, keyed("12A")), some(3, keyed("1A")), some(11, keyed("2A"))], false), vec![]);
        assert_eq!(said(&[some(9, keyed("12A")), some(2, keyed("1A")), some(11, keyed("2A"))], false), vec![]);
    }
}
