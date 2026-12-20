//! One track's stems made into the cache with the separator's stand-in networks (crates/separate/tests/common: every
//! stem a fixed share of each channel), on the CPU, from WAV files written here: the stems decode back to the length,
//! rate and time of the decoded track and sum to it to the bit, at the model's rate and through the resampler (a
//! 48 kHz file on SC-Former, a 44.1 kHz one on SubRoformer), mono as both channels; made once (the second call finds
//! them); a cancel leaves nothing; the audio id stays when the tags change. The real models on real files (MP3 with
//! its encoder delay, FLAC, 48 kHz) are `real_files`, run by hand on a Mac.

use separate::stand_in as common;

use std::io::Write;
use std::path::{Path, PathBuf};

use separate::{Config, Device, Options, Separator};
use stems::{Cache, Stereo};

/// A PCM WAV file: `ch` channels interleaved in `x`, `bits` 16 or 24, and after the data, when `tag` is given, a LIST
/// chunk with it (as a tag editor would add).
fn wav(path: &Path, x: &[f32], ch: u16, rate: u32, bits: u16, tag: Option<&str>) {
    let full = (1i64 << (bits - 1)) as f64;
    let mut data = vec![];
    for &v in x {
        let q = ((v as f64 * full).round() as i64).clamp(-(full as i64), full as i64 - 1);
        data.extend_from_slice(&q.to_le_bytes()[..bits as usize / 8]);
    }
    let list = tag.map(|t| {
        let mut l = b"INFOINAM".to_vec();
        let s = [t.as_bytes(), &[0]].concat();
        l.extend((s.len() as u32).to_le_bytes());
        l.extend(&s);
        if s.len() % 2 == 1 {
            l.push(0);
        }
        l
    });
    let block = ch * bits / 8;
    let extra = list.as_ref().map_or(0, |l| 8 + l.len());
    let mut f = std::fs::File::create(path).unwrap();
    f.write_all(b"RIFF").unwrap();
    f.write_all(&((36 + data.len() + extra) as u32).to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16u32.to_le_bytes()).unwrap();
    for v in [1u16, ch] {
        f.write_all(&v.to_le_bytes()).unwrap();
    }
    f.write_all(&rate.to_le_bytes()).unwrap();
    f.write_all(&(rate * block as u32).to_le_bytes()).unwrap();
    for v in [block, bits] {
        f.write_all(&v.to_le_bytes()).unwrap();
    }
    f.write_all(b"data").unwrap();
    f.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
    f.write_all(&data).unwrap();
    if let Some(l) = list {
        f.write_all(b"LIST").unwrap();
        f.write_all(&(l.len() as u32).to_le_bytes()).unwrap();
        f.write_all(&l).unwrap();
    }
}

fn decoded(p: &Path) -> (Stereo, u32) {
    let d = audio::decode(p).unwrap();
    let (l, r): (Vec<f32>, Vec<f32>) = d.stereo.chunks_exact(2).map(|c| (c[0], c[1])).unzip();
    (if d.channels == 1 { [l.clone(), l] } else { [l, r] }, d.sample_rate)
}

/// The lag in -w..=w at which `s` best matches `m` (dot product over the middle), 0 when they're in time.
fn lag(s: &[f32], m: &[f32], w: usize) -> i64 {
    let (a, b) = (w, m.len() - w);
    let dot = |k: i64| -> f64 { (a..b).map(|i| s[(i as i64 + k) as usize] as f64 * m[i] as f64).sum() };
    (-(w as i64)..=w as i64).max_by(|&x, &y| dot(x).total_cmp(&dot(y))).unwrap()
}

fn open(model: &Path) -> Separator {
    Separator::open(model, Device::Cpu, &Config::default()).unwrap()
}

/// Made, read back and checked against the decoded file: length, rate, sum to the bit, each stem in time.
fn check(cache: &Cache, file: &Path, sep: &Separator, what: &str) -> stems::Entry {
    let mut chunks = 0;
    let e = stems::make(cache, file, sep, "sha", &Options::default(), None, &|| false, &mut |_, n| chunks = n).unwrap();
    assert!(chunks > 0, "{what}: separated");
    let (mix, rate) = decoded(file);
    let key = stems::key(cache, file, &sep.sidecar, "sha", &Options::default()).unwrap();
    let (got, back) = cache.read(&key).unwrap();
    assert_eq!(got, e);
    assert_eq!((e.rate, e.samples, e.stems.clone()), (rate, mix[0].len(), sep.sidecar.stems.clone()), "{what}");
    for c in 0..2 {
        for i in 0..mix[c].len() {
            let s: f32 = back.iter().map(|s| s[c][i]).sum();
            assert_eq!(s, mix[c][i], "{what}: channel {c} sample {i}");
        }
        for (s, n) in back.iter().zip(&e.stems) {
            assert_eq!(lag(&s[c], &mix[c], 40), 0, "{what}: {n} channel {c}");
        }
    }
    // the second time it's there: nothing separated
    let again = stems::make(cache, file, sep, "sha", &Options::default(), None, &|| false, &mut |_, _| panic!("separated again")).unwrap();
    assert_eq!(again, e);
    e
}

#[test]
fn tracks_into_the_cache() {
    let dir = common::temp("stems-make");
    let cache = Cache::new(dir.join("cache"));
    let sc = open(&common::write(&dir.join("sc"), "scformer", &common::shares(4)));
    let sub = open(&common::write(&dir.join("sub"), "subroformer", &common::shares(4)));
    let inter = |x: &Stereo| -> Vec<f32> { x[0].iter().zip(&x[1]).flat_map(|(l, r)| [*l, *r]).collect() };

    // 16-bit at 44.1 kHz on SC-Former (its rate): two chunks and a bit
    let n = sc.sidecar.chunk + sc.sidecar.chunk / 3 + 11;
    let f1 = dir.join("a.wav");
    wav(&f1, &inter(&common::track(n, 44_100)), 2, 44_100, 16, None);
    let e1 = check(&cache, &f1, &sc, "16-bit 44.1 kHz, SC-Former");
    // 24-bit at 48 kHz on SC-Former: resampled there and back
    let f2 = dir.join("b.wav");
    wav(&f2, &inter(&common::track(5 * 48_000 + 7, 48_000)), 2, 48_000, 24, None);
    check(&cache, &f2, &sc, "24-bit 48 kHz, SC-Former");
    // 44.1 kHz on SubRoformer (48 kHz)
    check(&cache, &f1, &sub, "16-bit 44.1 kHz, SubRoformer");
    // mono: both channels, each stem's two sides from the same samples
    let f3 = dir.join("mono.wav");
    wav(&f3, &common::track(3 * 44_100, 44_100)[0], 1, 44_100, 16, None);
    check(&cache, &f3, &sc, "mono");
    assert_eq!(cache.entries().len(), 4);

    // a tag added (and a new modification time): the same audio, the same entry
    let id = cache.known_audio_id(&f1).expect("remembered when the stems were made");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    wav(&f1, &inter(&common::track(n, 44_100)), 2, 44_100, 16, Some("A title"));
    // the file changed, so nothing is known without reading it; a look for its stems reads it again, once, and they
    // are found (they vanished from the player and the loop parts after a tag write, until made again)
    assert_eq!(cache.known_audio_id(&f1), None);
    assert_eq!(cache.remembered_audio_id(&f1).as_deref(), Some(&id[..]), "the same audio after a tag write");
    assert_eq!(cache.known_audio_id(&f1).as_deref(), Some(&id[..]), "remembered again: read once only");
    let never = dir.join("never.wav");
    wav(&never, &inter(&common::track(4_410, 44_100)), 2, 44_100, 16, None);
    assert_eq!(cache.remembered_audio_id(&never), None, "a file without stems isn't read");
    assert_eq!(cache.known_audio_id(&never), None);
    let k = stems::key(&cache, &f1, &sc.sidecar, "sha", &Options::default()).unwrap();
    assert_eq!(k.id(), e1.id, "a tag changes nothing");
    // a new model file, overlap or add-up: another entry
    for (sha, opt) in [("sha2", Options::default()), ("sha", Options { overlap: Some(4), ..Default::default() }), ("sha", Options { add_up: false, ..Default::default() })] {
        assert_ne!(stems::key(&cache, &f1, &sc.sidecar, sha, &opt).unwrap().id(), e1.id);
    }

    // cancelled after the first chunk: an error, and nothing left (no entry, no .part folder)
    let f4 = dir.join("c.wav");
    wav(&f4, &inter(&common::track(n + 1, 44_100)), 2, 44_100, 16, None); // other audio than a.wav
    let asked = std::cell::Cell::new(0);
    let r = stems::make(&cache, &f4, &sc, "sha", &Options::default(), None, &|| { asked.set(asked.get() + 1); asked.get() > 1 }, &mut |_, _| {});
    assert!(r.is_err());
    let left: Vec<PathBuf> = walk(&cache.root).into_iter().filter(|p| p.to_string_lossy().contains(".part-")).collect();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(cache.entries().len(), 4);
    let _ = std::fs::remove_dir_all(&dir);
}

fn walk(p: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
        out.push(e.path());
        if e.path().is_dir() {
            out.extend(walk(&e.path()));
        }
    }
    out
}

/// By hand, on a Mac: STEMS_MODEL (an ONNX file with its sidecar, e.g. the models folder's SC-Former) and STEMS_FILES
/// (paths split by '|': an MP3, a FLAC, a 48 kHz file), each made into a temporary cache on STEMS_DEVICE (cpu, coreml;
/// default coreml) and checked as above; the files are only read. The sum of a lossy file is within 2^-24 a sample.
#[test]
#[ignore]
fn real_files() {
    let model = PathBuf::from(std::env::var("STEMS_MODEL").expect("STEMS_MODEL"));
    let device = match std::env::var("STEMS_DEVICE").as_deref() {
        Ok("cpu") => Device::Cpu,
        _ => Device::CoreMl,
    };
    let sep = Separator::open(&model, device, &Config::default()).unwrap();
    eprintln!("{}", sep.info().summary());
    let dir = common::temp("stems-real");
    let cache = Cache::new(dir.join("cache"));
    for f in std::env::var("STEMS_FILES").expect("STEMS_FILES").split('|') {
        let file = Path::new(f);
        let t = std::time::Instant::now();
        let e = stems::make(&cache, file, &sep, "sha", &Options::default(), None, &|| false, &mut |_, _| {}).unwrap();
        let took = t.elapsed().as_secs_f64();
        let (mix, rate) = decoded(file);
        let (_, back) = cache.read(&stems::key(&cache, file, &sep.sidecar, "sha", &Options::default()).unwrap()).unwrap();
        let mut worst = 0f64;
        for c in 0..2 {
            for i in 0..mix[c].len() {
                let s: f64 = back.iter().map(|s| s[c][i] as f64).sum();
                worst = worst.max((s - mix[c][i] as f64).abs());
            }
        }
        // each stem against the track over 10 s from 30 s in, at lags within 1200 samples (an MP3's encoder delay is
        // 1105)
        let (a, w) = ((30 * rate) as usize, 1200);
        let b = (a + 10 * rate as usize).min(mix[0].len());
        let lags: Vec<i64> = back.iter().map(|s| lag(&s[0][a..b], &mix[0][a..b], w)).collect();
        eprintln!(
            "{}: {:.1} s of audio at {rate} Hz, {:.1} s, {:.1} MB; sum off by {:.3e} at most; lags {lags:?}",
            file.file_name().unwrap().to_string_lossy(),
            e.samples as f64 / rate as f64,
            took,
            e.bytes as f64 / 1e6,
            worst
        );
        assert!(worst <= 1.0 / 16_777_216.0, "the sum is the track");
        // a broad peak (bass against the whole mix) can sit a sample off; a delay left in would be tens to a thousand
        assert!(lags.iter().all(|&l| l.abs() <= 1), "every stem in time");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
