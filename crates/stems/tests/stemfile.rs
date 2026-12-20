//! Traktor's stem file (stems::stemfile) on made-up stems put straight into a cache: five AAC streams in NI's order,
//! each stating Traktor's 2112-sample lead-in; sample 0 of each is Traktor's time 0 of the track (the offset put
//! first, or left out); the mix is the track and the four stems add up to it within AAC's error; a 6-stem model's
//! guitar and piano are in Other; the `stem` atom and the tags (the track's, this app's encoder JSON); 48 kHz stays
//! 48 kHz; a stopped write leaves nothing; a file that's there is kept unless replaced.
use std::path::Path;
use stems::export::{Source, Track};
use stems::stemfile::{self, Options};
use stems::{Cache, Entry, Key, Stereo};

fn made_up(names: &[&str], frames: usize, rate: u32) -> Vec<Stereo> {
    let t = |i: usize| i as f64 / f64::from(rate);
    let tone = |f: f64, i: usize, ph: f64| (std::f64::consts::TAU * f * t(i) + ph).sin();
    let burst = |i: usize| {
        let x = t(i) * 2.0;
        (-(x - x.floor()) * 18.0).exp() * tone(60.0, i, 0.0)
    };
    names.iter().map(|n| {
        let ch = |c: usize| -> Vec<f32> {
            (0..frames).map(|i| {
                let ph = c as f64 * 0.3;
                (match *n {
                    "vocals" => if t(i) < 0.4 { 0.0 } else { 0.2 * tone(440.0, i, ph) * tone(3.0, i, 0.0) },
                    "bass" => 0.25 * tone(55.0, i, ph),
                    "drums" => 0.5 * burst(i) + 0.05 * tone(7000.0, i, ph),
                    "other" => 0.1 * tone(330.0, i, ph),
                    "guitar" => 0.08 * tone(196.0, i, ph),
                    _ => 0.06 * tone(523.0, i, ph),
                }) as f32
            }).collect()
        };
        [ch(0), ch(1)]
    }).collect()
}

struct Fixture {
    cache: Cache,
    entry: Entry,
    /// the track as the app decodes it, left and right
    track: [Vec<f32>; 2],
    /// each stem as stored, left and right
    stems: Vec<Stereo>,
}

fn fixture(dir: &Path, names: &[&str], frames: usize, rate: u32) -> Fixture {
    std::fs::create_dir_all(dir).unwrap();
    let mut stems = made_up(names, frames, rate);
    let mix: [Vec<f32>; 2] = std::array::from_fn(|c| (0..frames).map(|i| stems.iter().map(|s| f64::from(s[c][i])).sum::<f64>() as f32).collect());
    let path = dir.join(format!("track-{rate}-{}.flac", names.len()));
    let grid = |x: f32| ((f64::from(x) * 8_388_608.0).round() / 8_388_608.0) as f32;
    let (l, r): (Vec<f32>, Vec<f32>) = (mix[0].iter().map(|x| grid(*x)).collect(), mix[1].iter().map(|x| grid(*x)).collect());
    let mut e = audio::Encoder::create(&path, "flac", audio::Codec::Flac { bits: 24 }, rate).unwrap();
    e.push(&l, &r).unwrap();
    e.finish().unwrap();
    let d = audio::decode(&path).unwrap();
    let dl: Vec<f32> = d.stereo.chunks(2).map(|c| c[0]).collect();
    let dr: Vec<f32> = d.stereo.chunks(2).map(|c| c[1]).collect();
    stems::on_grid(&mut stems, [&dl, &dr]);
    let cache = Cache::new(dir.join("cache"));
    let key = Key { audio: cache.audio_id(&path).unwrap(), model: format!("test-{}", names.len()), model_sha: "x".into(), overlap: 2, add_up: true };
    let n: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    let entry = cache.put(&key, &n, &stems, rate, None).unwrap();
    Fixture { cache, entry, track: [dl, dr], stems }
}

fn track() -> Track {
    Track {
        artist: "Café Artist".into(),
        title: "Été (Extended Mix)".into(),
        tags: vec![("genre".into(), "Techno".into()), ("bpm".into(), "128".into())],
        ..Default::default()
    }
}

/// Every sample of stream `n` (0 the mix), as the app reads a stem file.
fn stream(path: &Path, n: usize) -> ([Vec<f32>; 2], u32) {
    let mut r = audio::Reader::open_nth(path, n).unwrap();
    let mut out = [vec![], vec![]];
    loop {
        let [l, rr] = r.read(1 << 16).unwrap();
        if l.is_empty() {
            break;
        }
        out[0].extend(l);
        out[1].extend(rr);
    }
    (out, r.rate())
}

/// `got` against `want` moved `lag` samples later, in dB RMS of the difference over want's RMS, both channels, over
/// the samples both have.
fn rel_db(got: &[Vec<f32>; 2], want: &[Vec<f32>; 2], lag: i64) -> f64 {
    let (mut e, mut p) = (0f64, 0f64);
    for c in 0..2 {
        for (i, w) in want[c].iter().enumerate() {
            let j = i as i64 + lag;
            if j < 0 || j as usize >= got[c].len() {
                continue;
            }
            let d = f64::from(got[c][j as usize]) - f64::from(*w);
            e += d * d;
            p += f64::from(*w) * f64::from(*w);
        }
    }
    10.0 * (e / p.max(1e-30)).log10()
}

/// The lag (within ±`w`) where `got` best matches `want`.
fn best_lag(got: &[Vec<f32>; 2], want: &[Vec<f32>; 2], w: i64) -> i64 {
    (-w..=w).min_by(|a, b| rel_db(got, want, *a).total_cmp(&rel_db(got, want, *b))).unwrap()
}

fn sum(stems: &[Stereo], idx: &[usize]) -> [Vec<f32>; 2] {
    std::array::from_fn(|c| (0..stems[0][c].len()).map(|i| idx.iter().map(|&k| f64::from(stems[k][c][i])).sum::<f64>() as f32).collect())
}

/// Each `elst` atom's media time (the lead-in it states).
fn edit_lists(path: &Path) -> Vec<u32> {
    let b = std::fs::read(path).unwrap();
    b.windows(4).enumerate().filter(|(_, w)| w == b"elst").map(|(i, _)| {
        // version 0: version/flags 4, count 4, then segment duration 4 and media time 4
        u32::from_be_bytes(b[i + 16..i + 20].try_into().unwrap())
    }).collect()
}

#[test]
fn a_stem_file_as_traktor_writes_one() {
    let tmp = std::env::temp_dir().join(format!("stemfile-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let f = fixture(&tmp.join("a"), &["vocals", "bass", "drums", "other"], 44_100 * 3, 44_100);
    let maker = stemfile::maker("2.1.0", "test-4", "best", "2026-12-19T12:00:00Z", Some("AAAA"), f.entry.samples, 44_100);
    let src = Source::Cache(&f.cache);
    for offset in [0i64, 2257, -1000] {
        let out = tmp.join(format!("Été {offset}.stem.mp4"));
        let o = Options { kbps: stemfile::KBPS, offset, maker: &maker, replace: false };
        let w = stemfile::write(&src, &f.entry, &track(), &o, &out, &|| false).unwrap();
        assert!(w.bytes > 0 && out.exists());
        assert_eq!(edit_lists(&out), vec![stemfile::PRIMING as u32; 5], "five streams, each stating Traktor's lead-in");
        assert_eq!(stemfile::stated_lead(&out), Some(stemfile::PRIMING as i64));
        let (mix, rate) = stream(&out, 0);
        assert_eq!(rate, 44_100);
        assert_eq!(best_lag(&mix, &f.track, 3000), offset, "sample 0 is Traktor's time 0 of the track");
        let m = rel_db(&mix, &f.track, offset);
        assert!(m < -35.0, "the mix is the track, within AAC's error: {m:.1} dB");
        // Drums, Bass, Other, Vocals: the model's order is vocals, bass, drums, other
        let mut four: Vec<[Vec<f32>; 2]> = vec![];
        for (k, idx) in [(1, 2usize), (2, 1), (3, 3), (4, 0)] {
            let (s, _) = stream(&out, k);
            let want = sum(&f.stems, &[idx]);
            let d = rel_db(&s, &want, offset);
            assert!(d < -25.0, "stream {k} is its stem: {d:.1} dB");
            four.push(s);
        }
        let n = four.iter().map(|s| s[0].len()).min().unwrap();
        let added: [Vec<f32>; 2] = std::array::from_fn(|c| (0..n).map(|i| four.iter().map(|s| s[c][i]).sum()).collect());
        let a = rel_db(&added, &f.track, offset);
        eprintln!("offset {offset}: mix {m:.1} dB, the four stems added up {a:.1} dB against the track");
        assert!(a < -30.0, "the four stems add up to the track: {a:.1} dB");
    }
    let out = tmp.join("Été 0.stem.mp4");
    let b = std::fs::read(&out).unwrap();
    assert_eq!(&b[8..12], b"M4A ", "NUO Stems' brand");
    let tkhd: Vec<usize> = b.windows(4).enumerate().filter(|(_, w)| w == b"tkhd").map(|(i, _)| i + 4).collect();
    assert_eq!(tkhd.len(), 5);
    assert!(tkhd.iter().all(|&o| b[o] == 0 && b[o + 34..o + 36] == [0, 0]), "no alternate group");
    assert_eq!(tkhd.iter().map(|&o| b[o + 3] & 1).collect::<Vec<_>>(), vec![1, 0, 0, 0, 0], "only the mix enabled");
    let atom = tags::mp4_udta_atom(&out, b"stem").unwrap().expect("a stem atom");
    assert_eq!(String::from_utf8(atom).unwrap(), stemfile::stem_atom());
    assert!(stemfile::stem_atom().contains(r#""compressor":{"attack":0.003000000026077032,"dry_wet":50,"enabled":false"#));
    let t = tags::TagFile::open(&out, false).unwrap().unwrap();
    assert_eq!(t.raw_first("\u{a9}too").unwrap().as_deref(), Some(maker.as_str()));
    assert_eq!(t.raw_first("\u{a9}nam").unwrap().as_deref(), Some("Été (Extended Mix)"));
    assert_eq!(t.raw_first("\u{a9}ART").unwrap().as_deref(), Some("Café Artist"));
    assert_eq!(t.raw_first("\u{a9}gen").unwrap().as_deref(), Some("Techno"));
    let j = store::pyjson::loads(&maker).unwrap();
    assert!(matches!(&j, store::pyjson::Json::Object(v) if v.iter().any(|(k, x)| k == "trackAnalyzerVersion" && *x == store::pyjson::Json::Str("2.1.0".into()))));

    // the atom replaced (longer), then removed: the audio still where the index says
    let (before, _) = stream(&out, 2);
    let longer = format!("{}{}", stemfile::stem_atom(), " ".repeat(500));
    tags::set_mp4_udta_atom(&out, b"stem", Some(longer.as_bytes())).unwrap();
    assert_eq!(tags::mp4_udta_atom(&out, b"stem").unwrap().unwrap(), longer.as_bytes());
    assert_eq!(stream(&out, 2).0, before);
    tags::set_mp4_udta_atom(&out, b"stem", None).unwrap();
    assert_eq!(tags::mp4_udta_atom(&out, b"stem").unwrap(), None);
    assert_eq!(stream(&out, 2).0, before);
    tags::set_mp4_udta_atom(&out, b"stem", Some(stemfile::stem_atom().as_bytes())).unwrap();
    assert_eq!(stream(&out, 2).0, before);
    assert_eq!(tags::TagFile::open(&out, false).unwrap().unwrap().raw_first("\u{a9}too").unwrap().as_deref(), Some(maker.as_str()));

    // there already: kept, unless replaced
    let o = Options { kbps: stemfile::KBPS, offset: 0, maker: &maker, replace: false };
    let before = std::fs::read(&out).unwrap();
    let e = stemfile::write(&src, &f.entry, &track(), &o, &out, &|| false).unwrap_err();
    assert!(e.contains("is there already"), "{e}");
    assert!(stemfile::is_ours(&out), "ours, by its encoder tag");
    assert_eq!(std::fs::read(&out).unwrap(), before);
    let o = Options { replace: true, ..o };
    stemfile::write(&src, &f.entry, &track(), &o, &out, &|| false).unwrap();

    // stopped: nothing under the final name, no part, no streams' folder
    let stop = tmp.join("stopped.stem.mp4");
    let e = stemfile::write(&src, &f.entry, &track(), &o, &stop, &|| true).unwrap_err();
    assert_eq!(e, stems::export::STOPPED);
    let left: Vec<_> = std::fs::read_dir(&tmp).unwrap().flatten().map(|d| d.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("stopped")).collect();
    assert!(left.is_empty(), "{left:?}");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn six_stems_at_48_khz() {
    let tmp = std::env::temp_dir().join(format!("stemfile-test6-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let names = ["bass", "drums", "other", "vocals", "guitar", "piano"];
    let f = fixture(&tmp.join("a"), &names, 48_000 * 2, 48_000);
    let out = tmp.join("six.stem.mp4");
    let o = Options { kbps: stemfile::KBPS, offset: 0, maker: "{}", replace: false };
    stemfile::write(&Source::Cache(&f.cache), &f.entry, &Track::default(), &o, &out, &|| false).unwrap();
    let (other, rate) = stream(&out, 3);
    assert_eq!(rate, 48_000);
    let want = sum(&f.stems, &[2, 4, 5]);
    let d = rel_db(&other, &want, 0);
    assert!(d < -25.0, "Other holds other, guitar and piano: {d:.1} dB");
    let _ = std::fs::remove_dir_all(&tmp);
}
