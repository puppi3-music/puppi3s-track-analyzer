//! A model's JSON sidecar (written beside its ONNX file by dsp/scformer_export.py or dsp/roformer_export.py): what
//! the Rust side needs to run it. Only the fields used here are read; the rest ("about", "demix") is for people.

use std::path::Path;

use store::pyjson::{self, Json};

/// How the audio becomes the network's input, and the network's output becomes audio again.
#[derive(Clone, Debug, PartialEq)]
pub enum FrontEnd {
    /// SCFormer.stft / istft: no centring, zeros before (n_fft - hop) and after, its own window, the top bin dropped;
    /// frames = ceil(chunk / hop) + n_fft / hop - 1, made even. Input [1, 4, n_fft/2, frames] (left re, left im,
    /// right re, right im), output [1, stems, 4, n_fft/2, frames]: complex masks.
    ScFormer { n_fft: usize, hop: usize },
    /// SBRoformer's waveform subbands (dsp3) and a 32-point STFT on each band (`subband`). The filters are in `file`
    /// beside the sidecar (float32 little-endian, byte offsets in the sidecar).
    Subband(SubbandSpec),
    /// BSRoformer's plain STFT (`stft`): torch.stft, periodic Hann, centred, reflect-padded, one-sided, not
    /// normalized; frames = chunk / hop + 1. Input [1, frames, bins * 4] (bin, channel, re/im), output
    /// [1, stems, frames, bins * 4]: complex masks; zero_dc: bin 0 of every stem set to 0 after masking.
    Stft { n_fft: usize, hop: usize, zero_dc: bool },
    /// A front end this build can't run
    Other(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubbandSpec {
    /// Decimation of each band
    pub factor: usize,
    pub bands: usize,
    pub bandpass_len: usize,
    pub upsample_len: usize,
    pub file: String,
    /// Byte offsets in `file`: filters [bands][bandpass_len], upsample [upsample_len], centres [bands] (Hz)
    pub filters_at: usize,
    pub upsample_at: usize,
    pub centres_at: usize,
    /// The STFT on each band (Hann, periodic; centred, reflect-padded; normalized; two-sided)
    pub n_fft: usize,
    pub hop: usize,
}

#[derive(Clone, Debug)]
pub struct Sidecar {
    /// Short and stable, e.g. "scformer": names the CoreML cache folder and the devices.json entry
    pub model: String,
    pub sample_rate: u32,
    /// Samples per chunk at sample_rate
    pub chunk: usize,
    /// The overlap we run it at (MSST's num_overlap): step = chunk / overlap
    pub overlap: usize,
    /// In the network's output order
    pub stems: Vec<String>,
    pub front_end: FrontEnd,
    pub input: (String, Vec<usize>),
    pub output: (String, Vec<usize>),
}

fn get<'a>(o: &'a Json, key: &str) -> Result<&'a Json, String> {
    match o {
        Json::Object(kv) => kv.iter().find(|(k, _)| k == key).map(|(_, v)| v).ok_or(format!("no \"{key}\"")),
        _ => Err(format!("\"{key}\": not in an object")),
    }
}

fn uint(o: &Json, key: &str) -> Result<usize, String> {
    match get(o, key)? {
        Json::Int(i) if *i > 0 => Ok(*i as usize),
        v => Err(format!("\"{key}\": {} is not a whole number above 0", pyjson::dumps(v))),
    }
}

fn text(o: &Json, key: &str) -> Result<String, String> {
    match get(o, key)? {
        Json::Str(s) => Ok(s.clone()),
        v => Err(format!("\"{key}\": {} is not text", pyjson::dumps(v))),
    }
}

fn tensor(o: &Json, key: &str) -> Result<(String, Vec<usize>), String> {
    let t = get(o, key)?;
    let shape = match get(t, "shape")? {
        Json::List(v) => v.iter().map(|d| match d {
            Json::Int(i) if *i > 0 => Ok(*i as usize),
            _ => Err(format!("\"{key}\".shape: {} is not a size", pyjson::dumps(d))),
        }),
        v => return Err(format!("\"{key}\".shape: {} is not a list", pyjson::dumps(v))),
    };
    Ok((text(t, "name")?, shape.collect::<Result<_, _>>()?))
}

impl Sidecar {
    pub fn parse(text_: &str) -> Result<Sidecar, String> {
        let j = pyjson::loads(text_)?;
        let stems = match get(&j, "stems")? {
            Json::List(v) => v.iter().map(|s| match s {
                Json::Str(s) => Ok(s.clone()),
                _ => Err(format!("\"stems\": {} is not text", pyjson::dumps(s))),
            }).collect::<Result<Vec<_>, _>>()?,
            v => return Err(format!("\"stems\": {} is not a list", pyjson::dumps(v))),
        };
        let fe = text(&j, "front_end")?;
        let front_end = match fe.as_str() {
            "scformer" => {
                let s = get(&j, "stft")?;
                FrontEnd::ScFormer { n_fft: uint(s, "n_fft")?, hop: uint(s, "hop")? }
            }
            "subband" => {
                let b = get(&j, "subband")?;
                let s = get(&j, "stft")?;
                let at = |key: &str, shape: &[usize]| -> Result<usize, String> {
                    let t = get(b, key)?;
                    let got = match get(t, "shape")? {
                        Json::List(v) => v.iter().map(|d| match d { Json::Int(i) => *i as usize, _ => 0 }).collect::<Vec<_>>(),
                        _ => vec![],
                    };
                    if got != shape {
                        return Err(format!("\"subband\".\"{key}\".shape: {got:?}, not {shape:?}"));
                    }
                    match get(t, "offset")? {
                        Json::Int(i) if *i >= 0 => Ok(*i as usize),
                        v => Err(format!("\"{key}\".offset: {} is not an offset", pyjson::dumps(v))),
                    }
                };
                let (bands, blen, ulen) = (uint(b, "bands")?, uint(b, "bandpass_len")?, uint(b, "upsample_len")?);
                // what the sidecar says about the STFT is checked, not assumed: only torch.stft's way is ported
                for (key, want) in [("window", "hann, periodic"), ("pad_mode", "reflect"), ("input", "complex")] {
                    if text(s, key)? != want {
                        return Err(format!("\"stft\".\"{key}\": only \"{want}\" is supported"));
                    }
                }
                for (key, want) in [("center", true), ("normalized", true), ("onesided", false)] {
                    if !matches!(get(s, key)?, Json::Bool(v) if *v == want) {
                        return Err(format!("\"stft\".\"{key}\": only {want} is supported"));
                    }
                }
                FrontEnd::Subband(SubbandSpec {
                    factor: uint(b, "factor")?,
                    bands,
                    bandpass_len: blen,
                    upsample_len: ulen,
                    file: text(b, "file")?,
                    filters_at: at("filters", &[bands, blen])?,
                    upsample_at: at("upsample", &[ulen])?,
                    centres_at: at("centres_hz", &[bands])?,
                    n_fft: uint(s, "n_fft")?,
                    hop: uint(s, "hop")?,
                })
            }
            "stft" => {
                let s = get(&j, "stft")?;
                for (key, want) in [("window", "hann, periodic"), ("pad_mode", "reflect")] {
                    if text(s, key)? != want {
                        return Err(format!("\"stft\".\"{key}\": only \"{want}\" is supported"));
                    }
                }
                for (key, want) in [("center", true), ("normalized", false), ("onesided", true)] {
                    if !matches!(get(s, key)?, Json::Bool(v) if *v == want) {
                        return Err(format!("\"stft\".\"{key}\": only {want} is supported"));
                    }
                }
                let n_fft = uint(s, "n_fft")?;
                if uint(s, "win_length")? != n_fft {
                    return Err("\"stft\".\"win_length\": only n_fft is supported".into());
                }
                let zero_dc = match get(&j, "zero_dc")? {
                    Json::Bool(v) => *v,
                    v => return Err(format!("\"zero_dc\": {} is not true or false", pyjson::dumps(v))),
                };
                FrontEnd::Stft { n_fft, hop: uint(s, "hop")?, zero_dc }
            }
            _ => FrontEnd::Other(fe),
        };
        let sc = Sidecar {
            model: text(&j, "model")?,
            sample_rate: uint(&j, "sample_rate")? as u32,
            chunk: uint(&j, "chunk")?,
            overlap: uint(&j, "overlap")?,
            stems,
            front_end,
            input: tensor(&j, "input")?,
            output: tensor(&j, "output")?,
        };
        if sc.stems.is_empty() {
            return Err("\"stems\" is empty".into());
        }
        Ok(sc)
    }

    /// The sidecar beside an ONNX file: the same name with .json.
    pub fn beside(onnx: &Path) -> Result<Sidecar, String> {
        let p = onnx.with_extension("json");
        let t = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        Sidecar::parse(&t).map_err(|e| format!("{}: {e}", p.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_scformer_sidecar() {
        let s = Sidecar::parse(
            r#"{"model": "scformer", "sample_rate": 44100, "chunk": 352800, "overlap": 2, "about": "x",
                "stems": ["vocals", "bass", "drums", "other"], "front_end": "scformer",
                "stft": {"n_fft": 4096, "hop": 1024},
                "input": {"name": "spec", "shape": [1, 4, 2048, 348]},
                "output": {"name": "mask", "shape": [1, 4, 4, 2048, 348]}}"#,
        )
        .unwrap();
        assert_eq!(s.front_end, FrontEnd::ScFormer { n_fft: 4096, hop: 1024 });
        assert_eq!(s.stems.len(), 4);
        assert_eq!(s.output.1, vec![1, 4, 4, 2048, 348]);
        assert!(Sidecar::parse(r#"{"model": "x"}"#).unwrap_err().contains("stems"));
    }

    #[test]
    fn reads_the_subroformer_sidecar() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../logs/stems21/onnx/subroformer-p.json");
        let Ok(t) = std::fs::read_to_string(&p) else { return }; // only on a machine with stage 2-1's files
        let s = Sidecar::parse(&t).unwrap();
        let FrontEnd::Subband(b) = &s.front_end else { panic!("{:?}", s.front_end) };
        assert_eq!((b.factor, b.bands, b.bandpass_len, b.upsample_len, b.n_fft, b.hop), (60, 128, 48000, 12000, 32, 8));
        assert_eq!((b.upsample_at, b.centres_at), (128 * 48000 * 4, (128 * 48000 + 12000) * 4));
        assert_eq!(s.sample_rate, 48000);
        let bad = t.replace("\"normalized\": true", "\"normalized\": false");
        assert!(Sidecar::parse(&bad).unwrap_err().contains("normalized"));
    }

    /// The sidecar shipped for a user's own SW file (resources/stems/sw-own-1, from dsp/sw_own_graph.py).
    #[test]
    fn reads_the_sw_sidecar() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/stems/sw-own-1/sw.json");
        let t = std::fs::read_to_string(&p).unwrap();
        let s = Sidecar::parse(&t).unwrap();
        assert_eq!(s.front_end, FrontEnd::Stft { n_fft: 2048, hop: 512, zero_dc: true });
        assert_eq!((s.model.as_str(), s.sample_rate, s.chunk, s.overlap), ("sw", 44100, 588800, 2));
        assert_eq!(s.stems, ["bass", "drums", "other", "vocals", "guitar", "piano"]);
        assert_eq!((s.input.1.clone(), s.output.1.clone()), (vec![1, 1151, 4100], vec![1, 6, 1151, 4100]));
        for (from, to, what) in [
            ("\"center\": true", "\"center\": false", "center"),
            ("\"normalized\": false", "\"normalized\": true", "normalized"),
            ("\"win_length\": 2048", "\"win_length\": 1024", "win_length"),
            ("\"pad_mode\": \"reflect\"", "\"pad_mode\": \"constant\"", "pad_mode"),
            ("\"zero_dc\": true", "\"zero_dc\": 1", "zero_dc"),
        ] {
            let bad = t.replace(from, to);
            assert_ne!(bad, t, "{from}");
            assert!(Sidecar::parse(&bad).unwrap_err().contains(what), "{what}");
        }
    }
}
