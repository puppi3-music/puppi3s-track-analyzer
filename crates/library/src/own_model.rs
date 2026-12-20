//! A stems model built from a checkpoint the user gives or downloads (2.1 stems, stage 2-6). SW (BS-RoFormer,
//! BS-Rofo-SW-Fixed.ckpt) has no licence, so we never host or ship its weights. The app ships SW's graph without them
//! (resources/stems/sw-own-1, made by dsp/sw_own_graph.py). This module writes the full ONNX model from that graph
//! and the checkpoint: the user's own copy, or the one the Setup tab's Download fetches from its uploader's page
//! (`OwnModel::url`, pinned to one commit; the sha256 below is checked all the same).
//!
//! The checkpoint is never unpickled, and its zip isn't parsed: only one exact file is accepted (size and sha256
//! pinned). Every entry in that file is stored, not deflated, so each tensor's float32 bytes sit at a fixed offset,
//! and the shipped map (sw.map.tsv) lists them: name, dims, offset, and whether the checkpoint holds the tensor
//! transposed (torch.onnx folds Linear weights' transposes). The finished model's sha256 is pinned too. dsp/sw_own_graph.py
//! wrote the same bytes, checked them against the export initializer by initializer, and loaded them in ONNX Runtime.
//!
//! The finished file: the graph file up to its graph field, that field's header with the new length, the graph's
//! bytes, then one GraphProto initializer field (5) per map line: TensorProto {dims (1, a varint each: proto2,
//! unpacked), data_type (2) = 1 (FLOAT), name (8), raw_data (9)}.

use sha2::Digest;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub struct OwnModel {
    /// The command line's and the page's name for it, and the sidecar's `model` (its CoreML cache folder)
    pub key: &'static str,
    pub name: &'static str,
    /// What the user has to give, as the page names it
    pub ckpt_name: &'static str,
    pub ckpt_size: u64,
    pub ckpt_sha256: &'static str,
    /// Where Download fetches the checkpoint (its uploader's page on Hugging Face, pinned to one commit), and that
    /// page as the page names it
    pub url: &'static str,
    pub source: &'static str,
    /// The models folder's subfolder the finished model goes in, and resources/stems/'s folder its graph comes from
    pub folder: &'static str,
    pub onnx: &'static str,
    pub onnx_size: u64,
    pub onnx_sha256: &'static str,
    /// What CoreML's compiled copy takes on disk (macOS; measured on an M1 Pro), in MB
    pub coreml_mb: u32,
}

/// BS-RoFormer SW: six stems (bass, drums, other, vocals, guitar, piano). No licence: the user's own file, or the
/// uploader's copy fetched by the user's Download (never rehosted).
pub const SW: OwnModel = OwnModel {
    key: "sw",
    name: "BS-RoFormer SW",
    ckpt_name: "BS-Rofo-SW-Fixed.ckpt",
    ckpt_size: 699_412_152,
    ckpt_sha256: "24e7d35ee9c64415673d3fd33e06a67cac2c103c5df6267ba1576459c775916e",
    url: "https://huggingface.co/enerjazzer/BS-ROFO-SW-Fixed/resolve/a443a2985534b3bc815ef54a5d446c6a0390f974/BS-Rofo-SW-Fixed.ckpt",
    source: "huggingface.co/enerjazzer/BS-ROFO-SW-Fixed",
    folder: "sw-own-1",
    onnx: "sw.onnx",
    onnx_size: 700_427_698,
    onnx_sha256: "3953cd04a006b9d2384240966e93a997edcb9fbddaef1076538abfc7e275c7f9",
    coreml_mb: 2600,
};

pub const OWN_MODELS: [&OwnModel; 1] = [&SW];

#[derive(Debug, PartialEq)]
pub struct Tensor {
    pub name: String,
    pub dims: Vec<u64>,
    pub offset: u64,
    pub transposed: bool,
}

#[derive(Debug, PartialEq, Default)]
pub struct Map {
    pub ckpt_size: u64,
    pub ckpt_sha256: String,
    pub graph_at: u64,
    pub graph_len: u64,
    pub onnx_size: u64,
    pub onnx_sha256: String,
    pub tensors: Vec<Tensor>,
}

impl Tensor {
    fn count(&self) -> u64 {
        self.dims.iter().product()
    }
}

pub fn parse_map(text: &str) -> Result<Map, String> {
    let mut m = Map::default();
    for (i, line) in text.lines().enumerate() {
        let bad = || format!("sw.map.tsv line {}: {line:?}", i + 1);
        if line.is_empty() || line.starts_with("# ") {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if let Some(key) = parts[0].strip_prefix('#') {
            let [_, v] = parts[..] else { return Err(bad()) };
            let n = || v.parse::<u64>().map_err(|_| bad());
            match key {
                "ckpt_size" => m.ckpt_size = n()?,
                "ckpt_sha256" => m.ckpt_sha256 = v.into(),
                "graph_at" => m.graph_at = n()?,
                "graph_len" => m.graph_len = n()?,
                "onnx_size" => m.onnx_size = n()?,
                "onnx_sha256" => m.onnx_sha256 = v.into(),
                _ => return Err(bad()),
            }
            continue;
        }
        let [name, dims, offset, t] = parts[..] else { return Err(bad()) };
        let dims = dims.split(',').map(|d| d.parse::<u64>()).collect::<Result<Vec<_>, _>>().map_err(|_| bad())?;
        let transposed = match t {
            "T" if dims.len() == 2 => true,
            "-" => false,
            _ => return Err(bad()),
        };
        m.tensors.push(Tensor { name: name.into(), dims, offset: offset.parse().map_err(|_| bad())?, transposed });
    }
    if m.tensors.is_empty() || m.ckpt_sha256.len() != 64 || m.onnx_sha256.len() != 64 || m.graph_len == 0 {
        return Err("sw.map.tsv: header or tensors missing".into());
    }
    Ok(m)
}

fn varint(mut n: u64, out: &mut Vec<u8>) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn varint_len(n: u64) -> u64 {
    let mut v = vec![];
    varint(n, &mut v);
    v.len() as u64
}

/// A length-delimited field's header (wire type 2).
fn header(field: u64, len: u64, out: &mut Vec<u8>) {
    varint(field << 3 | 2, out);
    varint(len, out);
}

/// One TensorProto up to raw_data's bytes (its header included), and the whole TensorProto's length.
fn tensor_head(t: &Tensor) -> (Vec<u8>, u64) {
    let mut b = vec![];
    for &d in &t.dims {
        varint(1 << 3, &mut b);
        varint(d, &mut b);
    }
    varint(2 << 3, &mut b);
    varint(1, &mut b);
    header(8, t.name.len() as u64, &mut b);
    b.extend_from_slice(t.name.as_bytes());
    let raw = t.count() * 4;
    header(9, raw, &mut b);
    let len = b.len() as u64 + raw;
    (b, len)
}

/// `progress(stage, done, total)`, in bytes; false stops the build.
pub type Progress<'a> = &'a mut dyn FnMut(&str, u64, u64) -> bool;

/// The error of a build its progress stopped.
pub const STOPPED: &str = "Stopped.";

fn io(p: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", p.display())
}

fn hex(h: sha2::Sha256) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The checkpoint is the pinned file: its size first (cheap), then its sha256 (`progress`'s stage "checking").
pub fn check_ckpt(model: &OwnModel, ckpt: &Path, progress: Progress) -> Result<(), String> {
    let size = std::fs::metadata(ckpt).map_err(|e| format!("{}: {e}", ckpt.display()))?.len();
    let wrong = |what: &str| {
        format!("{} isn't the {} this app accepts ({} bytes, sha256 {}): its {what} differs",
                ckpt.display(), model.ckpt_name, model.ckpt_size, model.ckpt_sha256)
    };
    if size != model.ckpt_size {
        return Err(wrong("size"));
    }
    let mut f = std::fs::File::open(ckpt).map_err(|e| format!("{}: {e}", ckpt.display()))?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 4 << 20];
    let mut done = 0;
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("{}: {e}", ckpt.display()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        done += n as u64;
        if !progress("checking", done, size) {
            return Err(STOPPED.into());
        }
    }
    if hex(h) != model.ckpt_sha256 {
        return Err(wrong("sha256"));
    }
    Ok(())
}

/// The full model in `models/<folder>/` (onnx + sidecar), written from the shipped graph in `graph_dir` and the
/// user's checkpoint, which is checked first. Writes `<onnx>.part` and renames it once its sha256 is the pinned one.
/// `progress`'s stages: "checking" (the checkpoint's sha256), then "writing". Stopped or failed: nothing is left,
/// and a model built before stays.
pub fn build(model: &OwnModel, ckpt: &Path, graph_dir: &Path, models: &Path, progress: Progress) -> Result<PathBuf, String> {
    let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    let map = parse_map(&String::from_utf8_lossy(&read(&graph_dir.join("sw.map.tsv"))?))?;
    if map.ckpt_sha256 != model.ckpt_sha256 || map.ckpt_size != model.ckpt_size
        || map.onnx_sha256 != model.onnx_sha256 || map.onnx_size != model.onnx_size {
        return Err(format!("{}: its pins aren't this app's (a mixed-up install?)", graph_dir.display()));
    }
    let graph_file = read(&graph_dir.join("sw.graph.onnx"))?;
    let sidecar = read(&graph_dir.join("sw.json"))?;
    let (at, glen) = (map.graph_at as usize, map.graph_len as usize);
    let mut gh = vec![];
    header(7, map.graph_len, &mut gh);
    if at < gh.len() || at + glen != graph_file.len() || graph_file[at - gh.len()..at] != gh[..] {
        return Err(format!("{}: sw.graph.onnx doesn't match sw.map.tsv", graph_dir.display()));
    }
    for t in &map.tensors {
        if t.offset + t.count() * 4 > model.ckpt_size {
            return Err(format!("sw.map.tsv: {} lies past the checkpoint's end", t.name));
        }
    }
    check_ckpt(model, ckpt, progress)?;

    let dir = models.join(model.folder);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let dest = dir.join(model.onnx);
    let part = dir.join(format!("{}.part", model.onnx));
    let r = write(model, &map, &graph_file[..at - gh.len()], &graph_file[at..], ckpt, &part, progress);
    if let Err(e) = r {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::write(dir.join("sw.json"), &sidecar).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::fs::rename(&part, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(dest)
}

fn write(model: &OwnModel, map: &Map, head: &[u8], graph: &[u8], ckpt: &Path, part: &Path,
         progress: Progress) -> Result<(), String> {
    let heads: Vec<(Vec<u8>, u64)> = map.tensors.iter().map(tensor_head).collect();
    let inits: u64 = heads.iter().map(|(_, len)| 1 + varint_len(*len) + len).sum();
    let body = graph.len() as u64 + inits;
    let mut src = std::fs::File::open(ckpt).map_err(io(ckpt))?;
    let mut out = std::io::BufWriter::with_capacity(4 << 20, std::fs::File::create(part).map_err(io(part))?);
    let mut h = sha2::Sha256::new();
    let mut put = |b: &[u8], out: &mut std::io::BufWriter<std::fs::File>| -> Result<(), String> {
        h.update(b);
        out.write_all(b).map_err(io(part))
    };
    let mut gh = vec![];
    header(7, body, &mut gh);
    put(head, &mut out)?;
    put(&gh, &mut out)?;
    put(graph, &mut out)?;
    let total = head.len() as u64 + gh.len() as u64 + body;
    let mut done = total - inits;
    let (mut raw, mut tr) = (vec![], vec![]);
    for (t, (th, len)) in map.tensors.iter().zip(&heads) {
        let mut fh = vec![];
        header(5, *len, &mut fh);
        put(&fh, &mut out)?;
        put(th, &mut out)?;
        raw.resize((t.count() * 4) as usize, 0);
        src.seek(SeekFrom::Start(t.offset)).map_err(io(ckpt))?;
        src.read_exact(&mut raw).map_err(io(ckpt))?;
        if t.transposed {
            transpose(&raw, t.dims[0] as usize, t.dims[1] as usize, &mut tr);
            put(&tr, &mut out)?;
        } else {
            put(&raw, &mut out)?;
        }
        done += fh.len() as u64 + len;
        if !progress("writing", done, total) {
            return Err(STOPPED.into());
        }
    }
    out.flush().map_err(io(part))?;
    drop(out);
    let got = hex(h);
    if total != model.onnx_size || got != model.onnx_sha256 {
        return Err(format!("the model written from {} isn't the expected one ({total} bytes, sha256 {got}; want {} \
                            bytes, {})", ckpt.display(), model.onnx_size, model.onnx_sha256));
    }
    Ok(())
}

/// `src` holds a [cols, rows] float32 matrix (row-major); `out` gets it as [rows, cols].
fn transpose(src: &[u8], rows: usize, cols: usize, out: &mut Vec<u8>) {
    out.resize(src.len(), 0);
    for i in 0..rows {
        for j in 0..cols {
            let s = (j * rows + i) * 4;
            let d = (i * cols + j) * 4;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
}

/// The finished model is in `models/<folder>/` (sizes only: cheap; the build checked its sha256).
pub fn built(model: &OwnModel, models: &Path) -> Option<PathBuf> {
    let p = models.join(model.folder).join(model.onnx);
    let ok = std::fs::metadata(&p).map(|m| m.len() == model.onnx_size).unwrap_or(false)
        && models.join(model.folder).join("sw.json").is_file();
    ok.then_some(p)
}

/// Deletes the built model (and a `.part` a killed build left): its own files only, and the folder once it's empty,
/// so a checkpoint someone put in there stays. Gives the bytes freed, None when there was nothing.
pub fn remove(model: &OwnModel, models: &Path) -> Result<Option<u64>, String> {
    let dir = models.join(model.folder);
    let mut freed = None;
    for f in [model.onnx.to_string(), format!("{}.part", model.onnx), "sw.json".into()] {
        let p = dir.join(f);
        let Ok(md) = std::fs::metadata(&p) else { continue };
        std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        freed = Some(freed.unwrap_or(0) + md.len());
    }
    let _ = std::fs::remove_dir(&dir);
    Ok(freed)
}

/// The app's tests' stand-in for SW: a made-up graph folder whose map's header gives the pins (a few hundred bytes).
pub fn stand_in(graph_dir: &Path) -> Result<OwnModel, String> {
    let p = graph_dir.join("sw.map.tsv");
    let m = parse_map(&std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?)?;
    Ok(OwnModel {
        ckpt_size: m.ckpt_size,
        ckpt_sha256: m.ckpt_sha256.leak(),
        onnx_size: m.onnx_size,
        onnx_sha256: m.onnx_sha256.leak(),
        ..SW
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up checkpoint, graph and map for `model`'s pins, with the finished file's expected bytes.
    fn fixture(dir: &Path) -> (OwnModel, Vec<u8>) {
        // "checkpoint": junk, then a 2x3 matrix stored transposed ([3, 2]), then a 4-vector
        let mut ck = b"PK-ish junk".to_vec();
        let m_at = ck.len();
        for v in [1f32, 4., 2., 5., 3., 6.] {
            ck.extend_from_slice(&v.to_le_bytes());
        }
        let v_at = ck.len();
        for v in [7f32, 8., 9., 10.] {
            ck.extend_from_slice(&v.to_le_bytes());
        }
        let graph = b"\x0a\x03abc".to_vec(); // any bytes: the builder copies them
        let head = b"\x08\x08\x3a".to_vec(); // ir_version 8, then field 7's tag (its length follows)
        let mut gfile = head.clone();
        gfile.push(graph.len() as u8);
        gfile.extend_from_slice(&graph);
        // the expected finished file, written out by hand
        let tp = |name: &str, dims: &[u8], data: &[f32]| {
            let mut b = vec![];
            for d in dims {
                b.extend_from_slice(&[0x08, *d]);
            }
            b.extend_from_slice(&[0x10, 0x01, 0x42, name.len() as u8]);
            b.extend_from_slice(name.as_bytes());
            b.extend_from_slice(&[0x4a, (data.len() * 4) as u8]);
            for v in data {
                b.extend_from_slice(&v.to_le_bytes());
            }
            let mut f = vec![0x2a, b.len() as u8];
            f.extend(b);
            f
        };
        let mut inits = tp("w", &[2, 3], &[1., 2., 3., 4., 5., 6.]);
        inits.extend(tp("b", &[4], &[7., 8., 9., 10.]));
        let mut want = b"\x08\x08\x3a".to_vec();
        want.push((graph.len() + inits.len()) as u8);
        want.extend_from_slice(&graph);
        want.extend(inits);
        let sha = |b: &[u8]| hex(sha2::Sha256::new_with_prefix(b));
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let model = OwnModel {
            key: "sw", name: "test", ckpt_name: "test.ckpt", ckpt_size: ck.len() as u64,
            ckpt_sha256: leak(sha(&ck)), url: "", source: "", folder: "sw-own-1", onnx: "sw.onnx",
            onnx_size: want.len() as u64, onnx_sha256: leak(sha(&want)), coreml_mb: 0,
        };
        let map = format!(
            "# test\n#ckpt_size\t{}\n#ckpt_sha256\t{}\n#graph_at\t{}\n#graph_len\t{}\n#onnx_size\t{}\n#onnx_sha256\t{}\n\
             w\t2,3\t{m_at}\tT\nb\t4\t{v_at}\t-\n",
            ck.len(), model.ckpt_sha256, head.len() + 1, graph.len(), want.len(), model.onnx_sha256);
        let g = dir.join("graph");
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join("sw.map.tsv"), map).unwrap();
        std::fs::write(g.join("sw.graph.onnx"), gfile).unwrap();
        std::fs::write(g.join("sw.json"), "{}").unwrap();
        std::fs::write(dir.join("test.ckpt"), ck).unwrap();
        (model, want)
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("own_model_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn builds_the_expected_bytes() {
        let d = tmp("ok");
        let (model, want) = fixture(&d);
        let mut stages = vec![];
        let p = build(&model, &d.join("test.ckpt"), &d.join("graph"), &d.join("models"),
                      &mut |s, done, n| { stages.push((s.to_string(), done, n)); true }).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), want);
        assert!(built(&model, &d.join("models")).is_some());
        assert!(!d.join("models/sw-own-1/sw.onnx.part").exists());
        assert_eq!(stages.last().unwrap(), &("writing".to_string(), want.len() as u64, want.len() as u64));
        assert!(stages.iter().any(|s| s.0 == "checking"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn refuses_another_file_and_leaves_nothing() {
        let d = tmp("wrong");
        let (model, _) = fixture(&d);
        let ck = d.join("test.ckpt");
        let mut b = std::fs::read(&ck).unwrap();
        b[0] ^= 1; // same size, other bytes
        std::fs::write(&ck, &b).unwrap();
        let e = build(&model, &ck, &d.join("graph"), &d.join("models"), &mut |_, _, _| true).unwrap_err();
        assert!(e.contains("sha256 differs"), "{e}");
        b.push(0);
        std::fs::write(&ck, &b).unwrap();
        let e = build(&model, &ck, &d.join("graph"), &d.join("models"), &mut |_, _, _| true).unwrap_err();
        assert!(e.contains("size differs"), "{e}");
        assert!(built(&model, &d.join("models")).is_none());
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Stopped while the checkpoint is checked or the model written: nothing half-done, a model built before stays.
    #[test]
    fn stopped_and_removed() {
        let d = tmp("stop");
        let (model, want) = fixture(&d);
        let (ck, g, models) = (d.join("test.ckpt"), d.join("graph"), d.join("models"));
        for at in ["checking", "writing"] {
            let e = build(&model, &ck, &g, &models, &mut |s, _, _| s != at).unwrap_err();
            assert_eq!(e, STOPPED);
            assert!(built(&model, &models).is_none() && !models.join("sw-own-1/sw.onnx.part").exists());
        }
        let p = build(&model, &ck, &g, &models, &mut |_, _, _| true).unwrap();
        build(&model, &ck, &g, &models, &mut |s, _, _| s != "writing").unwrap_err();
        assert_eq!(std::fs::read(&p).unwrap(), want);

        std::fs::write(models.join("sw-own-1/mine.ckpt"), "kept").unwrap();
        assert_eq!(remove(&model, &models).unwrap(), Some(want.len() as u64 + 2));
        assert!(built(&model, &models).is_none() && models.join("sw-own-1/mine.ckpt").is_file());
        std::fs::remove_file(models.join("sw-own-1/mine.ckpt")).unwrap();
        assert_eq!(remove(&model, &models).unwrap(), None);
        assert!(!models.join("sw-own-1").exists() && ck.is_file());
        let s = stand_in(&g).unwrap();
        assert_eq!((s.ckpt_size, s.ckpt_sha256, s.onnx_sha256, s.key), (model.ckpt_size, model.ckpt_sha256, model.onnx_sha256, "sw"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_wrong_map_is_caught_by_the_finished_sha() {
        let d = tmp("map");
        let (model, _) = fixture(&d);
        let m = d.join("graph/sw.map.tsv");
        let t = std::fs::read_to_string(&m).unwrap().replace("\tT\n", "\t-\n"); // forget the transpose
        std::fs::write(&m, t).unwrap();
        let e = build(&model, &d.join("test.ckpt"), &d.join("graph"), &d.join("models"), &mut |_, _, _| true)
            .unwrap_err();
        assert!(e.contains("isn't the expected one"), "{e}");
        assert!(!d.join("models/sw-own-1/sw.onnx.part").exists() && !d.join("models/sw-own-1/sw.onnx").exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_shipped_map_matches_the_pins() {
        let res = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/stems/sw-own-1");
        let map = parse_map(&std::fs::read_to_string(res.join("sw.map.tsv")).unwrap()).unwrap();
        assert_eq!((map.ckpt_size, map.ckpt_sha256.as_str()), (SW.ckpt_size, SW.ckpt_sha256));
        assert_eq!((map.onnx_size, map.onnx_sha256.as_str()), (SW.onnx_size, SW.onnx_sha256));
        assert_eq!(map.tensors.len(), 1916);
        let g = std::fs::metadata(res.join("sw.graph.onnx")).unwrap().len();
        assert_eq!(map.graph_at + map.graph_len, g);
        let weights: u64 = map.tensors.iter().map(|t| t.count() * 4).sum();
        assert!(weights < SW.onnx_size && map.tensors.iter().all(|t| t.offset + t.count() * 4 <= SW.ckpt_size));
    }

    /// The real thing: SW_CKPT=path/to/BS-Rofo-SW-Fixed.ckpt cargo test -p library --release own_model -- --ignored
    #[test]
    #[ignore]
    fn builds_sw_from_the_real_checkpoint() {
        let ck = PathBuf::from(std::env::var("SW_CKPT").expect("SW_CKPT"));
        let res = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/stems/sw-own-1");
        // SW_OUT: build into that models folder and keep it (for stage checks); else a temp folder, removed
        let keep = std::env::var_os("SW_OUT").map(PathBuf::from);
        let d = keep.clone().unwrap_or_else(|| tmp("real"));
        let t = std::time::Instant::now();
        let p = build(&SW, &ck, &res, &d, &mut |_, _, _| true).unwrap();
        eprintln!("built {} in {:.1} s", p.display(), t.elapsed().as_secs_f64());
        assert_eq!(crate::model_files::sha256_file(&p).unwrap(), SW.onnx_sha256);
        if keep.is_none() {
            std::fs::remove_dir_all(d).unwrap();
        }
    }
}
