//! The pure parts of tempo.py (docs/RUST.md stage 11a): `shifted_colour`, `compare_rows` on the rows Python joined,
//! `report` and `report_text`. Numbers follow Python and numpy: `round()` to even on the exact value, `np.mean`'s
//! pairwise sum, `np.median`, `collections.Counter.most_common` (by count, ties in first-seen order), `sorted`
//! (stable), `str.format`'s `:g`, `:+.Nf`, widths in code points.

pub const COLOR_NAMES: [&str; 7] = ["Red", "Orange", "Yellow", "Green", "Blue", "Violet", "Magenta"];

/// Python's `round(x, ndigits)`: the nearest decimal to the exact value (ties to even), read back.
pub fn py_round(x: f64, ndigits: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    format!("{x:.ndigits$}").parse().expect("a formatted float reads back")
}

/// numpy's pairwise sum of a float64 array (`np.add.reduce`, as `np.mean` uses).
pub fn pairwise_sum(a: &[f64]) -> f64 {
    let n = a.len();
    if n < 8 {
        return a.iter().fold(-0.0, |r, v| r + v);
    }
    if n > 128 {
        let mut n2 = n / 2;
        n2 -= n2 % 8;
        return pairwise_sum(&a[..n2]) + pairwise_sum(&a[n2..]);
    }
    let mut r = [a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]];
    let mut i = 8;
    while i < n - n % 8 {
        for j in 0..8 {
            r[j] += a[i + j];
        }
        i += 8;
    }
    let mut res = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
    while i < n {
        res += a[i];
        i += 1;
    }
    res
}

/// `float(np.mean(a))` of a non-empty list.
pub fn np_mean(a: &[f64]) -> f64 {
    pairwise_sum(a) / a.len() as f64
}

/// `float(np.median(a))` of a non-empty list without NaN.
pub fn np_median(a: &[f64]) -> f64 {
    let mut s = a.to_vec();
    s.sort_by(|x, y| x.partial_cmp(y).expect("no NaN"));
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { np_mean(&s[n / 2 - 1..n / 2 + 1]) }
}

/// `_colour_index`: 1..7 for a colour name.
pub fn colour_index(name: Option<&str>) -> Option<i64> {
    name.and_then(|n| COLOR_NAMES.iter().position(|c| *c == n)).map(|i| i as i64 + 1)
}

/// `shifted_colour`: your colour moved by the model's shift, kept on the scale. Err on NaN (Python's round raises).
pub fn shifted_colour(yours: Option<i64>, view: Option<f64>, native: Option<f64>) -> Result<Option<i64>, String> {
    let (Some(y), Some(v), Some(n)) = (yours, view, native) else { return Ok(None) };
    let x = y as f64 + (v - n);
    if !x.is_finite() {
        return Err(format!("cannot convert float {} to integer", if x.is_nan() { "NaN" } else { "infinity" }));
    }
    Ok(Some((x.round_ties_even() as i64).clamp(1, COLOR_NAMES.len() as i64)))
}

/// Fewer tracks than this get no `stretch_line`: it would fit their own shifts and cancel them.
pub const LINE_TRACKS: usize = 30;

/// The line (base, slope) through a view's colour shifts by native position, from (view, native) positions: what the
/// stretch does to every track (the model keeps only 65-70 % of the colour scale on stretched audio, so reds come out
/// prettier and magentas harder). None for too few tracks.
pub fn stretch_line(positions: &[(f64, f64)]) -> Option<(f64, f64)> {
    if positions.len() < LINE_TRACKS {
        return None;
    }
    let native: Vec<f64> = positions.iter().map(|p| p.1).collect();
    let shift: Vec<f64> = positions.iter().map(|p| p.0 - p.1).collect();
    let (mn, ms) = (np_mean(&native), np_mean(&shift));
    let var: f64 = native.iter().map(|n| (n - mn).powi(2)).sum();
    let cov: f64 = native.iter().zip(&shift).map(|(n, s)| (n - mn) * (s - ms)).sum();
    let slope = if var > 1e-9 { cov / var } else { 0.0 };
    Some((ms - slope * mn, slope))
}

/// A view position without what the stretch does to every track there (`stretch_line`), kept on the scale.
pub fn straightened(view: f64, native: f64, (base, slope): (f64, f64)) -> f64 {
    (view - (base + slope * native)).clamp(1.0, COLOR_NAMES.len() as f64)
}

/// One view row joined with its native row, as `compare_rows` reads them (genres_multi = `multi_genre` of the row,
/// None when its genre is empty).
#[derive(Clone, Debug)]
pub struct Joined {
    pub path: String,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub filename: Option<String>,
    pub source_bpm: Option<f64>,
    pub genre: Option<String>,
    pub genres_multi: Option<String>,
    pub color_position: Option<f64>,
    pub native_color_position: Option<f64>,
    pub hype: Option<i64>,
    pub native_genre: Option<String>,
    pub native_genres_multi: Option<String>,
    pub traktor_color: Option<String>,
    pub native_hype: Option<i64>,
    /// its colour is held (collection.held("colour")): a view leaves it as it is
    pub colour_held: bool,
}

/// A `compare_rows` dict.
#[derive(Clone, Debug, PartialEq)]
pub struct Compared {
    pub path: String,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub filename: Option<String>,
    pub source_bpm: Option<i64>,
    pub tempo_change_pct: Option<f64>,
    pub native_genres: Option<String>,
    pub genres: Option<String>,
    pub native_genre: Option<String>,
    pub genre: Option<String>,
    pub your_colour: Option<String>,
    pub colour_shift: Option<f64>,
    pub colour_at_bpm: Option<String>,
    pub colour_held: bool,
    pub native_hype: Option<i64>,
    pub hype: Option<i64>,
}

fn truthy(s: &Option<String>) -> bool {
    s.as_deref().is_some_and(|s| !s.is_empty())
}

/// analysis.round_bpm: halves up, None for None and 0.
pub fn round_bpm(bpm: Option<f64>) -> Option<i64> {
    bpm.filter(|b| *b != 0.0).map(|b| (b + 0.5).floor() as i64)
}

pub fn compare(bpm: f64, rows: &[Joined]) -> Result<Vec<Compared>, String> {
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let yours = colour_index(r.traktor_color.as_deref());
        let shift = match (r.color_position, r.native_color_position) {
            (Some(a), Some(b)) => Some(a - b),
            _ => None,
        };
        // a held colour stays yours, as in the view loaded and the Tracks tab; the shift is still what it sounds like
        let at = if r.colour_held { yours.filter(|_| shift.is_some()) } else {
            shifted_colour(yours, r.color_position, r.native_color_position)?
        };
        out.push(Compared {
            path: r.path.clone(),
            artist: r.artist.clone(),
            title: r.title.clone(),
            filename: r.filename.clone(),
            source_bpm: round_bpm(r.source_bpm),
            tempo_change_pct: r.source_bpm.filter(|s| *s != 0.0).map(|s| py_round(100.0 * (bpm / s - 1.0), 1)),
            native_genres: if truthy(&r.native_genre) { r.native_genres_multi.clone() } else { None },
            genres: if truthy(&r.genre) { r.genres_multi.clone() } else { None },
            native_genre: r.native_genre.clone(),
            genre: r.genre.clone(),
            your_colour: r.traktor_color.clone(),
            colour_shift: shift.map(|s| py_round(s, 2)),
            colour_at_bpm: at.map(|a| COLOR_NAMES[a as usize - 1].to_string()),
            colour_held: r.colour_held,
            native_hype: r.native_hype,
            hype: r.hype,
        });
    }
    Ok(out)
}

/// `Counter(keys).most_common()`: by count, ties in first-seen order.
pub fn most_common<K: PartialEq + Clone>(keys: impl IntoIterator<Item = K>) -> Vec<(K, i64)> {
    let mut c = counter(keys);
    c.sort_by(|a, b| b.1.cmp(&a.1)); // stable
    c
}

/// `dict(Counter(keys))`: first-seen order.
pub fn counter<K: PartialEq + Clone>(keys: impl IntoIterator<Item = K>) -> Vec<(K, i64)> {
    let mut c: Vec<(K, i64)> = Vec::new();
    for k in keys {
        match c.iter_mut().find(|e| e.0 == k) {
            Some(e) => e.1 += 1,
            None => c.push((k, 1)),
        }
    }
    c
}

#[derive(Clone, Debug, PartialEq)]
pub struct Brief {
    pub track: String,
    pub bpm: Option<i64>,
    pub genres: String,
    pub colour: Option<String>,
    pub hype: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ByColour {
    pub name: String,
    pub tracks: i64,
    pub mean_shift: f64,
    pub now: Vec<(String, i64)>,
}

/// `report`'s dict but "bpm" (Python puts back the value it was given).
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub tracks: i64,
    pub min_pct: f64,
    pub median_pct: f64,
    pub max_pct: f64,
    pub genres_native: Vec<(String, i64)>,
    pub genres_at_bpm: Vec<(String, i64)>,
    pub genre_changed: i64,
    pub genre_flips: Vec<(String, String, i64)>,
    pub colour_mean_shift: Option<f64>,
    pub colour_changed: i64,
    pub colours_coloured_tracks: i64,
    pub colours_native: Vec<(String, i64)>,
    pub colours_at_bpm: Vec<(String, i64)>,
    pub by_your_colour: Vec<ByColour>,
    pub hardest_turns: Vec<Brief>,
    pub prettiest_turns: Vec<Brief>,
    pub most_hype: Vec<Brief>,
    pub hype_risers: Vec<Brief>,
}

fn or_dash(s: &Option<String>) -> &str {
    match s.as_deref() {
        Some(s) if !s.is_empty() => s,
        _ => "-",
    }
}

fn hype_str(h: Option<i64>) -> String {
    match h {
        Some(h) if h != 0 => h.to_string(),
        _ => "-".into(),
    }
}

fn brief(r: &Compared) -> Brief {
    let name = if truthy(&r.title) { r.title.as_deref() } else { r.filename.as_deref() };
    let track = format!("{} - {}", r.artist.as_deref().unwrap_or(""), name.unwrap_or(""));
    Brief {
        track: track.trim_matches([' ', '-']).to_string(),
        bpm: r.source_bpm,
        genres: format!("{} → {}", or_dash(&r.native_genres), or_dash(&r.genres)),
        colour: r.colour_shift.map(|s| format!("{} → {} ({s:+.2})", or_dash(&r.your_colour), or_dash(&r.colour_at_bpm))),
        hype: format!("{} → {}", hype_str(r.native_hype), hype_str(r.hype)),
    }
}

fn or_none(s: &Option<String>) -> String {
    if truthy(s) { s.clone().unwrap() } else { "(none)".into() }
}

/// `report` of `compare_rows`: None when there are no rows (Python raises), Err when no row has a tempo change
/// (Python's `min` raises).
pub fn report(rows: &[Compared], limit: usize) -> Result<Option<Report>, String> {
    if rows.is_empty() {
        return Ok(None);
    }
    let flips = most_common(rows.iter().filter(|r| r.native_genre != r.genre).map(|r| (or_none(&r.native_genre), or_none(&r.genre))));
    let shifts: Vec<&Compared> = rows.iter().filter(|r| r.colour_shift.is_some()).collect();
    let coloured: Vec<&Compared> = rows.iter().filter(|r| truthy(&r.your_colour) && truthy(&r.colour_at_bpm)).collect();
    let pct: Vec<f64> = rows.iter().filter_map(|r| r.tempo_change_pct).collect();
    if pct.is_empty() {
        return Err("min() iterable argument is empty".into());
    }
    let mut by = Vec::new();
    for name in COLOR_NAMES {
        let s: Vec<f64> = shifts.iter().filter(|r| r.your_colour.as_deref() == Some(name)).map(|r| r.colour_shift.unwrap()).collect();
        if !s.is_empty() {
            by.push(ByColour {
                name: name.into(),
                tracks: s.len() as i64,
                mean_shift: py_round(np_mean(&s), 2),
                now: most_common(coloured.iter().filter(|r| r.your_colour.as_deref() == Some(name)).map(|r| r.colour_at_bpm.clone().unwrap())),
            });
        }
    }
    let top = |mut v: Vec<&Compared>, key: &dyn Fn(&Compared) -> f64| -> Vec<Brief> {
        v.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal));
        v.into_iter().take(limit).map(brief).collect()
    };
    // fixed bars, so a list can be empty: a track that moves the other way (or not at all) isn't there to fill it, and
    // one whose hype isn't known at both tempos hasn't risen; a held colour doesn't turn
    let turned = |harder: bool| -> Vec<&Compared> {
        shifts.iter().copied().filter(|r| !r.colour_held && r.colour_shift.is_some_and(|s| if harder { s < 0.0 } else { s > 0.0 })).collect()
    };
    let rise = |r: &Compared| r.hype.unwrap_or(0) - r.native_hype.unwrap_or(0);
    let hyped: Vec<&Compared> = rows.iter().filter(|r| r.hype.is_some()).collect();
    let risen: Vec<&Compared> = hyped.iter().copied().filter(|r| r.native_hype.is_some() && rise(r) > 0).collect();
    let min = pct.iter().copied().fold(f64::INFINITY, |a, b| if b < a { b } else { a });
    let max = pct.iter().copied().fold(f64::NEG_INFINITY, |a, b| if b > a { b } else { a });
    let shift_vals: Vec<f64> = shifts.iter().map(|r| r.colour_shift.unwrap()).collect();
    Ok(Some(Report {
        tracks: rows.len() as i64,
        min_pct: min,
        median_pct: np_median(&pct),
        max_pct: max,
        genres_native: most_common(rows.iter().map(|r| or_none(&r.native_genre))),
        genres_at_bpm: most_common(rows.iter().map(|r| or_none(&r.genre))),
        genre_changed: flips.iter().map(|f| f.1).sum(),
        genre_flips: flips.into_iter().take(limit).map(|((a, b), n)| (a, b, n)).collect(),
        colour_mean_shift: if shifts.is_empty() { None } else { Some(py_round(np_mean(&shift_vals), 2)) },
        colour_changed: coloured.iter().filter(|r| r.your_colour != r.colour_at_bpm).count() as i64,
        colours_coloured_tracks: coloured.len() as i64,
        colours_native: counter(coloured.iter().map(|r| r.your_colour.clone().unwrap())),
        colours_at_bpm: counter(coloured.iter().map(|r| r.colour_at_bpm.clone().unwrap())),
        by_your_colour: by,
        hardest_turns: top(turned(true), &|r| r.colour_shift.unwrap()),
        prettiest_turns: top(turned(false), &|r| -r.colour_shift.unwrap()),
        most_hype: top(hyped, &|r| -(r.hype.unwrap_or(0) as f64)),
        hype_risers: top(risen, &|r| -(rise(r) as f64)),
    }))
}

/// Python's `format(x, "g")`.
pub fn fmt_g(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let e = format!("{x:.5e}");
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let strip = |s: &str| -> String {
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() }
    };
    if (-4..6).contains(&exp) {
        let p = (5 - exp) as usize;
        strip(&format!("{x:.p$}"))
    } else {
        format!("{}e{}{:02}", strip(mant), if exp < 0 { '-' } else { '+' }, exp.abs())
    }
}

/// Python's `s[:n]` then `format(s, f"{w}s")` (left-aligned, code points).
fn pad(s: &str, cut: Option<usize>, w: usize) -> String {
    let s: String = match cut { Some(n) => s.chars().take(n).collect(), None => s.to_string() };
    let n = s.chars().count();
    if n >= w { s } else { s + &" ".repeat(w - n) }
}

pub fn report_text(bpm: f64, d: &Report) -> String {
    let counts = |c: &[(String, i64)], order: Option<&[&str]>| -> String {
        let pick: Vec<String> = match order {
            Some(o) => o.iter().filter_map(|k| c.iter().find(|e| e.0 == *k).filter(|e| e.1 != 0).map(|e| format!("{} {}", e.0, e.1))).collect(),
            None => c.iter().filter(|e| e.1 != 0).map(|e| format!("{} {}", e.0, e.1)).collect(),
        };
        pick.join(", ")
    };
    let g = fmt_g(bpm);
    let mut lines = vec![
        format!("Your catalogue at {g} BPM (key lock): {} tracks, tempo change {:+.0}% to {:+.0}% (median {:+.0}%)",
                d.tracks, d.min_pct, d.max_pct, d.median_pct),
        String::new(),
        "Top genre".into(),
        format!("  normally: {}", counts(&d.genres_native, None)),
        format!("  at {g}:   {}", counts(&d.genres_at_bpm, None)),
        format!("  {} of {} tracks change top genre. Most common changes:", d.genre_changed, d.tracks),
    ];
    for (a, b, n) in &d.genre_flips {
        lines.push(format!("    {n:4}  {a} → {b}"));
    }
    if let Some(m) = d.colour_mean_shift {
        lines.push(String::new());
        lines.push("Colour (your colour, moved by the track's shift next to the rest of your collection's; - = harder, + = prettier)".into());
        lines.push(format!("  average shift {m:+.2} colours; {} of {} coloured tracks land on another colour",
                           d.colour_changed, d.colours_coloured_tracks));
        lines.push(format!("  normally: {}", counts(&d.colours_native, Some(&COLOR_NAMES))));
        lines.push(format!("  at {g}:   {}", counts(&d.colours_at_bpm, Some(&COLOR_NAMES))));
        for c in &d.by_your_colour {
            let now: Vec<String> = c.now.iter().map(|(k, v)| format!("{k} {v}")).collect();
            lines.push(format!("    {} ({:3})  shift {:+.2}  → {}", pad(&c.name, None, 8), c.tracks, c.mean_shift, now.join(", ")));
        }
    }
    let titles = [(&d.hardest_turns, "Turn hardest".to_string()), (&d.prettiest_turns, "Turn prettiest".into()),
                  (&d.most_hype, format!("Most hype at {g}")), (&d.hype_risers, "Biggest hype risers".into())];
    for (list, title) in titles {
        lines.push(String::new());
        lines.push(title);
        if list.is_empty() {
            lines.push("  none".into());
        }
        for r in list.iter() {
            let bpm = match r.bpm { Some(b) if b != 0 => format!("{b:>6}"), _ => " ".repeat(6) };
            lines.push(format!("  {} {bpm}  {} hype {} {}", pad(&r.track, Some(46), 46),
                               pad(r.colour.as_deref().unwrap_or(""), None, 28), pad(&r.hype, None, 7), r.genres));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_and_rounding_like_python() {
        assert_eq!(fmt_g(145.0), "145");
        assert_eq!(fmt_g(145.5), "145.5");
        assert_eq!(fmt_g(1234567.0), "1.23457e+06");
        assert_eq!(fmt_g(0.0001), "0.0001");
        assert_eq!(fmt_g(0.00001), "1e-05");
        assert_eq!(format!("{:+.0}", 0.5), "+0");
        assert_eq!(format!("{:+.0}", 2.5), "+2");
        assert_eq!(format!("{:+.0}", -0.4), "-0");
        assert_eq!(py_round(0.125, 2), 0.12);
        assert_eq!(py_round(2.675, 2), 2.67);
    }

    /// The whole collection pulled to the middle moves nothing; a track that moves more than the rest still does.
    #[test]
    fn the_stretchs_own_shift_is_taken_out() {
        let mut p: Vec<(f64, f64)> = (0..61).map(|i| 1.5 + i as f64 / 12.0).map(|n| (n - 0.35 * n + 1.11, n)).collect();
        let l = stretch_line(&p).unwrap();
        assert!((l.0 - 1.11).abs() < 1e-9 && (l.1 + 0.35).abs() < 1e-9, "{l:?}");
        assert!(p.iter().all(|(v, n)| (straightened(*v, *n, l) - n).abs() < 1e-9));
        p[30].0 -= 2.0; // the Green in the middle turns two colours harder
        let l = stretch_line(&p).unwrap();
        let shift = |i: usize| straightened(p[i].0, p[i].1, l) - p[i].1;
        assert!((-2.0..-1.9).contains(&shift(30)) && shift(0).abs() < 0.05 && shift(60).abs() < 0.05, "{l:?}");
        assert_eq!((straightened(1.0, 1.2, (0.69, 0.0)), straightened(7.0, 6.9, (-1.0, 0.0))), (1.0, 7.0)); // on the scale
        assert_eq!(stretch_line(&p[..LINE_TRACKS - 1]), None);
        assert_eq!(stretch_line(&vec![(3.0, 4.0); LINE_TRACKS]), Some((-1.0, 0.0))); // one native position: no slope to fit
    }

    #[test]
    fn shifted() {
        assert_eq!(shifted_colour(Some(3), Some(1.5), Some(1.0)).unwrap(), Some(4)); // 3.5 → 4 (even)
        assert_eq!(shifted_colour(Some(3), Some(0.5), Some(1.0)).unwrap(), Some(2)); // 2.5 → 2
        assert_eq!(shifted_colour(Some(7), Some(9.0), Some(1.0)).unwrap(), Some(7));
        assert_eq!(shifted_colour(Some(1), Some(-9.0), Some(1.0)).unwrap(), Some(1));
        assert_eq!(shifted_colour(None, Some(1.0), Some(1.0)).unwrap(), None);
        assert!(shifted_colour(Some(1), Some(f64::NAN), Some(1.0)).is_err());
    }
}

// ---------------------------------------------------------------------------------------------------------------
// build_view / unload: the passes over the COLLECTION's ENTRYs (stage 11b). Python keeps the view DB, the
// SystemExits, the stats dict and the Smartlist folder (on traktor's own Rust helpers).
// ---------------------------------------------------------------------------------------------------------------

use crate::py;
use crate::traktor::{self as tk, Attrs, Error, Result as TkResult, attrs, get, search_tag};
use crate::write as w;
use std::collections::{HashMap, HashSet};

/// One row of the view, as `build_view`'s fix_entry reads it (genres_multi = `multi_genre`, None without a genre).
pub struct ViewEntry {
    pub path: String,
    pub genres_multi: Option<String>,
    pub color_position: Option<f64>,
    pub native_color_position: Option<f64>,
    pub hype: Option<i64>,
}

/// (field, before, after): `remembered`'s `[your value, view value]`.
pub type Change = (String, Option<String>, Option<String>);

pub struct BuildPass {
    pub text: String,
    /// in fix_entry's order; a key seen twice is in twice (Python's dict keeps the first place, the last value)
    pub remembered: Vec<(String, Vec<Change>)>,
    /// tracks_in_view, genres_set, colours_moved, colours_same, hype_set, genre_held, colour_held,
    /// old_hype_out_of_comment2, not_stamped_file_tags_changed
    pub counts: [i64; 9],
    pub examples: Vec<String>,
    /// genres_seen (a set in Python: only its members count)
    pub genres_seen: Vec<String>,
}

/// `_loc_key(entry)`: None without a LOCATION.
fn loc_key(entry: &str) -> Option<(String, Vec<String>)> {
    let (s, e) = search_tag(entry, "LOCATION", 0)?;
    let a = attrs(&entry[s..e]);
    let g = |k| get(&a, k).unwrap_or("");
    Some((format!("{}|{}|{}", g("VOLUME"), g("DIR"), g("FILE")), tk::location_paths(&a)))
}

/// `_info(entry)`.
fn info(entry: &str) -> Attrs {
    search_tag(entry, "INFO", 0).map(|(s, e)| attrs(&entry[s..e])).unwrap_or_default()
}

fn cur_get(a: &Attrs, k: &str) -> Option<String> {
    get(a, k).map(str::to_string)
}

/// `_set_or_drop(entry, name, value)`: an empty value is set, None drops it.
fn set_or_drop(entry: &str, name: &str, value: Option<&str>) -> TkResult<String> {
    match value {
        Some(v) => Ok(w::set_info_attr(entry, name, v)?.0),
        None => Ok(w::drop_info_attr(entry, name)),
    }
}

/// `COLOR_NAMES[int(v) - 1]` for a digit string (Python's negative index); None out of range.
fn colour_name(v: &str) -> Option<&'static str> {
    let k = py::int(v)? - 1;
    let k = if k < 0 { k + COLOR_NAMES.len() as i128 } else { k };
    COLOR_NAMES.get(usize::try_from(k).ok()?).copied()
}

fn first_name(paths: &[String]) -> TkResult<&str> {
    paths.first().map(|p| w::path_name(p)).ok_or_else(|| Error::Unsupported("entry without paths".into()))
}

fn has(ch: &[Change], f: &str) -> bool {
    ch.iter().any(|c| c.0 == f)
}

/// `build_view`'s pass: the entries with the view's genre, colour and hype (the text must have a COLLECTION).
pub fn build_view_pass(t: &str, view: &HashMap<String, ViewEntry>, genre_held: &HashSet<String>,
                       colour_held: &HashSet<String>) -> TkResult<BuildPass> {
    let mut c = [0i64; 9];
    let (mut remembered, mut examples, mut seen) = (vec![], vec![], vec![]);
    let text = w::each_entry(t, |entry| {
        let Some((key, paths)) = loc_key(entry) else { return Ok(entry.to_string()) };
        let Some(r) = paths.iter().find_map(|p| view.get(p)) else { return Ok(entry.to_string()) };
        c[0] += 1;
        let cur = info(entry);
        let mut entry = entry.to_string();
        let mut want: Vec<(&str, String)> = vec![];
        if genre_held.contains(&r.path) {
            c[5] += 1;
            for g in get(&cur, "GENRE").unwrap_or("").split(';') {
                let g = py::strip(g);
                if !g.is_empty() {
                    seen.push(g.to_string());
                }
            }
        } else if let Some(g) = &r.genres_multi {
            seen.extend(g.split(';').map(|x| py::strip(x).to_string()));
            want.push(("GENRE", g.clone()));
        }
        let col = get(&cur, "COLOR").unwrap_or("");
        let yours = if py::isdigit(col) { py::int(col).filter(|i| (1..=7).contains(i)).map(|i| i as i64) } else { None };
        let at = shifted_colour(yours, r.color_position, r.native_color_position).map_err(Error::Unsupported)?;
        if colour_held.contains(&r.path) {
            c[6] += 1;
        } else if let Some(at) = at {
            want.push(("COLOR", at.to_string()));
            c[if Some(at) != yours { 2 } else { 3 }] += 1;
        }
        if let Some(h) = r.hype {
            want.push(("COMMENT", crate::text::with_hype(get(&cur, "COMMENT"), Some(h))));
        }
        if let Some(old2) = get(&cur, "RATING").filter(|o| !o.is_empty() && crate::text::hype_at(o).is_some()) {
            let v = crate::text::with_hype(Some(old2), None);
            entry = set_or_drop(&entry, "RATING", Some(v.as_str()).filter(|v| !v.is_empty()))?;
            c[7] += 1;
        }
        let mut changed: Vec<Change> = vec![];
        for (field, value) in want {
            let before = cur_get(&cur, field);
            if before.as_deref() != Some(value.as_str()) {
                entry = set_or_drop(&entry, field, Some(&value))?;
                changed.push((field.to_string(), before, Some(value)));
            }
        }
        if !changed.is_empty() {
            let before = tk::entry_stamp(&entry);
            let (e, how) = w::stamp_if_unchanged(&entry, &paths)?;
            entry = e;
            if how == "stamped" {
                changed.push(("MODIFIED".into(), before, tk::entry_stamp(&entry)));
            } else if how == "tags_changed" {
                c[8] += 1;
            }
            c[1] += has(&changed, "GENRE") as i64;
            c[4] += has(&changed, "COMMENT") as i64;
            if examples.len() < 12 && (has(&changed, "GENRE") || has(&changed, "COLOR")) {
                let mut bits = vec![];
                for f in ["GENRE", "COLOR"] {
                    let Some((_, a, b)) = changed.iter().find(|x| x.0 == f) else { continue };
                    let (a, b) = (a.as_deref().unwrap_or(""), b.as_deref().unwrap_or(""));
                    let (a, b) = if f == "COLOR" {
                        let n = |v: &str| colour_name(v).ok_or_else(|| Error::Unsupported("colour index".into()));
                        (n(a)?, n(b)?)
                    } else {
                        (a, b)
                    };
                    bits.push(format!("{} → {b}", if a.is_empty() { "(empty)" } else { a }));
                }
                examples.push(format!("{}: {}", first_name(&paths)?, bits.join("; ")));
            }
            remembered.push((key, changed));
        }
        Ok(entry)
    })?
    .ok_or_else(|| Error::Unsupported("no COLLECTION".into()))?;
    Ok(BuildPass { text, remembered, counts: c, examples, genres_seen: seen })
}

/// How `unload`'s messages show a value: a colour number by name (`isdecimal()` and 1-7 only: docs/notes/bugs.md), else the value or "(empty)".
fn show(field: &str, v: Option<&str>) -> String {
    match v {
        Some(v) if field == "COLOR" && !v.is_empty() && v.chars().all(|c| py::decimal(c).is_some())
            && py::int(v).is_some_and(|i| (1..=COLOR_NAMES.len() as i128).contains(&i)) => colour_name(v).unwrap().into(),
        Some(v) if !v.is_empty() => v.into(),
        _ => "(empty)".into(),
    }
}

pub struct UnloadPass {
    pub text: String,
    pub restored: i64,
    pub kept_your_changes: i64,
    pub kept: Vec<String>,
}

/// `unload`'s pass: your values back where the view's are still there (the text must have a COLLECTION).
pub fn unload_pass(t: &str, tracks: &HashMap<String, Vec<Change>>) -> TkResult<UnloadPass> {
    let (mut restored, mut n_kept, mut kept) = (0, 0, vec![]);
    let text = w::each_entry(t, |entry| {
        let Some((key, paths)) = loc_key(entry) else { return Ok(entry.to_string()) };
        let Some(fields) = tracks.get(&key) else { return Ok(entry.to_string()) };
        let cur = info(entry);
        let mut entry = entry.to_string();
        for (field, yours, view) in fields {
            if field == "MODIFIED" {
                if tk::entry_stamp(&entry) == *view {
                    entry = tk::set_entry_stamp(&entry, yours.as_deref())?;
                }
                continue;
            }
            let now = get(&cur, field);
            if now == view.as_deref() {
                entry = set_or_drop(&entry, field, yours.as_deref())?;
                restored += 1;
            } else if now != yours.as_deref() {
                n_kept += 1;
                if kept.len() < 30 {
                    kept.push(format!("{}: {} {} (view had {}, normally {})", first_name(&paths)?,
                                      field.to_lowercase(), show(field, now), show(field, view.as_deref()),
                                      show(field, yours.as_deref())));
                }
            }
        }
        Ok(entry)
    })?
    .ok_or_else(|| Error::Unsupported("no COLLECTION".into()))?;
    Ok(UnloadPass { text, restored, kept_your_changes: n_kept, kept })
}

pub struct RestampPass {
    pub text: String,
    /// entries whose MODIFIED now holds their file's mtime again
    pub stamped: i64,
    /// those entries, (file name, why): "file" (the file's time is later: a sync tool touched it), "traktor" (Traktor's
    /// date is later: Traktor changed the entry, the file untouched), "none" (the entry had no date)
    pub stamped_tracks: Vec<(String, &'static str)>,
    /// view tracks given the view's genre, colour or comment again: "name: field value" each
    pub view_back: Vec<String>,
    /// files whose title, artist, album or comment changed since Traktor read them: left alone (their names)
    pub tags_changed: Vec<String>,
}

/// Whether `now` is the view's value put back to yours: a comment counts when only its "Hype NN" differs (a re-read
/// gives the file's comment, without the view's hype).
fn put_back(field: &str, now: Option<&str>, yours: Option<&str>, view: Option<&str>) -> bool {
    if now == view {
        return false;
    }
    if field == "COMMENT" {
        let bare = |v: Option<&str>| py::strip(&crate::text::with_hype(v, None)).to_string();
        return bare(now) == bare(view);
    }
    now == yours
}

/// A file whose mtime moved (Syncthing touches every file it syncs) makes Traktor re-read its tags when a deck loads
/// it, so the file's genre and comment replace what the analyzer wrote. Every entry gets its file's mtime as MODIFIED
/// again where the tags still match (`stamp_if_unchanged`'s rule); with a view loaded (`view`: its tracks' changes, as
/// `unload_pass` takes them), a field Traktor already put back to yours gets the view's value again. A field you
/// changed in Traktor to anything else stays (docs/notes/tempo-lexicon-mixes.md).
pub fn restamp_pass(t: &str, view: &HashMap<String, Vec<Change>>) -> TkResult<RestampPass> {
    let (mut stamped, mut stamped_tracks, mut view_back, mut tags_changed) = (0, vec![], vec![], vec![]);
    let (mut i, mut count) = (0, crate::counter::Counter::new(t.matches("<LOCATION ").count(), "comparing your files' dates with Traktor's"));
    let text = w::each_entry(t, |entry| {
        count.at(i);
        i += 1;
        let Some((key, paths)) = loc_key(entry) else { return Ok(entry.to_string()) };
        let old = tk::entry_stamp(entry);
        let (mut entry, how) = w::stamp_if_unchanged(entry, &paths)?;
        match how {
            "stamped" => {
                stamped += 1;
                let why = match (&old, tk::entry_stamp(&entry)) {
                    (Some(o), Some(n)) if w::stamp_key(o)? > w::stamp_key(&n)? => "traktor",
                    (Some(_), _) => "file",
                    (None, _) => "none",
                };
                stamped_tracks.push((first_name(&paths)?.to_string(), why));
            }
            "tags_changed" => {
                tags_changed.push(first_name(&paths)?.to_string());
                return Ok(entry);
            }
            _ => {}
        }
        let Some(fields) = view.get(&key) else { return Ok(entry) };
        let cur = info(&entry);
        let mut bits = vec![];
        for (field, yours, v) in fields.iter().filter(|c| c.0 != "MODIFIED") {
            if put_back(field, get(&cur, field), yours.as_deref(), v.as_deref()) {
                entry = set_or_drop(&entry, field, v.as_deref())?;
                bits.push(format!("{} {}", field.to_lowercase(), show(field, v.as_deref())));
            }
        }
        if !bits.is_empty() {
            view_back.push(format!("{}: {}", first_name(&paths)?, bits.join(", ")));
        }
        Ok(entry)
    })?
    .ok_or_else(|| Error::Unsupported("no COLLECTION".into()))?;
    Ok(RestampPass { text, stamped, stamped_tracks, view_back, tags_changed })
}

#[cfg(test)]
mod tests_e2 {
    //! tests/test_tempo_lexicon_rs.py's report_negative_limit_shows_none and test_tempo_unload_colours.py
    //! (docs/RUST-tests.md, 15-7e2), Python's answers written in.
    use super::*;

    #[test]
    fn report_limit_zero_shows_none() {
        // the binary takes a negative --limit as 0 (native.rs tempo_report, webread.rs): Python's [:-2] showed some
        let rows: Vec<Joined> = (0..6).map(|i| Joined {
            path: format!("/m/{i}.mp3"), artist: Some("A".into()), title: Some(format!("T{i}")),
            filename: Some(format!("{i}.mp3")), source_bpm: Some(120.0 + i as f64),
            genre: Some(["House", "Techno"][i % 2].into()), genres_multi: None,
            color_position: Some(2.0 + i as f64 / 3.0), native_color_position: Some(2.5), hype: Some(3 + i as i64),
            native_genre: Some(["House", "Techno"][i % 2].into()), native_genres_multi: None,
            traktor_color: [Some("Red"), Some("Blue"), None][i % 3].map(String::from), native_hype: Some(3 + i as i64),
            colour_held: false,
        }).collect();
        let c = compare(145.0, &rows).unwrap();
        let r = report(&c, 0).unwrap().unwrap();
        assert!(r.genre_flips.is_empty() && r.hardest_turns.is_empty());
        assert_eq!(r.tracks, 6);
        assert_eq!(report(&c, 2).unwrap().unwrap().hardest_turns.len(), 2);
    }

    fn joined(title: &str, shift: Option<f64>, hype: Option<i64>, native_hype: Option<i64>) -> Joined {
        Joined { path: format!("/m/{title}.mp3"), artist: Some("A".into()), title: Some(title.into()), filename: None,
                 source_bpm: Some(130.0), genre: None, genres_multi: None, color_position: shift.map(|s| 4.0 + s),
                 native_color_position: shift.map(|_| 4.0), hype, native_genre: Some("House".into()),
                 native_genres_multi: Some("House".into()), traktor_color: Some("Green".into()), native_hype, colour_held: false }
    }

    /// A held colour doesn't move (as the view loaded and the Tracks tab show it); its shift is still what's heard.
    #[test]
    fn a_held_colour_stays_yours() {
        let moved = joined("moved", Some(-2.0), None, None);
        let held = Joined { colour_held: true, ..joined("held", Some(-2.0), None, None) };
        let unheard = Joined { colour_held: true, ..joined("unheard", None, None, None) };
        let c = compare(145.0, &[moved, held, unheard]).unwrap();
        let at: Vec<_> = c.iter().map(|r| r.colour_at_bpm.as_deref()).collect();
        assert_eq!(at, [Some(COLOR_NAMES[1]), Some("Green"), None]);
        assert_eq!(c[1].colour_shift, Some(-2.0));
        let r = report(&c, 25).unwrap().unwrap();
        assert_eq!((r.colour_changed, r.colours_coloured_tracks), (1, 2));
        // nor is it listed as turning either way ("Green → Green (-2.00)")
        assert_eq!(r.hardest_turns.iter().map(|b| b.track.as_str()).collect::<Vec<_>>(), ["A - moved"]);
        let up = Joined { colour_held: true, ..joined("held", Some(2.0), None, None) };
        assert!(report(&compare(145.0, &[up]).unwrap(), 25).unwrap().unwrap().prettiest_turns.is_empty());
    }

    /// The lists only hold tracks that moved their way (they were filled up to the limit with the rest), and a hype
    /// that isn't known isn't 0.
    #[test]
    fn lists_have_fixed_bars() {
        let rows = [joined("harder", Some(-0.5), Some(6), Some(4)), joined("same", Some(0.0), Some(5), Some(5)),
                    joined("prettier", Some(0.5), Some(2), Some(9)), joined("no view hype", None, None, Some(3)),
                    joined("no own hype", None, Some(9), None)];
        let r = report(&compare(145.0, &rows).unwrap(), 25).unwrap().unwrap();
        let names = |l: &[Brief]| l.iter().map(|b| b.track.trim_start_matches("A - ").to_string()).collect::<Vec<_>>();
        assert_eq!(names(&r.hardest_turns), ["harder"]);
        assert_eq!(names(&r.prettiest_turns), ["prettier"]);
        assert_eq!(names(&r.hype_risers), ["harder"]);
        assert_eq!(names(&r.most_hype), ["no own hype", "harder", "same", "prettier"]);
        assert_eq!(r.hardest_turns[0].genres, "House → -"); // was "House → None"
        let none = report(&compare(145.0, &rows[1..2]).unwrap(), 25).unwrap().unwrap();
        assert!(none.hardest_turns.is_empty() && none.prettiest_turns.is_empty() && none.hype_risers.is_empty());
        assert!(report_text(145.0, &none).contains("Biggest hype risers\n  none"));
    }

    const NML: &str = concat!(r#"<NML><COLLECTION ENTRIES="1"><ENTRY MODIFIED_DATE="2026/1/1" MODIFIED_TIME="5" TITLE="t">"#,
        r#"<LOCATION DIR="/:m/:" FILE="a.mp3" VOLUME=""></LOCATION><INFO COLOR="{c}" GENRE="Mine"></INFO></ENTRY>"#,
        "</COLLECTION></NML>");

    /// unload's "kept your change" names a colour only for 1-7: "0" was shown as Magenta and "8" raised IndexError
    /// (docs/notes/bugs.md).
    #[test]
    fn kept_colour_shown() {
        for (now, shown) in [("0", "0"), ("8", "8"), ("3", "Yellow"), ("", "(empty)")] {
            let tracks: HashMap<String, Vec<Change>> = [("|/:m/:|a.mp3".to_string(), vec![
                ("COLOR".to_string(), Some("7".to_string()), Some("6".to_string())),
                ("GENRE".to_string(), Some("Yours".to_string()), Some("Mine".to_string()))])].into_iter().collect();
            let p = unload_pass(&NML.replace("{c}", now), &tracks).unwrap();
            assert_eq!((p.restored, p.kept_your_changes), (1, 1), "{now}");
            assert_eq!(p.kept, [format!("a.mp3: color {shown} (view had Violet, normally Magenta)")]);
            assert!(p.text.contains(r#"GENRE="Yours""#) && p.text.contains(&format!(r#"COLOR="{now}""#)));
        }
    }

    /// Syncthing moved the file's mtime and Traktor re-read it on deck load (genre and comment back to the file's):
    /// restamp saves the file's mtime and gives the view's values back; a genre changed by hand to another stays.
    #[cfg(unix)]
    #[test]
    fn restamp_puts_the_view_back() {
        let d = std::env::temp_dir().join(format!("restamp-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.mp3"), b"").unwrap(); // no tags: nothing to disagree with
        let dir = format!("{}/:", d.to_str().unwrap().replace('/', "/:"));
        let stamp = tk::file_stamp(d.join("a.mp3").to_str().unwrap()).unwrap();
        let key = format!("|{dir}|a.mp3");
        let view: HashMap<String, Vec<Change>> = [(key, vec![
            ("GENRE".to_string(), Some("House".to_string()), Some("Trance".to_string())),
            ("COMMENT".to_string(), Some("Bought".to_string()), Some("Bought · Hype 06".to_string())),
            ("MODIFIED".to_string(), Some("2026/1/1 5".to_string()), Some("2026/1/2 5".to_string()))])].into_iter().collect();
        for (genre, back) in [("House", true), ("Hand picked", false)] {
            let t = format!(r#"<NML><COLLECTION ENTRIES="1"><ENTRY MODIFIED_DATE="2026/1/3" MODIFIED_TIME="7" TITLE="t"><LOCATION DIR="{dir}" FILE="a.mp3" VOLUME=""></LOCATION><INFO GENRE="{genre}" COMMENT="Bought"></INFO></ENTRY></COLLECTION></NML>"#);
            let p = restamp_pass(&t, &view).unwrap();
            assert_eq!(p.stamped, 1, "{genre}");
            assert_eq!(p.stamped_tracks, [("a.mp3".to_string(), "file")]); // the entry's 2026/1/3 is before the file
            assert!(p.tags_changed.is_empty());
            let (date, time) = stamp.split_once(' ').unwrap();
            assert!(p.text.contains(&format!(r#"MODIFIED_DATE="{date}" MODIFIED_TIME="{time}""#)), "{}", p.text);
            assert!(p.text.contains(r#"COMMENT="Bought · Hype 06""#), "{}", p.text);
            assert_eq!(p.text.contains(r#"GENRE="Trance""#), back, "{}", p.text);
            assert_eq!(p.view_back, [if back { "a.mp3: genre Trance, comment Bought · Hype 06" } else { "a.mp3: comment Bought · Hype 06" }]);
            let again = restamp_pass(&p.text, &view).unwrap(); // a second run finds nothing to do
            assert_eq!((again.stamped, again.view_back.len()), (0, 0));
        }
        // why each was stamped: Traktor's own later date (the file untouched), or no date at all
        for (stamp, why) in [(r#" MODIFIED_DATE="2099/1/1" MODIFIED_TIME="7""#, "traktor"), ("", "none")] {
            let t = format!(r#"<NML><COLLECTION ENTRIES="1"><ENTRY{stamp} TITLE="t"><LOCATION DIR="{dir}" FILE="a.mp3" VOLUME=""></LOCATION><INFO GENRE="House"></INFO></ENTRY></COLLECTION></NML>"#);
            let p = restamp_pass(&t, &HashMap::new()).unwrap();
            assert_eq!(p.stamped_tracks, [("a.mp3".to_string(), why)], "{}", p.text);
        }
        std::fs::remove_dir_all(&d).ok();
    }
}
