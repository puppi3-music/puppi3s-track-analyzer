//! The stems cache (2.1, Phase 3; docs/notes/stems.md "The stems cache"): a track's stems made once, kept losslessly,
//! read by every export. One folder per entry, `<root>/<id[..2]>/<id>/`: each stem as float WavPack at the source's
//! own rate (`audio::write_wavpack`), `entry.json` (what made it, the rate, the length, the bytes) and `used` (its
//! time is the last read: the least recently used goes first when the cache is over its limit).
//!
//! - **Key** (`Key::id`): the audio payload's hash (`audio::audio_bytes`: the same after a tag edit or a move), the
//!   model and its file's SHA-1 (a new export is a new entry), the overlap and whether the stems were added up.
//! - **Exact sum**: stems are stored on the 2^-23 grid (24-bit float steps) and the last one takes what the others
//!   leave, so a source on that grid (16- or 24-bit PCM, FLAC) is their sum to the bit; a lossy source within 2^-24.
//!   WavPack compresses grid values well (~45 MB per minute for four stems).
//! - **Never half-written**: an entry is written into `<id>.part-<pid>-<n>` and renamed; `entries` and `has` ignore
//!   those.
//! - **Time**: sample i of a stem is sample i of `audio::decode`'s output (Traktor's time = that + grids::audio_offset,
//!   as loop parts already count it), its length the decoded length; a mono file is separated as both channels.
//!
//! `make` runs a separator (crates/separate) over a track into the cache, a block at a time as the chunks finish, so
//! memory holds the track and not its stems.

pub mod export;
pub mod stemfile;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;
use store::pyjson::{self, Json};

/// What an entry was made from and how; `id` names its folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    /// SHA-1 of the audio payload (`audio::audio_bytes`), lowercase hex
    pub audio: String,
    /// The model's id, e.g. "scformer", "subroformer-p", "sw"
    pub model: String,
    /// The model file's pinned sha256 (or another hash naming that file's bytes)
    pub model_sha: String,
    /// Chunks per window (overlap-add)
    pub overlap: u32,
    /// The add-up step was on (the stems sum to the track)
    pub add_up: bool,
}

impl Key {
    /// The entry's folder name: SHA-1 of every field, versioned ("stems-1") so a change of layout starts afresh.
    pub fn id(&self) -> String {
        let k = format!("stems-1|{}|{}|{}|{}|{}", self.audio, self.model, self.model_sha, self.overlap, self.add_up);
        sha1_smol::Sha1::from(k.as_bytes()).digest().to_string()
    }
}

/// An entry as `entry.json` describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub key: Key,
    /// The stems' names, in the model's order (their files: `<name>.wv`)
    pub stems: Vec<String>,
    /// The source's own rate, at which they're stored
    pub rate: u32,
    /// Samples per channel
    pub samples: usize,
    /// The files' bytes together
    pub bytes: u64,
    /// When it was made (seconds since 1970)
    pub made: u64,
}

/// One entry found on disk, for the size, the limit and Clear.
#[derive(Clone, Debug)]
pub struct Listed {
    pub id: String,
    pub dir: PathBuf,
    pub bytes: u64,
    /// The last read (or the making)
    pub used: SystemTime,
}

/// A stereo stem: left, right.
pub type Stereo = [Vec<f32>; 2];

/// `x` on the 2^-23 grid (24-bit float steps). Exact: scaling by a power of two and rounding change nothing else.
pub fn grid(x: f32) -> f32 {
    (x * 8_388_608.0).round() / 8_388_608.0
}

/// The stems on the 2^-23 grid, the last one taking what the others leave of `mix`: their sum is `mix` to the bit when
/// `mix` is on the grid (PCM up to 24 bits), else within 2^-24 a sample. Each stem as long as `mix`.
pub fn on_grid(stems: &mut [Stereo], mix: [&[f32]; 2]) {
    let Some((last, rest)) = stems.split_last_mut() else { return };
    for s in rest.iter_mut() {
        for c in s.iter_mut() {
            c.iter_mut().for_each(|v| *v = grid(*v));
        }
    }
    for ch in 0..2 {
        for i in 0..mix[ch].len() {
            let others: f64 = rest.iter().map(|s| s[ch][i] as f64).sum();
            last[ch][i] = grid((mix[ch][i] as f64 - others) as f32);
        }
    }
}

/// The cache in one folder (the data folder's `stems/` unless the user picked another).
#[derive(Clone, Debug)]
pub struct Cache {
    pub root: PathBuf,
}

/// Each write's own `.part` folder: the process and a count (jobs run in threads of one process).
fn part_name(id: &str) -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    format!("{id}.part-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

/// audio-ids.json is read and written under this lock (jobs run in threads of one process).
static MEMO: Mutex<()> = Mutex::new(());

/// A file's name as remembered, and its size and modification time (ns).
fn stamp(path: &Path) -> Result<(String, (i64, i64)), String> {
    let md = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mtime = md.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as i64);
    Ok((path.to_string_lossy().into_owned(), (md.len() as i64, mtime)))
}

fn load_memo(memo: &Path) -> Vec<(String, Json)> {
    match std::fs::read_to_string(memo).ok().and_then(|t| pyjson::loads(&t).ok()) {
        Some(Json::Object(v)) => v,
        _ => vec![],
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn obj(v: Vec<(&str, Json)>) -> Json {
    Json::Object(v.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn field<'a>(j: &'a Json, k: &str) -> Option<&'a Json> {
    match j {
        Json::Object(v) => v.iter().find(|(n, _)| n == k).map(|(_, v)| v),
        _ => None,
    }
}

fn text(j: &Json, k: &str) -> Option<String> {
    match field(j, k)? {
        Json::Str(s) => Some(s.clone()),
        _ => None,
    }
}

fn int(j: &Json, k: &str) -> Option<i64> {
    match field(j, k)? {
        Json::Int(i) => Some(*i),
        _ => None,
    }
}

fn entry_json(e: &Entry) -> Json {
    obj(vec![
        ("id", Json::Str(e.id.clone())),
        ("audio", Json::Str(e.key.audio.clone())),
        ("model", Json::Str(e.key.model.clone())),
        ("model_sha", Json::Str(e.key.model_sha.clone())),
        ("overlap", Json::Int(e.key.overlap as i64)),
        ("add_up", Json::Bool(e.key.add_up)),
        ("stems", Json::List(e.stems.iter().map(|s| Json::Str(s.clone())).collect())),
        ("rate", Json::Int(e.rate as i64)),
        ("samples", Json::Int(e.samples as i64)),
        ("bytes", Json::Int(e.bytes as i64)),
        ("made", Json::Int(e.made as i64)),
    ])
}

fn parse_entry(j: &Json) -> Option<Entry> {
    let stems = match field(j, "stems")? {
        Json::List(v) => v.iter().map(|s| if let Json::Str(s) = s { Some(s.clone()) } else { None }).collect::<Option<Vec<_>>>()?,
        _ => return None,
    };
    Some(Entry {
        id: text(j, "id")?,
        key: Key {
            audio: text(j, "audio")?,
            model: text(j, "model")?,
            model_sha: text(j, "model_sha")?,
            overlap: int(j, "overlap")? as u32,
            add_up: matches!(field(j, "add_up")?, Json::Bool(true)),
        },
        stems,
        rate: int(j, "rate")? as u32,
        samples: int(j, "samples")? as usize,
        bytes: int(j, "bytes")? as u64,
        made: int(j, "made")? as u64,
    })
}

/// The bytes the files under `p` take; 0 when it isn't there.
fn dir_bytes(p: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(p) else { return 0 };
    if !m.is_dir() {
        return m.len();
    }
    std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| dir_bytes(&e.path())).sum()
}

fn touch(p: &Path) {
    if let Ok(f) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(p) {
        let _ = f.set_modified(SystemTime::now());
    }
}

impl Cache {
    pub fn new(root: impl Into<PathBuf>) -> Cache {
        Cache { root: root.into() }
    }

    fn dir(&self, id: &str) -> PathBuf {
        self.root.join(&id[..2]).join(id)
    }

    /// Entry `id` is whole here: its entry.json names it and every stem's file is there.
    fn whole(&self, id: &str) -> bool {
        let dir = self.dir(id);
        let e = std::fs::read_to_string(dir.join("entry.json")).ok().and_then(|t| pyjson::loads(&t).ok()).and_then(|j| parse_entry(&j));
        e.is_some_and(|e| e.id == id && e.stems.iter().all(|s| dir.join(format!("{s}.wv")).is_file()))
    }

    /// The entry for `key` when it's whole (entry.json and every stem's file there), else None.
    pub fn has(&self, key: &Key) -> Option<Entry> {
        let dir = self.dir(&key.id());
        let e = parse_entry(&pyjson::loads(&std::fs::read_to_string(dir.join("entry.json")).ok()?).ok()?)?;
        (e.key == *key && e.stems.iter().all(|s| dir.join(format!("{s}.wv")).is_file())).then_some(e)
    }

    /// The stems of `key`'s entry, decoded, in its order (and the entry marked as used now).
    pub fn read(&self, key: &Key) -> Result<(Entry, Vec<Stereo>), String> {
        let e = self.has(key).ok_or("these stems aren't in the cache")?;
        let dir = self.dir(&e.id);
        let mut out = Vec::with_capacity(e.stems.len());
        for s in &e.stems {
            let d = audio::decode(&dir.join(format!("{s}.wv"))).map_err(|x| format!("{s}: {x}"))?;
            let (l, r): (Vec<f32>, Vec<f32>) = d.stereo.chunks_exact(2).map(|p| (p[0], p[1])).unzip();
            if l.len() != e.samples || d.sample_rate != e.rate {
                return Err(format!("{s}: {} samples at {} Hz, {} at {} expected", l.len(), d.sample_rate, e.samples, e.rate));
            }
            out.push([l, r]);
        }
        touch(&dir.join("used"));
        Ok((e, out))
    }

    /// Keeps `stems` (named `names`, each as long as the others, at `rate`) as `key`'s entry (`writer` in one go).
    pub fn put(&self, key: &Key, names: &[String], stems: &[Stereo], rate: u32, limit: Option<u64>) -> Result<Entry, String> {
        let mut w = self.writer(key, names, rate)?;
        w.push(stems)?;
        w.finish(limit)
    }

    /// Starts `key`'s entry: stems named `names` at `rate`, pushed a block at a time (`Writer`).
    pub fn writer(&self, key: &Key, names: &[String], rate: u32) -> Result<Writer<'_>, String> {
        if names.is_empty() {
            return Err("no stems".into());
        }
        let id = key.id();
        let dir = self.dir(&id);
        let part = dir.with_file_name(part_name(&id));
        std::fs::create_dir_all(&part).map_err(|e| format!("{}: {e}", part.display()))?;
        let mut w = Writer {
            cache: self,
            entry: Entry { id, key: key.clone(), stems: names.to_vec(), rate, samples: 0, bytes: 0, made: 0 },
            files: vec![],
            part,
            dir,
            done: false,
        };
        for n in names {
            let f = audio::WavPack::create(&w.part.join(format!("{n}.wv")), rate).map_err(|e| format!("{n}: {e}"))?;
            w.files.push(f);
        }
        Ok(w)
    }

    /// The audio payload's SHA-1 (`audio::audio_bytes`: tags and cover art aren't in it), remembered by path, size and
    /// modification time in `<root>/audio-ids.json`: a file is read for it once, and again when it changes.
    pub fn audio_id(&self, path: &Path) -> Result<String, String> {
        if let Some(id) = self.known_audio_id(path) {
            return Ok(id);
        }
        let (name, stamp) = stamp(path)?;
        let mut h = sha1_smol::Sha1::new();
        audio::audio_bytes(path, &mut |b| h.update(b)).map_err(|e| format!("{}: {e}", path.display()))?;
        let id = h.digest().to_string();
        let _g = MEMO.lock().unwrap_or_else(|e| e.into_inner());
        let memo = self.root.join("audio-ids.json");
        let mut all = load_memo(&memo);
        all.retain(|(k, _)| *k != name);
        all.push((name, Json::List(vec![Json::Int(stamp.0), Json::Int(stamp.1), Json::Str(id.clone())])));
        std::fs::create_dir_all(&self.root).map_err(|e| format!("{}: {e}", self.root.display()))?;
        let tmp = memo.with_file_name(part_name("audio-ids.json"));
        std::fs::write(&tmp, pyjson::dumps(&Json::Object(all))).and_then(|_| std::fs::rename(&tmp, &memo)).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", memo.display())
        })?;
        Ok(id)
    }

    /// The audio id remembered for `path` when the file is unchanged since; None otherwise (nothing is read: a track
    /// whose stems were never made has none, and costs a look at one small file).
    pub fn known_audio_id(&self, path: &Path) -> Option<String> {
        let (name, stamp) = stamp(path).ok()?;
        let _g = MEMO.lock().unwrap_or_else(|e| e.into_inner());
        let all = load_memo(&self.root.join("audio-ids.json"));
        match all.iter().find(|(k, _)| *k == name) {
            Some((_, Json::List(v))) => match &v[..] {
                [Json::Int(s), Json::Int(t), Json::Str(id)] if (*s, *t) == stamp => Some(id.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The audio id of a file whose id was remembered before: `known_audio_id`, and when the file has changed since (a
    /// tag written, a date touched) it's read again for its id, once: the same audio still has its stems. None for a
    /// path never remembered (nothing is read), or a file that can't be read.
    pub fn remembered_audio_id(&self, path: &Path) -> Option<String> {
        if let Some(id) = self.known_audio_id(path) {
            return Some(id);
        }
        let name = path.to_string_lossy();
        let before = {
            let _g = MEMO.lock().unwrap_or_else(|e| e.into_inner());
            load_memo(&self.root.join("audio-ids.json")).iter().any(|(k, _)| *k == name)
        };
        if before { self.audio_id(path).ok() } else { None }
    }

    /// A stem's file in an entry.
    pub fn stem_file(&self, e: &Entry, stem: &str) -> PathBuf {
        self.dir(&e.id).join(format!("{stem}.wv"))
    }

    /// The entry counts as used now (read another way than `read`, e.g. a stem at a time).
    pub fn mark_used(&self, e: &Entry) {
        touch(&self.dir(&e.id).join("used"));
    }

    /// Every whole entry, least recently used first. A `.part` folder older than a day (a write that was stopped) is
    /// removed on the way.
    pub fn entries(&self) -> Vec<Listed> {
        let mut out = vec![];
        let day = std::time::Duration::from_secs(86_400);
        for sub in std::fs::read_dir(&self.root).into_iter().flatten().flatten() {
            for e in std::fs::read_dir(sub.path()).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let p = e.path();
                if name.contains(".part-") {
                    let old = p.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > day);
                    if old {
                        let _ = std::fs::remove_dir_all(&p);
                    }
                    continue;
                }
                if !p.join("entry.json").is_file() {
                    continue;
                }
                let used = p.join("used").metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
                out.push(Listed { id: name, bytes: dir_bytes(&p), dir: p, used });
            }
        }
        out.sort_by_key(|l| l.used);
        out
    }

    /// The bytes the cache takes.
    pub fn bytes(&self) -> u64 {
        dir_bytes(&self.root)
    }

    /// Removes the least recently used entries but `keep` until the cache is at most `limit` bytes; their ids.
    pub fn evict(&self, limit: u64, keep: &str) -> Vec<String> {
        let all = self.entries();
        let mut total: u64 = all.iter().map(|l| l.bytes).sum();
        let mut gone = vec![];
        for l in all {
            if total <= limit {
                break;
            }
            if l.id == keep {
                continue;
            }
            if std::fs::remove_dir_all(&l.dir).is_ok() {
                total = total.saturating_sub(l.bytes);
                gone.push(l.id);
            }
        }
        gone
    }

    /// Removes `key`'s entry; whether there was one.
    pub fn remove(&self, key: &Key) -> bool {
        std::fs::remove_dir_all(self.dir(&key.id())).is_ok()
    }

    /// Removes every entry (the folder and the remembered audio ids stay); the bytes freed.
    pub fn clear(&self) -> u64 {
        let n = self.bytes();
        for sub in std::fs::read_dir(&self.root).into_iter().flatten().flatten() {
            if sub.path().is_dir() {
                let _ = std::fs::remove_dir_all(sub.path());
            }
        }
        n.saturating_sub(self.bytes())
    }

    /// The cache moved to `to` (an empty or missing folder, e.g. on another drive, or one a move that stopped halfway
    /// left: a stems cache's folders only): entry by entry, each renamed or else copied and checked by size before the
    /// original goes, so a stop halfway leaves every entry whole in one place or the other, and the same move again
    /// takes the rest (an entry already whole there isn't copied again).
    pub fn move_to(&self, to: &Path) -> Result<Cache, String> {
        // never into itself or a folder inside it (or around it): its entries would count as moved and be deleted
        let real = |p: &Path| p.ancestors().find_map(|a| std::fs::canonicalize(a).ok().map(|c| c.join(p.strip_prefix(a).unwrap_or(p))));
        if let (Some(a), Some(b)) = (real(&self.root), real(to))
            && (a.starts_with(&b) || b.starts_with(&a))
        {
            return Err(format!("{} and {} are inside each other", self.root.display(), to.display()));
        }
        if std::fs::read_dir(to).is_ok_and(|d| d.flatten().any(|e| !cache_layout(&e))) {
            return Err(format!("{} isn't empty", to.display()));
        }
        let dest = Cache::new(to);
        for l in self.entries() {
            let target = dest.dir(&l.id);
            if dest.whole(&l.id) {
                let _ = std::fs::remove_dir_all(&l.dir);
                continue;
            }
            // what a stopped copy left under the entry's own name (not whole) would refuse the rename
            let _ = std::fs::remove_dir_all(&target);
            std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| format!("{}: {e}", to.display()))?;
            if std::fs::rename(&l.dir, &target).is_ok() {
                continue;
            }
            let part = target.with_file_name(part_name(&l.id));
            copy_dir(&l.dir, &part).map_err(|e| format!("{}: {e}", part.display()))?;
            if dir_bytes(&part) != l.bytes {
                let _ = std::fs::remove_dir_all(&part);
                return Err(format!("{}: the copy came out a different size", l.id));
            }
            std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_dir_all(&l.dir);
        }
        let memo = self.root.join("audio-ids.json");
        if memo.is_file() && std::fs::rename(&memo, to.join("audio-ids.json")).is_err() {
            let _ = std::fs::copy(&memo, to.join("audio-ids.json")).map(|_| std::fs::remove_file(&memo));
        }
        for sub in std::fs::read_dir(&self.root).into_iter().flatten().flatten() {
            let _ = std::fs::remove_dir(sub.path());
        }
        Ok(dest)
    }
}

/// An entry being written (`Cache::writer`): each stem's file grows as blocks come; `finish` renames the folder into
/// place. Dropped unfinished (an error, a cancel), its folder goes.
pub struct Writer<'a> {
    cache: &'a Cache,
    entry: Entry,
    files: Vec<audio::WavPack>,
    part: PathBuf,
    dir: PathBuf,
    done: bool,
}

impl Writer<'_> {
    /// The next samples of every stem, in the names' order: [stem][channel][sample], all one length.
    pub fn push(&mut self, block: &[Stereo]) -> Result<(), String> {
        if block.len() != self.files.len() {
            return Err(format!("{} stems, {} expected", block.len(), self.files.len()));
        }
        let k = block[0][0].len();
        if block.iter().any(|s| s[0].len() != k || s[1].len() != k) {
            return Err("the stems differ in length".into());
        }
        for ((f, s), n) in self.files.iter_mut().zip(block).zip(&self.entry.stems) {
            f.push(&s[0], &s[1]).map_err(|e| format!("{n}: {e}"))?;
        }
        self.entry.samples += k;
        Ok(())
    }

    /// The files closed, `entry.json` written and the folder renamed into place (replacing one that's there). Then,
    /// with `limit`, the least recently used other entries go until the cache fits (this one stays even if it alone is
    /// over).
    pub fn finish(mut self, limit: Option<u64>) -> Result<Entry, String> {
        for (f, n) in std::mem::take(&mut self.files).into_iter().zip(&self.entry.stems) {
            f.finish().map_err(|e| format!("{n}: {e}"))?;
        }
        self.entry.made = now_secs();
        self.entry.bytes = dir_bytes(&self.part);
        std::fs::write(self.part.join("entry.json"), pyjson::dumps(&entry_json(&self.entry))).map_err(|x| x.to_string())?;
        touch(&self.part.join("used"));
        let _ = std::fs::remove_dir_all(&self.dir);
        std::fs::rename(&self.part, &self.dir).map_err(|x| format!("{}: {x}", self.dir.display()))?;
        self.done = true;
        if let Some(limit) = limit {
            self.cache.evict(limit, &self.entry.id);
        }
        Ok(self.entry.clone())
    }
}

impl Drop for Writer<'_> {
    fn drop(&mut self) {
        if !self.done {
            self.files.clear();
            let _ = std::fs::remove_dir_all(&self.part);
        }
    }
}

/// The key `make` would store `path`'s stems under with a model of this sidecar (whose file is `model_sha`) and
/// `opt`: known without opening the model.
pub fn key(cache: &Cache, path: &Path, sidecar: &separate::Sidecar, model_sha: &str, opt: &separate::Options) -> Result<Key, String> {
    Ok(Key {
        audio: cache.audio_id(path)?,
        model: sidecar.model.clone(),
        model_sha: model_sha.into(),
        overlap: opt.overlap.unwrap_or(sidecar.overlap) as u32,
        add_up: opt.add_up,
    })
}

/// `path`'s stems in the cache, made now with `sep` if they aren't there: the track decoded as the app decodes it
/// (`audio::decode`; mono as both channels), separated at the model's rate and brought back to the track's
/// (`Separator::separate`), each block put on the grid against the track (with the add-up step, the last stem takes the
/// rest so they sum to it) and written as it comes. `cancel` is asked before each chunk; `progress(done, chunks)`.
#[allow(clippy::too_many_arguments)]
pub fn make(
    cache: &Cache,
    path: &Path,
    sep: &separate::Separator,
    model_sha: &str,
    opt: &separate::Options,
    limit: Option<u64>,
    cancel: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Entry, String> {
    let key = key(cache, path, &sep.sidecar, model_sha, opt)?;
    if let Some(e) = cache.has(&key) {
        return Ok(e);
    }
    let d = audio::decode(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (l, r): (Vec<f32>, Vec<f32>) = d.stereo.as_chunks::<2>().0.iter().map(|c| (c[0], c[1])).unzip();
    let mix = if d.channels == 1 { [l.clone(), l] } else { [l, r] };
    let mut w = cache.writer(&key, &sep.sidecar.stems, d.sample_rate)?;
    let mut at = 0usize;
    let mut out = |mut b: Vec<Stereo>| -> Result<(), String> {
        let k = b[0][0].len();
        let m = [&mix[0][at..at + k], &mix[1][at..at + k]];
        if opt.add_up {
            on_grid(&mut b, m);
        } else {
            b.iter_mut().flat_map(|s| s.iter_mut()).flat_map(|c| c.iter_mut()).for_each(|v| *v = grid(*v));
        }
        at += k;
        w.push(&b)
    };
    sep.separate(&mix, d.sample_rate, opt, &mut out, cancel, progress)?;
    if at != mix[0].len() {
        return Err(format!("{at} samples of stems for {} of track", mix[0].len()));
    }
    w.finish(limit)
}

/// What a folder may hold and still take the cache (`Cache::move_to`): a stems cache's own (its `ab/` folders, the
/// remembered audio ids), and what Finder or Explorer put in a folder they showed.
fn cache_layout(e: &std::fs::DirEntry) -> bool {
    let name = e.file_name().to_string_lossy().into_owned();
    let sub = name.len() == 2 && name.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) && e.path().is_dir();
    sub || name.starts_with("audio-ids.json") || [".DS_Store", "Thumbs.db", "desktop.ini"].contains(&name.as_str())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()))?;
        } else {
            std::fs::copy(&p, to.join(e.file_name()))?;
            if let Ok(t) = p.metadata().and_then(|m| m.modified()) {
                let _ = std::fs::OpenOptions::new().write(true).open(to.join(e.file_name())).and_then(|f| f.set_modified(t));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("stems-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn key(audio: &str) -> Key {
        Key { audio: audio.into(), model: "scformer".into(), model_sha: "ab".repeat(20), overlap: 2, add_up: true }
    }

    /// A 16-bit-like mix and three stems that add up to it in float (as the add-up step leaves them).
    fn track(n: usize) -> (Stereo, Vec<Stereo>) {
        let q = |x: f32| (x * 32768.0).round() / 32768.0;
        let mix: Stereo = [(0..n).map(|i| q((i as f32 * 0.01).sin() * 0.8)).collect(), (0..n).map(|i| q((i as f32 * 0.003).cos() * 0.6)).collect()];
        let a: Stereo = [mix[0].iter().map(|v| v * 0.3 + 1e-7).collect(), mix[1].iter().map(|v| v * 0.5).collect()];
        let b: Stereo = [mix[0].iter().map(|v| v * 0.2).collect(), mix[1].iter().map(|v| v * 0.1 - 3e-6).collect()];
        let c: Stereo = [(0..n).map(|i| mix[0][i] - a[0][i] - b[0][i]).collect(), (0..n).map(|i| mix[1][i] - a[1][i] - b[1][i]).collect()];
        (mix, vec![a, b, c])
    }

    #[test]
    fn grid_sum_is_the_mix_to_the_bit() {
        let (mix, mut stems) = track(10_000);
        on_grid(&mut stems, [&mix[0], &mix[1]]);
        for ch in 0..2 {
            for i in 0..mix[ch].len() {
                let s: f32 = stems.iter().map(|s| s[ch][i]).sum();
                assert_eq!(s, mix[ch][i], "ch {ch} sample {i}"); // by value: -0.0 and 0.0 are the same sample
                assert!(stems.iter().all(|s| grid(s[ch][i]) == s[ch][i]));
            }
        }
    }

    #[test]
    fn keys_differ_by_every_field() {
        let k = key("aa");
        let ids: Vec<String> = [
            k.clone(),
            Key { audio: "bb".into(), ..k.clone() },
            Key { model: "sw".into(), ..k.clone() },
            Key { model_sha: "cd".repeat(20), ..k.clone() },
            Key { overlap: 4, ..k.clone() },
            Key { add_up: false, ..k.clone() },
        ]
        .iter()
        .map(Key::id)
        .collect();
        let mut u = ids.clone();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), ids.len());
        assert_eq!(k.id(), key("aa").id(), "the same key, the same folder");
    }

    /// Kept and read back bit for bit, summing to the mix; a missing stem file makes the entry absent; nothing
    /// half-written is listed; the least recently used goes first; Clear and a move keep nothing behind.
    #[test]
    fn put_read_evict_clear_move() {
        let root = temp("cache");
        let c = Cache::new(root.join("stems"));
        let names: Vec<String> = ["drums", "bass", "other"].iter().map(|s| s.to_string()).collect();
        let (mix, mut stems) = track(44_100 * 2 + 3);
        on_grid(&mut stems, [&mix[0], &mix[1]]);
        assert!(c.has(&key("aa")).is_none());
        let e = c.put(&key("aa"), &names, &stems, 44_100, None).unwrap();
        assert_eq!((e.samples, e.rate, e.stems.len()), (44_100 * 2 + 3, 44_100, 3));
        assert!(e.bytes > 0 && c.has(&key("aa")) == Some(e.clone()));
        let (got, back) = c.read(&key("aa")).unwrap();
        assert_eq!(got, e);
        for (s, b) in stems.iter().zip(&back) {
            assert!(s[0].iter().zip(&b[0]).chain(s[1].iter().zip(&b[1])).all(|(x, y)| x.to_bits() == y.to_bits()));
        }
        for i in 0..mix[0].len() {
            assert_eq!(back.iter().map(|s| s[0][i]).sum::<f32>(), mix[0][i]);
        }
        // a stopped write leaves only a .part folder: never listed, never found
        let part = c.root.join("zz").join("zzzz.part-1-0");
        std::fs::create_dir_all(&part).unwrap();
        std::fs::write(part.join("entry.json"), "{}").unwrap();
        assert_eq!(c.entries().len(), 1);
        // three entries; reading the first makes the second the least recently used
        std::thread::sleep(std::time::Duration::from_millis(20));
        c.put(&key("bb"), &names, &stems, 44_100, None).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        c.read(&key("aa")).unwrap();
        let one = e.bytes;
        let e3 = c.put(&key("cc"), &names, &stems, 44_100, Some(2 * one + one / 2)).unwrap();
        assert!(c.has(&key("bb")).is_none(), "the least recently used went");
        assert!(c.has(&key("aa")).is_some() && c.has(&key("cc")) == Some(e3));
        // a stem's file gone: not whole, so not there
        std::fs::remove_file(c.dir(&key("aa").id()).join("bass.wv")).unwrap();
        assert!(c.has(&key("aa")).is_none() && c.read(&key("aa")).is_err());
        // moved: every entry, nothing left behind
        let to = root.join("elsewhere");
        let d = c.move_to(&to).unwrap();
        assert!(d.has(&key("cc")).is_some() && c.entries().is_empty());
        assert!(d.move_to(&root.join("elsewhere")).is_err(), "not into itself");
        assert!(d.move_to(&root.join("elsewhere/inner")).is_err() && d.has(&key("cc")).is_some(), "nor inside itself");
        let other = root.join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("song.mp3"), b"x").unwrap();
        assert!(d.move_to(&other).is_err(), "not into a folder holding anything else");
        // a move that stopped halfway: one entry there whole, a stopped copy of the other under its name, Finder's
        // .DS_Store. The same move again takes the rest, nothing copied twice or lost
        let c2 = Cache::new(root.join("two"));
        c2.put(&key("dd"), &names, &stems, 44_100, None).unwrap();
        c2.put(&key("ee"), &names, &stems, 44_100, None).unwrap();
        let to2 = Cache::new(root.join("there"));
        let moved = to2.dir(&key("dd").id());
        std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
        std::fs::rename(c2.dir(&key("dd").id()), &moved).unwrap();
        let stopped = to2.dir(&key("ee").id());
        std::fs::create_dir_all(&stopped).unwrap();
        std::fs::write(stopped.join("drums.wv"), b"half").unwrap();
        std::fs::write(to2.root.join(".DS_Store"), b"").unwrap();
        let back = c2.move_to(&to2.root).unwrap();
        assert!(back.has(&key("dd")).is_some() && back.has(&key("ee")).is_some() && c2.entries().is_empty());
        assert!(back.read(&key("ee")).is_ok(), "the stopped copy was replaced by the whole entry");
        assert!(d.clear() > 0 && d.entries().is_empty() && d.bytes() == 0);
        let _ = std::fs::remove_dir_all(&root);
    }
}
