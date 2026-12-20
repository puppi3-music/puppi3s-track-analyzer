//! Exports (stems::export) on made-up stems put straight into a cache: every profile in every format, at 44.1 kHz with
//! a model's 4 stems and at 48 kHz with 6, a track shorter than one block among them. Each set of files passes the null
//! test against the track as the app decodes it, at its format's limit (32-bit float: exact; 24-bit: -130 dBFS RMS;
//! 16-bit dithered: -85; lossy: printed, and only checked for gross misalignment); the dj-tools pairs add up; one gain for all
//! of a track's files, in their tags with the rest (title, artist, BPM, key, genre, stem, cover); 44.1 kHz from a 48 kHz
//! track; a stopped export leaves nothing; a file that's there is kept unless replaced; the same export twice is the
//! same bytes.
use std::path::{Path, PathBuf};
use stems::export::{self, Options, Track};
use stems::{Cache, Entry, Key, Stereo};

/// A made-up model's stems for `frames` samples, the drums peaking above full scale where "other" cancels them, so a
/// fixed-point export needs the shared gain while the track itself fits.
fn made_up(names: &[&str], frames: usize, rate: u32) -> Vec<Stereo> {
    let t = |i: usize| i as f64 / f64::from(rate);
    let tone = |f: f64, i: usize, ph: f64| (std::f64::consts::TAU * f * t(i) + ph).sin();
    let burst = |i: usize| {
        let x = t(i) * 2.0; // 2 hits a second
        let env = (-(x - x.floor()) * 18.0).exp();
        env * tone(60.0, i, 0.0)
    };
    names.iter().map(|n| {
        let ch = |c: usize| -> Vec<f32> {
            (0..frames).map(|i| {
                let ph = c as f64 * 0.3;
                let v = match *n {
                    "vocals" => if t(i) < 0.4 { 0.0 } else { 0.2 * tone(440.0, i, ph) * tone(3.0, i, 0.0) },
                    "bass" => 0.25 * tone(55.0, i, ph),
                    "drums" => 1.25 * burst(i) + 0.05 * tone(7000.0, i, ph),
                    "other" => -0.95 * burst(i) + 0.1 * tone(330.0, i, ph),
                    "guitar" => 0.08 * tone(196.0, i, ph),
                    _ => 0.06 * tone(523.0, i, ph),
                };
                v as f32
            }).collect()
        };
        [ch(0), ch(1)]
    }).collect()
}

struct Fixture {
    cache: Cache,
    entry: Entry,
    /// the track as the app decodes it, interleaved
    track: Vec<f32>,
    rate: u32,
}

/// The stems' sum written as a 24-bit FLAC (the "track"), decoded back, and the stems put on its grid into the cache.
fn fixture(dir: &Path, names: &[&str], frames: usize, rate: u32) -> Fixture {
    std::fs::create_dir_all(dir).unwrap();
    let mut stems = made_up(names, frames, rate);
    let mix: [Vec<f32>; 2] = std::array::from_fn(|c| {
        (0..frames).map(|i| stems.iter().map(|s| f64::from(s[c][i])).sum::<f64>() as f32).collect()
    });
    assert!(mix.iter().flatten().all(|x| x.abs() < 1.0), "the track fits");
    let path = dir.join(format!("track-{rate}-{}.flac", names.len()));
    let grid = |x: f32| ((f64::from(x) * 8_388_608.0).round() / 8_388_608.0) as f32;
    let (l, r): (Vec<f32>, Vec<f32>) = (mix[0].iter().map(|x| grid(*x)).collect(), mix[1].iter().map(|x| grid(*x)).collect());
    let mut e = audio::Encoder::create(&path, "flac", audio::Codec::Flac { bits: 24 }, rate).unwrap();
    e.push(&l, &r).unwrap();
    e.finish().unwrap();
    let d = audio::decode(&path).unwrap();
    assert_eq!(d.stereo.len(), 2 * frames);
    let dl: Vec<f32> = d.stereo.chunks(2).map(|c| c[0]).collect();
    let dr: Vec<f32> = d.stereo.chunks(2).map(|c| c[1]).collect();
    stems::on_grid(&mut stems, [&dl, &dr]);
    let cache = Cache::new(dir.join("cache"));
    let key = Key { audio: cache.audio_id(&path).unwrap(), model: format!("test-{}", names.len()), model_sha: "x".into(), overlap: 2, add_up: true };
    let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    let entry = cache.put(&key, &names, &stems, rate, None).unwrap();
    Fixture { cache, entry, track: d.stereo, rate }
}

/// A PNG's first bytes (signature and IHDR: 3 x 2 pixels, RGB): enough for a cover's bytes to go in and come back.
fn png() -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    b.extend(3u32.to_be_bytes());
    b.extend(2u32.to_be_bytes());
    b.extend([8, 2, 0, 0, 0, 1, 2, 3, 4]);
    b
}

fn track() -> Track {
    Track {
        artist: "Test Artist".into(),
        title: "Test Track".into(),
        tags: vec![("genre".into(), "Techno".into()), ("bpm".into(), "128".into()), ("initialkey".into(), "8A".into())],
        fields: vec![("bpm".into(), "128".into()), ("camelot".into(), "8A".into())],
        cover: Some(png()),
    }
}

fn opts(profile: &str, format: &str) -> Options<'static> {
    Options { profile: export::profile(profile).unwrap(), format: export::format(format).unwrap(), kbps: None, rate: None, offset: 0, maker: "",
              template: export::TEMPLATE, replace: false }
}

/// Interleaved stereo resampled as an export is (crates/resample, each channel).
fn at_rate(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return x.to_vec();
    }
    let rs = resample::ResampleFrac::new(from, to);
    let l = rs.apply(&x.iter().step_by(2).copied().collect::<Vec<_>>());
    let r = rs.apply(&x.iter().skip(1).step_by(2).copied().collect::<Vec<_>>());
    l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]).collect()
}

/// The limit a format's set must reach (dBFS RMS), None for the lossy ones (printed only). Measured 2026-12-17:
/// float exact; 24-bit -140.6 to -143.5 (with a 1 dB gain); 16-bit dithered -87.5 (6 stems) to -89.3 (4); MP3 -75 to
/// -79, AAC -49 to -51, Opus -39 (256 kbps; AAC and MP3 at 256 and 320).
fn limit(f: &export::Format) -> Option<f64> {
    match f.codec.int_bits() {
        Some(16) => Some(-85.0),
        Some(_) => Some(-130.0),
        None if f.lossy() => None,
        None => Some(f64::NEG_INFINITY),
    }
}

fn tags_of(p: &Path) -> tags::TagFile {
    tags::TagFile::open(p, true).unwrap().unwrap_or_else(|| panic!("{}: no tags", p.display()))
}

#[test]
fn every_profile_and_format_adds_up() {
    let root = std::env::temp_dir().join(format!("stems-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cases: [(&[&str], usize, u32); 3] = [
        (&["vocals", "bass", "drums", "other"], 44_100 * 2 + 123, 44_100),
        (&["bass", "drums", "other", "vocals", "guitar", "piano"], 48_000 * 2 + 7, 48_000),
        (&["vocals", "bass", "drums", "other"], 9_000, 44_100), // shorter than one block
    ];
    let mut report = vec![];
    for (n, (names, frames, rate)) in cases.iter().enumerate() {
        let fx = fixture(&root.join(format!("case{n}")), names, *frames, *rate);
        for profile in ["four", "full", "ableton"] {
            for f in export::FORMATS.iter().filter(|f| export::fits(export::profile(profile).unwrap(), f)) {
                let dir = root.join(format!("case{n}/out/{profile}/{}", f.key));
                let o = opts(profile, f.key);
                let done = export::export(&fx.cache, &fx.entry, &track(), &o, &dir, &|| false)
                    .unwrap_or_else(|e| panic!("case {n} {profile} {}: {e}", f.key));
                let want = export::outputs(o.profile, &fx.entry.stems).len();
                assert_eq!(done.files.len(), want, "case {n} {profile} {}", f.key);
                if profile == "ableton" {
                    assert!(done.files.iter().all(|w| w.path.parent().unwrap().ends_with("Test Artist - Test Track")), "a folder per track");
                }
                let paths: Vec<PathBuf> = done.files.iter().map(|w| w.path.clone()).collect();
                assert!(paths.iter().all(|p| p.extension().unwrap() == f.ext), "{paths:?}");
                let delay = export::decode_delay(f.codec);
                let db = export::residual(&at_rate(&fx.track, fx.rate, done.rate), &paths, done.gain_db, delay).unwrap();
                report.push(format!("case {n} {profile:7} {:6}: {db:7.1} dBFS RMS, gain {:5.2} dB", f.key, done.gain_db));
                match limit(f) {
                    Some(l) => assert!(db <= l, "case {n} {profile} {}: {db:.1} dB, over {l}", f.key),
                    None => assert!(db < -25.0, "case {n} {profile} {}: {db:.1} dB: misaligned?", f.key),
                }
                // the gain: none for float, else one for every file (the drums peak over full scale)
                if f.codec.int_bits().is_none() && !f.lossy() {
                    assert_eq!(done.gain_db, 0.0);
                } else {
                    assert!(done.gain_db < 0.0, "case {n} {profile} {}: the drums clip", f.key);
                }
                for w in &done.files {
                    let t = tags_of(&w.path);
                    let gain = t.get_custom(export::GAIN_TAG);
                    assert_eq!(gain, (done.gain_db != 0.0).then(|| format!("{:.2} dB", done.gain_db)), "{}", w.path.display());
                    assert_eq!(t.get_custom(export::STEM_TAG).as_deref(), Some(w.stem.as_str()));
                    assert_eq!(t.get("artist").as_deref(), Some("Test Artist"));
                    assert_eq!(t.get("title"), Some(format!("Test Track ({})", w.stem)));
                    assert_eq!(t.get("bpm").as_deref(), Some("128"), "{}", w.path.display());
                    assert_eq!(t.get("initialkey").as_deref(), Some("8A"));
                    assert_eq!(t.get("genre").as_deref(), Some("Techno"));
                    assert_eq!(tags::cover::cover(&w.path).unwrap(), Some(png()), "{}", w.path.display());
                    let name = w.path.file_name().unwrap().to_string_lossy().into_owned();
                    assert_eq!(name, format!("Test Artist - Test Track - 128 - 8A - {}.{}", w.stem, f.ext));
                }
            }
        }
    }
    println!("{}", report.join("\n"));
    let _ = std::fs::remove_dir_all(&root);
}

/// The dj-tools files are single versions: the pairs that should add up do (instrumental + acapella; drumless + the
/// drum stem), with their gain undone.
#[test]
fn dj_tools_pairs_add_up() {
    let root = std::env::temp_dir().join(format!("stems-djtools-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let fx = fixture(&root, &["vocals", "bass", "drums", "other"], 44_100 * 3, 44_100);
    for (fmt, lim) in [("aiff24", -130.0), ("wav16", -85.0), ("flac24", -130.0)] {
        let done = export::export(&fx.cache, &fx.entry, &track(), &opts("dj-tools", fmt), &root.join(fmt), &|| false).unwrap();
        let file = |stem: &str| done.files.iter().find(|w| w.stem == stem).unwrap().path.clone();
        assert_eq!(done.files.iter().map(|w| w.stem.as_str()).collect::<Vec<_>>(), ["Instrumental", "Acapella", "Drums + Bass", "Drumless"]);
        let pair = export::residual(&fx.track, &[file("Instrumental"), file("Acapella")], done.gain_db, 0).unwrap();
        assert!(pair <= lim, "{fmt}: instrumental + acapella {pair:.1}");
        // drumless + the drums from the cache (float, gain 1): the track
        let drumless = audio::decode(&file("Drumless")).unwrap().stereo;
        let (entry, stems) = fx.cache.read(&Key { ..fx.entry.key.clone() }).unwrap();
        let d = entry.stems.iter().position(|s| s == "drums").unwrap();
        let undo = 10f64.powf(-done.gain_db / 20.0);
        let err: f64 = fx.track.iter().enumerate().map(|(i, t)| {
            let drums = f64::from(stems[d][i % 2][i / 2]);
            (f64::from(drumless[i]) * undo + drums - f64::from(*t)).powi(2)
        }).sum();
        let db = 10.0 * (err / fx.track.len() as f64).log10();
        assert!(db <= lim, "{fmt}: drumless + drums {db:.1}");
        println!("dj-tools {fmt}: instrumental + acapella {pair:.1}, drumless + drums {db:.1} dBFS RMS, gain {:.2} dB", done.gain_db);
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// 44.1 kHz from a 48 kHz track: against the track resampled the same way. Opus: 48 kHz whatever is asked.
#[test]
fn another_rate() {
    let root = std::env::temp_dir().join(format!("stems-rate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let fx = fixture(&root, &["vocals", "bass", "drums", "other"], 48_000 * 2 + 1, 48_000);
    let mut o = opts("four", "flac24");
    o.rate = Some(44_100);
    let done = export::export(&fx.cache, &fx.entry, &track(), &o, &root.join("44k"), &|| false).unwrap();
    assert_eq!(done.rate, 44_100);
    assert!(done.files.iter().all(|w| audio::decode(&w.path).unwrap().sample_rate == 44_100));
    let paths: Vec<PathBuf> = done.files.iter().map(|w| w.path.clone()).collect();
    let db = export::residual(&at_rate(&fx.track, 48_000, 44_100), &paths, done.gain_db, 0).unwrap();
    assert!(db <= -130.0, "44.1 kHz: {db:.1}");
    let mut o = opts("four", "opus");
    o.rate = Some(44_100);
    assert_eq!(export::export(&fx.cache, &fx.entry, &track(), &o, &root.join("opus"), &|| false).unwrap().rate, 48_000);
    let _ = std::fs::remove_dir_all(&root);
}

/// Stopped part way (before the last file's samples are in): no file under a final name, no part file left. A file
/// that's there already: an error unless `replace`. The same export twice: the same bytes (the dither too). A file
/// that can't be renamed into place: none of the track's left.
#[test]
fn stopping_replacing_and_the_same_bytes() {
    let root = std::env::temp_dir().join(format!("stems-stop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let fx = fixture(&root.join("src"), &["vocals", "bass", "drums", "other"], 44_100 * 4, 44_100);
    let asked = std::cell::Cell::new(0);
    let stop = || {
        asked.set(asked.get() + 1);
        asked.get() > 3
    };
    let err = export::export(&fx.cache, &fx.entry, &track(), &opts("four", "wav16"), &root.join("stopped"), &stop).unwrap_err();
    assert_eq!(err, export::STOPPED);
    let left: Vec<_> = std::fs::read_dir(root.join("stopped")).map(|d| d.flatten().map(|e| e.file_name()).collect()).unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");

    let a = export::export(&fx.cache, &fx.entry, &track(), &opts("four", "wav16"), &root.join("a"), &|| false).unwrap();
    let again = export::export(&fx.cache, &fx.entry, &track(), &opts("four", "wav16"), &root.join("a"), &|| false).unwrap_err();
    assert!(again.ends_with("is there already"), "{again}");
    let mut o = opts("four", "wav16");
    o.replace = true;
    let b = export::export(&fx.cache, &fx.entry, &track(), &o, &root.join("b"), &|| false).unwrap();
    let b2 = export::export(&fx.cache, &fx.entry, &track(), &o, &root.join("b"), &|| false).unwrap();
    for ((x, y), z) in a.files.iter().zip(&b.files).zip(&b2.files) {
        let bytes = std::fs::read(&x.path).unwrap();
        assert!(bytes == std::fs::read(&y.path).unwrap() && bytes == std::fs::read(&z.path).unwrap(), "{} differs", x.stem);
    }
    // a file that can't be put in its place (a folder there with its name), the earlier ones renamed already: they go
    // too, so a failed export leaves no file under its final name (none that undo wouldn't know of)
    let c = root.join("c");
    std::fs::create_dir_all(c.join(b.files[2].path.file_name().unwrap()).join("in")).unwrap();
    let err = export::export(&fx.cache, &fx.entry, &track(), &o, &c, &|| false).unwrap_err();
    assert!(err.contains(&*b.files[2].path.file_name().unwrap().to_string_lossy()), "{err}");
    let left: Vec<_> = std::fs::read_dir(&c).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(left, [b.files[2].path.file_name().unwrap()], "only the folder left");
    let _ = std::fs::remove_dir_all(&root);
}
