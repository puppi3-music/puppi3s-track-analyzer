//! The engine on stand-in networks of all three families (common/mod.rs), on the CPU: what goes into the network and
//! how its mask comes back, whole tracks through the chunks, the overlap-add, the add-up step and the resampling onto
//! disk, a cancel in the middle, and what is refused. The real models' check against PyTorch is dsp/stems_ref.py's
//! (docs/notes/stems.md); the GPU side is tests/gpu_fails.rs.

mod common;
use common::*;
use realfft::num_complex::Complex;
use separate::accel::snr_db;
use separate::{Config, Device, FrontEnd, Options, Separator, StemFiles, scformer, stft, subband};

type C = Complex<f64>;
type Stems = Vec<[Vec<f32>; 2]>;

fn open(model: &std::path::Path) -> Separator {
    Separator::open(model, Device::Cpu, &Config::default()).unwrap()
}

/// One chunk: the family's own STFT (or bank) of each channel, times the mask written out from the network's rule at
/// each bin, and back.
fn by_hand(sep: &Separator, net: &Net, x: &[Vec<f32>; 2], dir: &std::path::Path) -> Stems {
    let mask = |s: usize, c: usize, z: C| {
        C::new(net.re[s][c] as f64 + net.gain[s] as f64 * z.re, net.im[s][c] as f64 + net.gain[s] as f64 * z.im)
    };
    let ns = net.re.len();
    let chunk = sep.sidecar.chunk;
    match &sep.sidecar.front_end {
        FrontEnd::ScFormer { n_fft, hop } => {
            let f = scformer::ScStft::new(*n_fft, *hop, chunk);
            let sp = [f.stft(&x[0]), f.stft(&x[1])];
            (0..ns).map(|s| std::array::from_fn(|c| f.istft(&sp[c].iter().map(|z| z * mask(s, c, *z)).collect::<Vec<_>>()))).collect()
        }
        FrontEnd::Stft { n_fft, hop, zero_dc } => {
            assert!(zero_dc);
            let f = stft::Stft::new(*n_fft, *hop, chunk).unwrap();
            let sp = [f.stft(&x[0]), f.stft(&x[1])];
            let m = |s, c: usize| -> Vec<C> {
                sp[c].iter().enumerate().map(|(i, z)| if i % f.bins() == 0 { C::new(0.0, 0.0) } else { z * mask(s, c, *z) }).collect()
            };
            (0..ns).map(|s| std::array::from_fn(|c| f.istft(&mut m(s, c)))).collect()
        }
        FrontEnd::Subband(b) => {
            let v: Vec<f32> = std::fs::read(dir.join(&b.file)).unwrap().as_chunks::<4>().0.iter().map(|v| f32::from_le_bytes(*v)).collect();
            let (up, ce) = (b.bands * b.bandpass_len, b.bands * b.bandpass_len + b.upsample_len);
            let fl = subband::Filters { bandpass: &v[..up], upsample: &v[up..ce], centres: &v[ce..] };
            let f = subband::Subband::new(&fl, b.factor, sep.sidecar.sample_rate, chunk, b.n_fft, b.hop).unwrap();
            let z = f.analysis(x);
            let mut t = vec![];
            (0..ns)
                .map(|s| {
                    std::array::from_fn(|c| {
                        let mut bands = vec![];
                        for k in 0..f.bands {
                            let sp = f.stft(&z[c][k * f.t..(k + 1) * f.t], &mut t);
                            let mut m: Vec<C> = sp.iter().map(|z| z * mask(s, c, *z)).collect();
                            bands.extend(f.istft(&mut m, &mut t));
                        }
                        f.synthesis(&bands)
                    })
                })
                .collect()
        }
        FrontEnd::Other(o) => panic!("{o}"),
    }
}

#[test]
fn one_chunk_as_written_out() {
    let dir = temp("chunk");
    for family in FAMILIES {
        let net = mixed(stems(family));
        let sep = open(&write(&dir, family, &net));
        let x = track(sep.sidecar.chunk, sep.sidecar.sample_rate);
        // one chunk, as it is: no overlap, no add-up
        let names: Vec<&str> = sep.sidecar.stems.iter().map(|s| s.as_str()).collect();
        let opt = Options { add_up: false, overlap: Some(1) };
        let got = sep.stems(&x, sep.sidecar.sample_rate, &names, &opt, &|| false).unwrap();
        let want = by_hand(&sep, &net, &x, &dir);
        for (s, (g, w)) in got.iter().zip(&want).enumerate() {
            for c in 0..2 {
                let db = snr_db(&w[c], &g[c]);
                assert!(db > 100.0, "{family} stem {s} channel {c}: {db:.1} dB");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn read(p: &std::path::Path) -> [Vec<f32>; 2] {
    let v: Vec<f32> = std::fs::read(p).unwrap().as_chunks::<4>().0.iter().map(|v| f32::from_le_bytes(*v)).collect();
    std::array::from_fn(|c| v.iter().skip(c).step_by(2).copied().collect())
}

/// What the app gets from a stand-in of plain shares: each stem its share of the track, with the add-up step also
/// its part of the missing tenth (by the stems' power, here the same in every bin).
fn want(net: &Net, x: &[Vec<f32>; 2], add_up: bool) -> Stems {
    let share = |s: usize, c: usize| -> f32 {
        let (r, power) = (net.re[s][c], net.re.iter().map(|r| r[c] * r[c]).sum::<f32>());
        let left = 1.0 - net.re.iter().map(|r| r[c]).sum::<f32>();
        if add_up { r + left * r * r / power } else { r }
    };
    (0..net.re.len()).map(|s| std::array::from_fn(|c| x[c].iter().map(|v| v * share(s, c)).collect())).collect()
}

#[test]
fn whole_tracks_onto_disk() {
    let dir = temp("tracks");
    for family in FAMILIES {
        let net = shares(stems(family));
        let sep = open(&write(&dir, family, &net));
        let (names, chunk) = (sep.sidecar.stems.clone(), sep.sidecar.chunk);
        // several chunks and an odd length, at the model's rate and at the other one (resampled there and back: 44.1
        // kHz for SubRoformer, the usual case); then less than half a chunk
        for (n, rate, add_up) in [
            (3 * chunk + 12345, 44100, false),
            (3 * chunk + 12345, 44100, true),
            (chunk + 777, 48000, true),
            (44101, 44100, true),
            (44101, 48000, false),
        ] {
            let what = format!("{family}, {n} samples at {rate}, add-up {add_up}");
            let x = track(n, rate);
            let opt = Options { add_up, ..Default::default() };
            let mut files = StemFiles::create(&dir.join("out"), &names).unwrap();
            let mut steps = vec![];
            sep.separate(&x, rate, &opt, &mut |b| files.put(b), &|| false, &mut |d, all| steps.push((d, all))).unwrap();
            assert_eq!(files.samples, n, "{what}");
            let all = steps[0].1;
            assert!(steps == (1..=all).map(|d| (d, all)).collect::<Vec<_>>(), "{what}: {steps:?}");
            let paths = files.finish().unwrap();
            let got: Stems = paths.iter().map(|p| read(p)).collect();
            for (s, (g, w)) in got.iter().zip(want(&net, &x, add_up)).enumerate() {
                assert!(paths[s].ends_with(format!("{}.f32", names[s])), "{}", paths[s].display());
                for c in 0..2 {
                    assert_eq!(g[c].len(), n, "{what}");
                    // the ends apart: the STFTs, the bank and the resampler see something else past them. Measured on
                    // an M1 Pro: 77.4 dB at worst in the middle and 39.2 with the ends, both SW (its bin 0 is dropped)
                    let e = 4096;
                    let (db, mid) = (snr_db(&w[c], &g[c]), snr_db(&w[c][e..n - e], &g[c][e..n - e]));
                    assert!(mid > 70.0 && db > 33.0, "{what}, stem {s} channel {c}: {mid:.1} dB in the middle, {db:.1} with the ends");
                }
            }
            if add_up {
                for c in 0..2 {
                    let off = (0..n).map(|k| (x[c][k] - got.iter().map(|g| g[c][k]).sum::<f32>()).abs()).fold(0f32, f32::max);
                    assert!(off < 1e-6, "{what}, channel {c}: {off} off the mix");
                }
            }
        }
        // in memory, in the order asked for: the same samples as on disk
        let x = track(44101, 44100);
        let mut files = StemFiles::create(&dir.join("out"), &names).unwrap();
        sep.separate(&x, 44100, &Options::default(), &mut |b| files.put(b), &|| false, &mut |_, _| {}).unwrap();
        let paths = files.finish().unwrap();
        let some = sep.stems(&x, 44100, &[names[2].as_str(), names[0].as_str()], &Options::default(), &|| false).unwrap();
        assert!(some == [read(&paths[2]), read(&paths[0])], "{family}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Cancelled after two chunks: no more of them, and what's on disk is the finished start of the whole run's stems.
/// The separator is good for another run.
#[test]
fn cancelled_in_the_middle() {
    let dir = temp("cancel");
    for family in FAMILIES {
        let sep = open(&write(&dir, family, &shares(stems(family))));
        let names = sep.sidecar.stems.clone();
        let x = track(2 * sep.sidecar.chunk + 999, 44100);
        let run = |stop_after: usize| {
            let mut files = StemFiles::create(&dir.join("out"), &names).unwrap();
            let done = std::cell::Cell::new(0);
            let r = sep.separate(&x, 44100, &Options::default(), &mut |b| files.put(b), &|| done.get() == stop_after, &mut |d, _| done.set(d));
            let n = files.samples;
            let got: Stems = files.finish().unwrap().iter().map(|p| read(p)).collect();
            assert!(got.iter().flatten().all(|ch| ch.len() == n));
            (r, done.get(), got)
        };
        let (r, done, part) = run(2);
        assert_eq!((r, done), (Err("cancelled".into()), 2), "{family}");
        let (r, done, all) = run(usize::MAX);
        assert!(r.is_ok() && done > 3, "{family}: {r:?}, {done}");
        let k = part[0][0].len();
        assert!(k > 0 && k < x[0].len(), "{family}: {k}");
        for (p, a) in part.iter().zip(&all) {
            assert!((0..2).all(|c| a[c].len() == x[0].len() && p[c][..] == a[c][..k]), "{family}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A model folder that isn't right, a track that isn't one, and a disk that gives up: an error that says so.
#[test]
fn refused_with_a_reason() {
    let dir = temp("refused");
    let no = |model: &std::path::Path| match Separator::open(model, Device::Cpu, &Config::default()) {
        Ok(_) => panic!("{} opened", model.display()),
        Err(e) => e,
    };
    for (family, from, to, what) in [
        ("scformer", "\"hop\": 1024", "\"hop\": 512", "aren't SC-Former's for a chunk of 352800"),
        ("subroformer", "\"chunk\": 96000", "\"chunk\": 48000", "aren't SubRoformer's for a chunk of 48000"),
        ("sw", "\"hop\": 512", "\"hop\": 1024", "aren't BS-RoFormer's for a chunk of 588800"),
        ("scformer", "\"front_end\": \"scformer\"", "\"front_end\": \"wavelets\"", "front end \"wavelets\" isn't supported yet"),
    ] {
        let m = write(&dir, family, &shares(stems(family)));
        let t = sidecar(family);
        assert!(t.contains(from), "{family}: {from}");
        std::fs::write(m.with_extension("json"), t.replace(from, to)).unwrap();
        let e = no(&m);
        assert!(e.contains(what), "{e}");
    }
    let m = write(&dir, "subroformer", &shares(4));
    let bank = dir.join("subroformer.frontend.bin");
    let bytes = std::fs::read(&bank).unwrap();
    std::fs::write(&bank, &bytes[..bytes.len() - 4]).unwrap();
    assert!(no(&m).contains("too short for the band centres"));
    std::fs::remove_file(&bank).unwrap();
    assert!(no(&m).contains("subroformer.frontend.bin"));
    std::fs::remove_file(m.with_extension("json")).unwrap();
    assert!(no(&m).contains("subroformer.json"));
    let m = write(&dir, "scformer", &shares(4));
    std::fs::write(&m, b"not a model").unwrap();
    assert!(no(&m).starts_with("separate: "));

    let sep = open(&write(&dir, "scformer", &shares(4)));
    let opt = Options::default();
    let x = track(44100, 44100);
    for bad in [[vec![], vec![]], [x[0].clone(), x[1][1..].to_vec()]] {
        assert_eq!(sep.stems(&bad, 44100, &["vocals"], &opt, &|| false).unwrap_err(), "separate: no audio");
    }
    let e = sep.stems(&x, 44100, &["guitar"], &opt, &|| false).unwrap_err();
    assert_eq!(e, "separate: scformer has no stem \"guitar\"");
    let e = sep.separate(&x, 44100, &opt, &mut |_| Err("disk full".into()), &|| false, &mut |_, _| {}).unwrap_err();
    assert_eq!(e, "disk full");
    std::fs::write(dir.join("a file"), b"").unwrap();
    assert!(StemFiles::create(&dir.join("a file"), &sep.sidecar.stems).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
