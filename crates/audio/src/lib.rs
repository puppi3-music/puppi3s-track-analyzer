//! Decoding audio files with FFmpeg, bit for bit as the Python app does it with PyAV 18.1 on the same FFmpeg
//! build (docs/RUST.md stage 1; checked by `dsp/check.py --steps decode` and its `--stems`).
//!
//! [`decode`] is `analysis._av_decode`, which gives Essentia's AudioLoader output from current FFmpeg. It repeats
//! the FFmpeg calls PyAV makes, in the same order:
//! - the stream's decoder as PyAV opens it (`avcodec_find_decoder`, the stream's parameters, `pkt_timebase`),
//!   except MP3, which gets a fresh fixed-point "mp3" decoder with only the rate and layout set;
//! - `flags2=+skip_manual` for AAC and Opus, frame and slice threads with an automatic count;
//! - PyAV's demux: every packet of the stream, a read error is an error, then one empty packet to drain;
//! - PyAV's decode: a send error of invalid data skips the packet, as does a receive error with no frame yet;
//!   a receive error after some frames keeps them;
//! - u8 and s64 samples, and more than 2 channels, go through the filter graph PyAV's AudioResampler builds
//!   (abuffer, aformat to flt at the same rate, abuffersink; FFmpeg inserts the aresample);
//! - s16 and s32 times 2^-15 and 2^-31 in float32, the first two channels kept, a mono file left only;
//! - Opus cut to the total of its packets' durations.
//!
//! [`decode_stems`] is `standalone.decode_stems`: streams 1 to 4 of a stem file, each through its own
//! AudioResampler to mono float at one rate, read in one pass; any decode error is an error, as there.
use std::ffi::CStr;
use std::path::Path;
use std::sync::Once;

use ffmpeg_next as ff;
use ff::ffi;
use ff::format::sample::Sample;

/// A decoded file, as `_av_decode` returns it.
pub struct Decoded {
    /// Interleaved left, right at the file's own rate. A mono file has a silent right channel.
    pub stereo: Vec<f32>,
    pub sample_rate: u32,
    /// The file's channel count, at most 2.
    pub channels: usize,
    /// Seconds in the packets skipped as damaged (invalid data).
    pub skipped: f64,
    /// Seconds the file's own header says it holds; None when it doesn't say (FFmpeg guesses then, from the bit rate).
    pub stated: Option<f64>,
}

impl Decoded {
    /// Seconds decoded.
    pub fn seconds(&self) -> f64 {
        self.stereo.len() as f64 / 2.0 / self.sample_rate as f64
    }

    /// Seconds of the file that couldn't be read: what's short of the length its header says, else the skipped packets.
    /// The packets alone say little: a hole or a file cut short leaves none or one, and a healthy file can skip a few
    /// and lose nothing.
    pub fn lost(&self) -> f64 {
        self.stated.map_or(self.skipped, |s| (s - self.seconds()).max(0.0))
    }
}

/// Why a file couldn't be read: `NotFound` when the file isn't there (FileNotFoundError on the Python side).
#[derive(Debug)]
pub enum Error {
    NotFound(String),
    Other(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotFound(s) | Error::Other(s) => f.write_str(s),
        }
    }
}

type Result<T> = std::result::Result<T, Error>;

fn err<E: std::fmt::Display>(what: &str) -> impl FnOnce(E) -> Error + '_ {
    move |e| Error::Other(format!("{what}: {e}"))
}

fn other(s: &str) -> Error {
    Error::Other(s.to_string())
}

static INIT: Once = Once::new();

/// FFmpeg set up once, its log quiet (PyAV's default too).
fn init() {
    INIT.call_once(|| {
        let _ = ff::init();
        unsafe { ffi::av_log_set_level(ffi::AV_LOG_QUIET) };
    });
}

/// The FFmpeg version linked, e.g. "8.1.2".
pub fn ffmpeg_version() -> String {
    init();
    unsafe { CStr::from_ptr(ffi::av_version_info()) }.to_string_lossy().into_owned()
}

/// `frame.layout.name` in PyAV.
fn layout_name(l: &ffi::AVChannelLayout) -> String {
    let mut buf = [0 as std::ffi::c_char; 256];
    unsafe {
        ffi::av_channel_layout_describe(l, buf.as_mut_ptr(), buf.len());
        CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
    }
}

fn frame_layout(f: &ff::frame::Audio) -> &ffi::AVChannelLayout {
    unsafe { &(*f.as_ptr()).ch_layout }
}

/// PyAV's AudioResampler(format="flt", layout=..., rate=...): passthrough when the first frame already has that
/// format, layout and rate; otherwise abuffer -> aformat -> abuffersink, set up from the first frame.
struct Resampler {
    layout: String,
    rate: u32,
    graph: Option<ff::filter::Graph>,
    passthrough: bool,
    template: Option<(i32, String, u32)>, // the first frame's sample format, layout and rate
}

impl Resampler {
    fn new(layout: &str, rate: u32) -> Self {
        Resampler { layout: layout.to_string(), rate, graph: None, passthrough: false, template: None }
    }

    /// `resample(frame)`, or `resample(None)` to flush; each frame out goes to `put`.
    fn resample(&mut self, f: Option<&ff::frame::Audio>, tb: ff::Rational,
                put: &mut dyn FnMut(&ff::frame::Audio) -> Result<()>) -> Result<()> {
        if self.graph.is_none() && f.is_none() {
            return Ok(());
        }
        if self.passthrough {
            return f.map_or(Ok(()), put);
        }
        if self.graph.is_none() {
            let f = f.unwrap();
            let fmt: ffi::AVSampleFormat = f.format().into();
            let in_layout = layout_name(frame_layout(f));
            self.template = Some((fmt as i32, in_layout.clone(), f.rate()));
            let mut want = unsafe { std::mem::zeroed::<ffi::AVChannelLayout>() };
            let name = std::ffi::CString::new(self.layout.as_str()).unwrap();
            let same_layout = unsafe {
                let ok = ffi::av_channel_layout_from_string(&mut want, name.as_ptr()) == 0
                    && ffi::av_channel_layout_compare(frame_layout(f), &want) == 0;
                ffi::av_channel_layout_uninit(&mut want);
                ok
            };
            if fmt == ffi::AVSampleFormat::AV_SAMPLE_FMT_FLT && same_layout && f.rate() == self.rate {
                self.passthrough = true;
                return put(f);
            }
            let fmt_name = unsafe { CStr::from_ptr(ffi::av_get_sample_fmt_name(fmt)) }.to_string_lossy().into_owned();
            let mut g = ff::filter::Graph::new();
            let args = format!("sample_rate={}:sample_fmt={fmt_name}:channel_layout={in_layout}:time_base={}/{}",
                               f.rate(), tb.numerator(), tb.denominator());
            g.add(&ff::filter::find("abuffer").ok_or(other("no abuffer"))?, "in", &args).map_err(err("abuffer"))?;
            g.add(&ff::filter::find("abuffersink").ok_or(other("no abuffersink"))?, "out", "")
                .map_err(err("abuffersink"))?;
            let spec = format!("aformat=sample_rates={}:sample_fmts=flt:channel_layouts={}", self.rate, self.layout);
            g.output("in", 0).and_then(|p| p.input("out", 0)).and_then(|p| p.parse(&spec)).map_err(err("aformat"))?;
            g.validate().map_err(err("graph"))?;
            self.graph = Some(g);
        }
        let g = self.graph.as_mut().unwrap();
        match f {
            Some(f) => {
                let (fmt, layout, rate) = self.template.as_ref().unwrap();
                let ff_fmt: ffi::AVSampleFormat = f.format().into();
                if ff_fmt as i32 != *fmt || layout_name(frame_layout(f)) != *layout || f.rate() != *rate {
                    return Err(other("Frame does not match AudioResampler setup."));
                }
                g.get("in").unwrap().source().add(f).map_err(err("buffersrc"))?;
            }
            None => g.get("in").unwrap().source().flush().map_err(err("buffersrc flush"))?,
        }
        loop {
            let mut o = ff::frame::Audio::empty();
            match g.get("out").unwrap().sink().frame(&mut o) {
                Ok(()) => put(&o)?,
                Err(ff::Error::Eof) => return Ok(()),
                Err(ff::Error::Other { errno }) if errno == ffi::EAGAIN => return Ok(()),
                Err(e) => return Err(Error::Other(format!("buffersink: {e}"))),
            }
        }
    }
}

/// `add` in `_av_decode`: the frame's first two channels as float32, appended to interleaved `out`.
fn add_stereo(out: &mut Vec<f32>, f: &ff::frame::Audio) -> Result<()> {
    let n = f.samples();
    let k = frame_layout(f).nb_channels as usize;
    let planar = f.is_planar();
    let base = out.len();
    out.resize(base + 2 * n, 0.0);
    let o = &mut out[base..];
    let fmt = f.format();
    for c in 0..k.min(2) {
        let (plane, start, step) = if planar { (c, 0, 1) } else { (0, c, k) };
        let p = unsafe { *(*f.as_ptr()).extended_data.add(plane) };
        macro_rules! fill {
            ($t:ty, $conv:expr) => {{
                let s = unsafe { std::slice::from_raw_parts(p as *const $t, if planar { n } else { n * k }) };
                for j in 0..n {
                    o[2 * j + c] = $conv(s[start + j * step]);
                }
            }};
        }
        match fmt {
            Sample::I16(_) => fill!(i16, |x: i16| x as f32 * (1.0f32 / 32768.0)),
            Sample::I32(_) => fill!(i32, |x: i32| x as f32 * (1.0f32 / 2147483648.0)),
            Sample::F32(_) => fill!(f32, |x: f32| x),
            Sample::F64(_) => fill!(f64, |x: f64| x as f32),
            other_fmt => return Err(Error::Other(format!("unexpected sample format {other_fmt:?}"))),
        }
    }
    Ok(())
}

/// A packed float mono frame (the stem resamplers' output) appended to `out`.
fn add_mono(out: &mut Vec<f32>, f: &ff::frame::Audio) -> Result<()> {
    if !matches!(f.format(), Sample::F32(_)) || frame_layout(f).nb_channels != 1 {
        return Err(other("expected mono float frames"));
    }
    let p = unsafe { *(*f.as_ptr()).extended_data };
    out.extend_from_slice(unsafe { std::slice::from_raw_parts(p as *const f32, f.samples()) });
    Ok(())
}

enum Got {
    Frames(Vec<ff::frame::Audio>),
    Invalid,
}

/// PyAV's `CodecContext.decode(packet)` (None: its empty flush packet). `Invalid` where PyAV raises
/// InvalidDataError.
fn decode_packet(dec: &mut ff::decoder::Audio, pkt: Option<&ff::Packet>) -> Result<Got> {
    let sent = match pkt {
        Some(p) => dec.send_packet(p),
        None => dec.send_eof(),
    };
    match sent {
        Ok(()) => {}
        Err(ff::Error::InvalidData) => return Ok(Got::Invalid),
        Err(e) => return Err(Error::Other(format!("avcodec_send_packet: {e}"))),
    }
    let mut out = Vec::new();
    loop {
        let mut f = ff::frame::Audio::empty();
        match dec.receive_frame(&mut f) {
            Ok(()) => out.push(f),
            Err(ff::Error::Eof) => break,
            Err(ff::Error::Other { errno }) if errno == ffi::EAGAIN => break,
            Err(ff::Error::InvalidData) if !out.is_empty() => break,
            Err(ff::Error::InvalidData) => return Ok(Got::Invalid),
            Err(e) => return Err(Error::Other(format!("avcodec_receive_frame: {e}"))),
        }
    }
    Ok(Got::Frames(out))
}

fn open_input(path: &Path) -> Result<ff::format::context::Input> {
    init();
    ff::format::input(path).map_err(|e| match e {
        ff::Error::Other { errno } if errno == ffi::ENOENT => Error::NotFound(format!("No such file: {}", path.display())),
        e => Error::Other(format!("can't open {}: {e}", path.display())),
    })
}

/// The stream's decoder as PyAV's `stream.codec_context` opens it (its parameters and `pkt_timebase`), with
/// `thread_type` and options set before it opens.
fn stream_decoder(st: &ff::format::stream::Stream, thread_type: i32, opts: ff::Dictionary)
    -> Result<ff::decoder::Audio> {
    let par = unsafe { (*st.as_ptr()).codecpar };
    let codec = ff::codec::decoder::find(unsafe { (*par).codec_id }.into()).ok_or(other("no decoder"))?;
    let mut ctx = ff::codec::Context::new_with_codec(codec);
    unsafe {
        let p = ctx.as_mut_ptr();
        if ffi::avcodec_parameters_to_context(p, par) < 0 {
            return Err(other("avcodec_parameters_to_context"));
        }
        (*p).pkt_timebase = st.time_base().into();
        (*p).thread_count = 0;
        (*p).thread_type = thread_type;
    }
    ctx.decoder().open_as_with(codec, opts).map_err(err("avcodec_open2"))?.audio().map_err(err("audio"))
}

/// `analysis._av_decode`: the file's first audio stream as stereo float32 at its own rate.
pub fn decode(path: &Path) -> Result<Decoded> {
    let mut ictx = open_input(path)?;
    let st = ictx.streams().find(|s| s.parameters().medium() == ff::media::Type::Audio)
        .ok_or(other("no audio stream"))?;
    let (idx, tb) = (st.index(), st.time_base());
    let from_header = unsafe { (*ictx.as_ptr()).duration_estimation_method }
        == ffi::AVDurationEstimationMethod::AVFMT_DURATION_FROM_STREAM;
    let stated = (from_header && st.duration() > 0).then(|| st.duration() as f64 * f64::from(tb));
    let par = unsafe { (*st.as_ptr()).codecpar };
    let (id, nch) = unsafe { ((*par).codec_id, (*par).ch_layout.nb_channels as usize) };
    let name = ff::codec::decoder::find(id.into()).ok_or(other("no decoder"))?.name().to_string();
    let threads = ffi::FF_THREAD_FRAME | ffi::FF_THREAD_SLICE; // cc.thread_type = "AUTO"
    let mut opts = ff::Dictionary::new();
    if name == "aac" || name == "opus" {
        opts.set("flags2", "+skip_manual");
    }
    let mut dec = if name == "mp3" || name == "mp3float" {
        // av.CodecContext.create("mp3", "r") with the stream's rate and layout: the fixed-point decoder
        let codec = ff::codec::decoder::find_by_name("mp3").ok_or(other("no mp3 decoder"))?;
        let mut ctx = ff::codec::Context::new_with_codec(codec);
        unsafe {
            let p = ctx.as_mut_ptr();
            (*p).sample_rate = (*par).sample_rate;
            if ffi::av_channel_layout_copy(&mut (*p).ch_layout, &(*par).ch_layout) < 0 {
                return Err(other("av_channel_layout_copy"));
            }
            (*p).thread_count = 0;
            (*p).thread_type = threads;
        }
        ctx.decoder().open_as_with(codec, opts).map_err(err("avcodec_open2"))?.audio().map_err(err("audio"))?
    } else {
        stream_decoder(&st, threads, opts)?
    };
    let sr = unsafe { (*par).sample_rate } as u32; // cc.sample_rate, read before it opens

    let mut out: Vec<f32> = Vec::new();
    let mut conv: Option<Resampler> = None;
    let mut packets: i64 = 0;
    let mut skipped = 0.0;
    let mut eof = false;
    while !eof {
        let mut pkt = ff::Packet::empty();
        let mut secs = 0.0;
        let got = match pkt.read(&mut ictx) {
            Ok(()) if pkt.stream() != idx => continue,
            Ok(()) => {
                let d = pkt.duration();
                let d = if d == ffi::AV_NOPTS_VALUE { 0 } else { d };
                packets += d;
                secs = d as f64 * f64::from(tb);
                decode_packet(&mut dec, Some(&pkt))?
            }
            Err(ff::Error::Eof) => {
                eof = true;
                decode_packet(&mut dec, None)?
            }
            Err(e) => return Err(Error::Other(format!("av_read_frame: {e}"))),
        };
        let Got::Frames(frames) = got else {
            skipped += secs; // except av.error.InvalidDataError: continue
            continue;
        };
        for f in frames {
            let plain = matches!(f.format(), Sample::I16(_) | Sample::I32(_) | Sample::F32(_) | Sample::F64(_));
            if conv.is_none() && (nch > 2 || !plain) {
                let layout = if nch > 2 { "stereo".to_string() } else { layout_name(frame_layout(&f)) };
                conv = Some(Resampler::new(&layout, sr));
            }
            match conv.as_mut() {
                Some(r) => r.resample(Some(&f), tb, &mut |g| add_stereo(&mut out, g))?,
                None => add_stereo(&mut out, &f)?,
            }
        }
    }
    if let Some(r) = conv.as_mut() {
        r.resample(None, tb, &mut |g| add_stereo(&mut out, g))?;
    }
    if name == "opus" {
        let pos = (out.len() as i64 / 2).min(packets) as usize;
        out.truncate(2 * pos);
    }
    out.shrink_to_fit();
    Ok(Decoded { stereo: out, sample_rate: sr, channels: nch.min(2), skipped, stated })
}

/// How an encoded file stores its audio: the codec, its sample format and, for the lossy ones, the bit rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    /// PCM, for WAV (little-endian) and AIFF (`big_endian`): 16 or 24-bit integers, or 32-bit float
    Pcm { bits: u32, float: bool, big_endian: bool },
    /// FLAC, 16 or 24-bit
    Flac { bits: u32 },
    /// Apple Lossless (in .m4a), 16 or 24-bit
    Alac { bits: u32 },
    /// FFmpeg's own AAC encoder (in .m4a): the same file on every platform
    Aac { kbps: u32 },
    /// LAME, constant bit rate
    Mp3 { kbps: u32 },
    /// libopus, at 48 kHz only
    Opus { kbps: u32 },
    /// WavPack, 32-bit float: lossless
    WavPackFloat,
}

impl Codec {
    /// The bits of an integer format, else None (float and lossy).
    pub fn int_bits(self) -> Option<u32> {
        match self {
            Codec::Pcm { bits, float: false, .. } | Codec::Flac { bits } | Codec::Alac { bits } => Some(bits),
            _ => None,
        }
    }

    pub fn lossy(self) -> bool {
        matches!(self, Codec::Aac { .. } | Codec::Mp3 { .. } | Codec::Opus { .. })
    }

    /// The encoder, its sample format (planar or not) and the bits it stores.
    fn setup(self) -> Result<(ff::Codec, Sample, Option<u32>, Option<u32>)> {
        use ff::codec::Id;
        use ff::format::sample::Type::{Packed, Planar};
        let by_id = |id: Id| ff::encoder::find(id).ok_or_else(|| other(&format!("no {id:?} encoder")));
        let by_name = |n: &str| ff::encoder::find_by_name(n).ok_or_else(|| other(&format!("no {n} encoder")));
        let bits_of = |bits: u32| match bits {
            16 | 24 => Ok(bits),
            _ => Err(other("16 or 24 bits")),
        };
        Ok(match self {
            Codec::Pcm { bits: 32, float: true, big_endian } =>
                (by_id(if big_endian { Id::PCM_F32BE } else { Id::PCM_F32LE })?, Sample::F32(Packed), None, None),
            Codec::Pcm { bits, float: false, big_endian } => match (bits_of(bits)?, big_endian) {
                (16, false) => (by_id(Id::PCM_S16LE)?, Sample::I16(Packed), Some(16), None),
                (16, true) => (by_id(Id::PCM_S16BE)?, Sample::I16(Packed), Some(16), None),
                (_, false) => (by_id(Id::PCM_S24LE)?, Sample::I32(Packed), Some(24), None),
                (_, true) => (by_id(Id::PCM_S24BE)?, Sample::I32(Packed), Some(24), None),
            },
            Codec::Pcm { .. } => return Err(other("float PCM is 32-bit")),
            Codec::Flac { bits } => match bits_of(bits)? {
                16 => (by_id(Id::FLAC)?, Sample::I16(Packed), Some(16), None),
                _ => (by_id(Id::FLAC)?, Sample::I32(Packed), Some(24), None),
            },
            Codec::Alac { bits } => match bits_of(bits)? {
                16 => (by_id(Id::ALAC)?, Sample::I16(Planar), Some(16), None),
                _ => (by_id(Id::ALAC)?, Sample::I32(Planar), Some(24), None),
            },
            Codec::Aac { kbps } => (by_name("aac")?, Sample::F32(Planar), None, Some(kbps)),
            Codec::Mp3 { kbps } => (by_name("libmp3lame")?, Sample::F32(Planar), None, Some(kbps)),
            Codec::Opus { kbps } => (by_name("libopus")?, Sample::F32(Packed), None, Some(kbps)),
            Codec::WavPackFloat => (by_id(Id::WAVPACK)?, Sample::F32(Planar), None, None),
        })
    }
}

/// How `Encoder::create_with` encodes, beyond the codec.
#[derive(Clone, Debug, Default)]
pub struct EncodeOptions {
    /// AAC: no perceptual noise substitution (its noise is random, so a stem decoded after a seek differs; NI's and
    /// NUO Stems' files don't use it either)
    pub no_pns: bool,
    /// the lead-in the file states, in samples: silence first, timed before 0 like the encoder's own delay, so the two
    /// come to this much (an MP4's edit list then skips both; Traktor's own stem files state 2112, Apple's AAC delay);
    /// None: the encoder's own
    pub priming: Option<usize>,
}

/// Stereo float32 at `rate` encoded into a file (FFmpeg's encoder and muxer), written as it comes: `push` blocks of
/// any length, then `finish`. Integer formats take samples already on their grid (k / 2^(bits-1), the caller's gain,
/// dither and rounding), which are stored exactly; float formats store them as they are. Written to `path` as it is:
/// the caller writes a `.part` name and renames it.
pub struct Encoder {
    octx: ff::format::context::Output,
    enc: ff::encoder::Audio,
    sample: Sample,
    bits: Option<u32>,
    rate: u32,
    tb: ff::Rational,
    stb: ff::Rational,
    /// the encoder's frame: every frame but the last is this long
    step: usize,
    /// samples waiting for a whole frame, left and right
    wait: [Vec<f32>; 2],
    at: i64,
}

impl Encoder {
    /// `muxer`: FFmpeg's name for the container ("wav", "aiff", "flac", "ipod" for .m4a, "mp3", "opus", "wv").
    pub fn create(path: &Path, muxer: &str, codec: Codec, rate: u32) -> Result<Encoder> {
        Self::create_with(path, muxer, codec, rate, &EncodeOptions::default())
    }

    /// `create` with `opts`.
    pub fn create_with(path: &Path, muxer: &str, codec: Codec, rate: u32, opts: &EncodeOptions) -> Result<Encoder> {
        init();
        if matches!(codec, Codec::Opus { .. }) && rate != 48_000 {
            return Err(other("Opus is encoded at 48 kHz"));
        }
        let (c, sample, bits, kbps) = codec.setup()?;
        let mut octx = ff::format::output_as(&path, muxer).map_err(err("avformat_alloc_output_context2"))?;
        let global = octx.format().flags().contains(ff::format::Flags::GLOBAL_HEADER);
        let mut ctx = ff::codec::Context::new_with_codec(c);
        ctx.set_time_base((1, rate as i32));
        unsafe {
            let p = ctx.as_mut_ptr();
            if let Some(b) = bits {
                (*p).bits_per_raw_sample = b as i32;
            }
            if global {
                (*p).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            }
        }
        let mut enc = ctx.encoder().audio().map_err(err("encoder"))?;
        enc.set_rate(rate as i32);
        enc.set_channel_layout(ff::ChannelLayout::STEREO);
        enc.set_format(sample);
        if let Some(k) = kbps {
            enc.set_bit_rate(k as usize * 1000);
        }
        let mut eo = ff::Dictionary::new();
        if opts.no_pns && matches!(codec, Codec::Aac { .. }) {
            eo.set("aac_pns", "0");
        }
        let enc = enc.open_as_with(c, eo).map_err(err("avcodec_open2"))?;
        let own = unsafe { (*enc.as_ptr()).initial_padding }.max(0) as usize;
        let lead = match opts.priming {
            Some(p) if p < own => return Err(other(&format!("a lead-in of {p} samples is shorter than the encoder's {own}"))),
            Some(p) => p - own,
            None => 0,
        };
        let tb = ff::Rational::new(1, rate as i32);
        {
            let mut ost = octx.add_stream(c).map_err(err("add_stream"))?;
            ost.set_parameters(&enc);
            ost.set_time_base(tb);
        }
        octx.write_header().map_err(err("write_header"))?;
        let stb = octx.stream(0).ok_or(other("no stream"))?.time_base();
        // PCM takes any length: a fixed block keeps the frames even
        let step = match enc.frame_size() as usize {
            0 => 4096,
            n => n,
        };
        Ok(Encoder { octx, enc, sample, bits, rate, tb, stb, step, wait: [vec![0.0; lead], vec![0.0; lead]], at: -(lead as i64) })
    }

    fn drain(&mut self) -> Result<()> {
        let mut pkt = ff::Packet::empty();
        while self.enc.receive_packet(&mut pkt).is_ok() {
            pkt.set_stream(0);
            pkt.rescale_ts(self.tb, self.stb);
            if pkt.size() == 0 {
                // FLAC's last word: no audio, its updated STREAMINFO (length, MD5) as side data, which ffmpeg-next's
                // write_interleaved turns away (an empty packet): FFmpeg's own call, so the header gets it
                let r = unsafe { ffi::av_interleaved_write_frame(self.octx.as_mut_ptr(), ff::packet::Mut::as_mut_ptr(&mut pkt)) };
                if r < 0 {
                    return Err(err("av_interleaved_write_frame")(ff::Error::from(r)));
                }
            } else {
                pkt.write_interleaved(&mut self.octx).map_err(err("av_interleaved_write_frame"))?;
            }
        }
        Ok(())
    }

    fn frame(&mut self, n: usize) -> Result<()> {
        use ff::format::sample::Type::Planar;
        let mut f = ff::frame::Audio::new(self.sample, n, ff::ChannelLayout::STEREO);
        f.set_rate(self.rate);
        f.set_pts(Some(self.at));
        let (l, r) = (&self.wait[0][..n], &self.wait[1][..n]);
        let full = (1i64 << (self.bits.unwrap_or(24) - 1)) as f32;
        // an integer sample from a value on its grid (exact), kept in range
        let int = |x: f32| ((x * full).round() as i64).clamp(-(full as i64), full as i64 - 1);
        match self.sample {
            Sample::F32(Planar) => {
                f.plane_mut::<f32>(0)[..n].copy_from_slice(l);
                f.plane_mut::<f32>(1)[..n].copy_from_slice(r);
            }
            Sample::F32(_) => {
                let d = f.plane_mut::<(f32, f32)>(0);
                for i in 0..n {
                    d[i] = (l[i], r[i]);
                }
            }
            Sample::I16(Planar) => {
                for (c, x) in [l, r].into_iter().enumerate() {
                    for (o, &v) in f.plane_mut::<i16>(c)[..n].iter_mut().zip(x) {
                        *o = int(v) as i16;
                    }
                }
            }
            Sample::I16(_) => {
                let d = f.plane_mut::<(i16, i16)>(0);
                for i in 0..n {
                    d[i] = (int(l[i]) as i16, int(r[i]) as i16);
                }
            }
            // 24-bit in 32-bit words: the top 24 bits
            Sample::I32(Planar) => {
                for (c, x) in [l, r].into_iter().enumerate() {
                    for (o, &v) in f.plane_mut::<i32>(c)[..n].iter_mut().zip(x) {
                        *o = (int(v) as i32) << 8;
                    }
                }
            }
            Sample::I32(_) => {
                let d = f.plane_mut::<(i32, i32)>(0);
                for i in 0..n {
                    d[i] = ((int(l[i]) as i32) << 8, (int(r[i]) as i32) << 8);
                }
            }
            _ => return Err(other("sample format")),
        }
        self.enc.send_frame(&f).map_err(err("avcodec_send_frame"))?;
        self.wait.iter_mut().for_each(|w| drop(w.drain(..n)));
        self.at += n as i64;
        self.drain()
    }

    /// The next samples; `left` and `right` the same length.
    pub fn push(&mut self, left: &[f32], right: &[f32]) -> Result<()> {
        if left.len() != right.len() {
            return Err(other("the channels differ in length"));
        }
        self.wait[0].extend_from_slice(left);
        self.wait[1].extend_from_slice(right);
        while self.wait[0].len() >= self.step {
            self.frame(self.step)?;
        }
        Ok(())
    }

    /// The last frame and the file's trailer.
    pub fn finish(mut self) -> Result<()> {
        if !self.wait[0].is_empty() {
            self.frame(self.wait[0].len())?;
        }
        self.enc.send_eof().map_err(err("avcodec_send_frame"))?;
        self.drain()?;
        self.octx.write_trailer().map_err(err("write_trailer"))?;
        Ok(())
    }
}

/// Stereo float32 at `rate` as a WavPack file (float, lossless: `decode` gives back the same bits): an `Encoder`.
/// The stems cache (crates/stems) stores each stem this way.
pub struct WavPack(Encoder);

impl WavPack {
    pub fn create(path: &Path, rate: u32) -> Result<WavPack> {
        Ok(WavPack(Encoder::create(path, "wv", Codec::WavPackFloat, rate)?))
    }

    /// The next samples; `left` and `right` the same length.
    pub fn push(&mut self, left: &[f32], right: &[f32]) -> Result<()> {
        self.0.push(left, right)
    }

    /// The last frame and the file's trailer.
    pub fn finish(self) -> Result<()> {
        self.0.finish()
    }
}

/// `left` and `right` at `rate` as a WavPack file in one go (`WavPack`).
pub fn write_wavpack(path: &Path, left: &[f32], right: &[f32], rate: u32) -> Result<()> {
    let mut w = WavPack::create(path, rate)?;
    w.push(left, right)?;
    w.finish()
}

/// A stereo stream read a block at a time, so a long one isn't held whole: the stems cache's WavPack (the same float
/// samples `decode` gives) or one stream of a stem file (`open_nth`). Integer samples come as x / 2^(bits - 1).
pub struct Reader {
    ictx: ff::format::context::Input,
    dec: ff::decoder::Audio,
    idx: usize,
    rate: u32,
    wait: [std::collections::VecDeque<f32>; 2],
    eof: bool,
    /// samples handed out by `read` or passed by `skip` and `seek`
    pos: usize,
    /// the first frame's time (the stream's time base): where sample 0 is, for `seek`; None when it had none
    origin: Option<i64>,
    /// after `seek`: the sample the frames decoded from the seek point are dropped up to
    trim_to: Option<usize>,
}

/// `Reader::seek` reads on, without the container's seek, to a sample less than this many seconds ahead.
const SEEK_NEAR: usize = 5;
/// and seeks this many seconds before the sample asked for, decoding them unheard: an AAC frame needs the one before
/// it (they overlap), and SBR its last few
const SEEK_PREROLL: f64 = 0.5;

impl Reader {
    pub fn open(path: &Path) -> Result<Reader> {
        Reader::open_nth(path, 0)
    }

    /// The file's `n`th audio stream (0: the first): in a stem file 0 is the mix, 1 to 4 the stems.
    pub fn open_nth(path: &Path, n: usize) -> Result<Reader> {
        let ictx = open_input(path)?;
        let st = ictx.streams().filter(|s| s.parameters().medium() == ff::media::Type::Audio).nth(n)
            .ok_or_else(|| if n == 0 { other("no audio stream") } else { Error::Other(format!("no audio stream {n}")) })?;
        let idx = st.index();
        let dec = stream_decoder(&st, 0, ff::Dictionary::new())?;
        let rate = dec.rate();
        Ok(Reader { ictx, dec, idx, rate, wait: Default::default(), eof: false, pos: 0, origin: None, trim_to: None })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    fn take(&mut self) -> Result<()> {
        let mut f = ff::frame::Audio::empty();
        while self.dec.receive_frame(&mut f).is_ok() {
            let n = f.samples();
            if f.channels() != 2 {
                return Err(other("not stereo"));
            }
            let mut drop = 0;
            if let Some(t) = self.trim_to {
                // after a seek: where the frame starts, by its time
                let (Some(o), Some(ts)) = (self.origin, f.timestamp()) else {
                    return Err(other("seek: a frame without a time"));
                };
                let tb = self.ictx.stream(self.idx).ok_or(other("seek: no stream"))?.time_base();
                let at = (i128::from(ts - o) * i128::from(self.rate) * i128::from(tb.numerator())) as f64
                    / f64::from(tb.denominator());
                let at = at.round() as i64;
                if at > t as i64 {
                    return Err(other("seek: landed after the sample asked for"));
                }
                drop = (t as i64 - at) as usize;
                if drop >= n {
                    continue;
                }
                self.trim_to = None;
            } else if self.origin.is_none() && self.pos == 0 && self.wait[0].is_empty() {
                self.origin = f.timestamp();
            }
            self.take_frame(&f, drop)?;
        }
        Ok(())
    }

    /// The frame's samples from `drop` on, into `wait`.
    fn take_frame(&mut self, f: &ff::frame::Audio, drop: usize) -> Result<()> {
        use ff::format::sample::Type::Planar;
        let n = f.samples();
        match f.format() {
            Sample::F32(Planar) => {
                self.wait[0].extend(&f.plane::<f32>(0)[drop..n]);
                self.wait[1].extend(&f.plane::<f32>(1)[drop..n]);
            }
            Sample::F32(_) => {
                for &(l, r) in &f.plane::<(f32, f32)>(0)[drop..n] {
                    self.wait[0].push_back(l);
                    self.wait[1].push_back(r);
                }
            }
            Sample::I16(Planar) => {
                for c in 0..2 {
                    self.wait[c].extend(f.plane::<i16>(c)[drop..n].iter().map(|&v| f32::from(v) / 32768.0));
                }
            }
            Sample::I16(_) => {
                for &(l, r) in &f.plane::<(i16, i16)>(0)[drop..n] {
                    self.wait[0].push_back(f32::from(l) / 32768.0);
                    self.wait[1].push_back(f32::from(r) / 32768.0);
                }
            }
            // 24-bit in 32-bit words (ALAC, FLAC): the top 24 bits, exact in an f32
            Sample::I32(Planar) => {
                for c in 0..2 {
                    self.wait[c].extend(f.plane::<i32>(c)[drop..n].iter().map(|&v| (v >> 8) as f32 / 8_388_608.0));
                }
            }
            Sample::I32(_) => {
                for &(l, r) in &f.plane::<(i32, i32)>(0)[drop..n] {
                    self.wait[0].push_back((l >> 8) as f32 / 8_388_608.0);
                    self.wait[1].push_back((r >> 8) as f32 / 8_388_608.0);
                }
            }
            _ => return Err(other("sample format")),
        }
        Ok(())
    }

    /// Drops the next `n` samples (fewer at the end), a block at a time.
    pub fn skip(&mut self, mut n: usize) -> Result<()> {
        while n > 0 {
            let got = self.read(n.min(1 << 16))?[0].len();
            if got == 0 {
                break;
            }
            n -= got;
        }
        Ok(())
    }

    /// Moves on to sample `n` (as `read` counts them: `skip(n - samples read so far)` gives the same samples), and
    /// faster when it is far: the container's seek to `SEEK_PREROLL` before it, then decoding from there (unheard)
    /// with each frame's time saying where its samples are. A near one, a file whose frames have no times, or a
    /// stream whose start is unknown (read from elsewhere than 0) is read on to instead.
    pub fn seek(&mut self, n: usize) -> Result<()> {
        if n <= self.pos {
            return if n == self.pos { Ok(()) } else { Err(other("seek: backwards")) };
        }
        let near = self.rate as usize * SEEK_NEAR;
        if n - self.pos <= near || self.eof {
            return self.skip(n - self.pos);
        }
        if self.pos == 0 && self.origin.is_none() {
            self.fill(1)?; // the first frame's time: where sample 0 is
        }
        let Some(o) = self.origin else { return self.skip(n - self.pos) };
        let Some(st) = self.ictx.stream(self.idx) else { return self.skip(n - self.pos) };
        let tb = st.time_base();
        let back = (SEEK_PREROLL * f64::from(self.rate)) as usize;
        let to = (n - back) as f64 * f64::from(tb.denominator()) / (f64::from(self.rate) * f64::from(tb.numerator()));
        let ts = o + to.floor() as i64;
        // at or before ts, so no sample before n is missed
        let r = unsafe { ffi::avformat_seek_file(self.ictx.as_mut_ptr(), self.idx as i32, i64::MIN, ts, ts, 0) };
        if r < 0 {
            return self.skip(n - self.pos);
        }
        self.dec.flush();
        self.wait = Default::default();
        self.trim_to = Some(n);
        self.pos = n;
        Ok(())
    }

    /// Decodes until `n` samples wait, or the end.
    fn fill(&mut self, n: usize) -> Result<()> {
        while self.wait[0].len() < n && !self.eof {
            let mut pkt = ff::Packet::empty();
            match pkt.read(&mut self.ictx) {
                Ok(()) if pkt.stream() != self.idx => continue,
                Ok(()) => self.dec.send_packet(&pkt).map_err(err("avcodec_send_packet"))?,
                Err(ff::Error::Eof) => {
                    self.eof = true;
                    self.dec.send_eof().map_err(err("avcodec_send_packet"))?;
                }
                Err(e) => return Err(err("av_read_frame")(e)),
            }
            self.take()?;
        }
        Ok(())
    }

    /// Up to `n` samples of each channel: fewer only at the end, none after it.
    pub fn read(&mut self, n: usize) -> Result<[Vec<f32>; 2]> {
        self.fill(n)?;
        let k = n.min(self.wait[0].len());
        self.pos += k;
        Ok([self.wait[0].drain(..k).collect(), self.wait[1].drain(..k).collect()])
    }
}

/// The first audio stream of each of `inputs`, copied as it is (nothing encoded again) into one file of `muxer`'s
/// container ("mp4" for a stem file), in that order; packets taken in turn, so the streams interleave.
pub fn mux(path: &Path, muxer: &str, inputs: &[&Path]) -> Result<()> {
    mux_with(path, muxer, inputs, false)
}

/// `mux`, with `front` the MP4's index (moov) put before the audio, as NI's, Traktor's and NUO Stems' stem files have
/// it (FFmpeg's faststart: a second pass when the file is done).
pub fn mux_with(path: &Path, muxer: &str, inputs: &[&Path], front: bool) -> Result<()> {
    init();
    let mut ins = vec![];
    for p in inputs {
        let ictx = open_input(p)?;
        let st = ictx.streams().find(|s| s.parameters().medium() == ff::media::Type::Audio)
            .ok_or_else(|| Error::Other(format!("{}: no audio stream", p.display())))?;
        let (idx, tb, par) = (st.index(), st.time_base(), st.parameters());
        drop(st);
        ins.push((ictx, idx, tb, par));
    }
    let mut octx = ff::format::output_as(&path, muxer).map_err(err("avformat_alloc_output_context2"))?;
    for (_, _, tb, par) in &ins {
        let mut ost = octx.add_stream(ff::encoder::find(ff::codec::Id::None)).map_err(err("add_stream"))?;
        ost.set_parameters(par.clone());
        // the container's own tag for the codec
        unsafe { (*ost.parameters().as_mut_ptr()).codec_tag = 0 };
        ost.set_time_base(*tb);
    }
    let mut mo = ff::Dictionary::new();
    if front {
        mo.set("movflags", "+faststart");
    }
    octx.write_header_with(mo).map_err(err("write_header"))?;
    let stbs: Vec<ff::Rational> = (0..ins.len()).map(|k| octx.stream(k).map(|s| s.time_base())).collect::<Option<_>>()
        .ok_or(other("no stream"))?;
    let mut done = vec![false; ins.len()];
    while done.contains(&false) {
        for (k, (ictx, idx, tb, _)) in ins.iter_mut().enumerate() {
            while !done[k] {
                let mut pkt = ff::Packet::empty();
                match pkt.read(ictx) {
                    Ok(()) if pkt.stream() != *idx => continue,
                    Ok(()) => {
                        pkt.set_stream(k);
                        pkt.rescale_ts(*tb, stbs[k]);
                        pkt.set_position(-1);
                        pkt.write_interleaved(&mut octx).map_err(err("av_interleaved_write_frame"))?;
                        break;
                    }
                    Err(ff::Error::Eof) => done[k] = true,
                    Err(e) => return Err(err("av_read_frame")(e)),
                }
            }
        }
    }
    octx.write_trailer().map_err(err("write_trailer"))?;
    Ok(())
}

/// The file's length in seconds as its header states it (nothing decoded): for estimates before the work, not for
/// cutting. None when it states none.
pub fn stated_seconds(path: &Path) -> Result<Option<f64>> {
    let ictx = open_input(path)?;
    let d = ictx.duration();
    Ok((d > 0).then(|| d as f64 / ffi::AV_TIME_BASE as f64))
}

/// What `decode` would decode, without decoding it: the first audio stream's format and its packets (their times and
/// bytes), handed to `each` piece by piece. Tags and cover art aren't in it, so a file's stays the same when they change.
pub fn audio_bytes(path: &Path, each: &mut dyn FnMut(&[u8])) -> Result<()> {
    let mut ictx = open_input(path)?;
    let st = ictx.streams().find(|s| s.parameters().medium() == ff::media::Type::Audio)
        .ok_or(other("no audio stream"))?;
    let idx = st.index();
    unsafe {
        let par = &*(*st.as_ptr()).codecpar;
        for v in [par.codec_id as i64, par.sample_rate as i64, par.ch_layout.nb_channels as i64, par.format as i64,
                  par.initial_padding as i64, par.trailing_padding as i64] {
            each(&v.to_le_bytes());
        }
        if !par.extradata.is_null() && par.extradata_size > 0 {
            each(std::slice::from_raw_parts(par.extradata, par.extradata_size as usize));
        }
    }
    let mut any = false;
    loop {
        let mut pkt = ff::Packet::empty();
        match pkt.read(&mut ictx) {
            Ok(()) if pkt.stream() != idx => continue,
            Ok(()) => {
                any = true;
                each(&pkt.pts().unwrap_or(ffi::AV_NOPTS_VALUE).to_le_bytes());
                each(&pkt.duration().to_le_bytes());
                each(pkt.data().unwrap_or(&[]));
            }
            Err(ff::Error::Eof) if any => return Ok(()),
            Err(ff::Error::Eof) => return Err(other("no audio")),
            Err(e) => return Err(Error::Other(format!("av_read_frame: {e}"))),
        }
    }
}

/// `standalone.decode_stems`: audio streams 1 to 4 of a stem file (drums, bass, other, vocals) as mono float32
/// at `rate`, read in one pass. None when the file has fewer than 5 audio streams.
pub fn decode_stems(path: &Path, rate: u32) -> Result<Option<Vec<Vec<f32>>>> {
    let mut ictx = open_input(path)?;
    let streams: Vec<_> = ictx.streams().filter(|s| s.parameters().medium() == ff::media::Type::Audio)
        .skip(1).take(4).collect();
    if streams.len() < 4 {
        return Ok(None);
    }
    let ids: Vec<usize> = streams.iter().map(|s| s.index()).collect();
    let tbs: Vec<ff::Rational> = streams.iter().map(|s| s.time_base()).collect();
    // PyAV's defaults: thread_count 0, thread_type SLICE, no options
    let mut decs = streams.iter().map(|s| stream_decoder(s, ffi::FF_THREAD_SLICE, ff::Dictionary::new()))
        .collect::<Result<Vec<_>>>()?;
    drop(streams);
    let mut rs: Vec<Resampler> = ids.iter().map(|_| Resampler::new("mono", rate)).collect();
    let mut out: Vec<Vec<f32>> = vec![Vec::new(); ids.len()];
    let mut run = |k: usize, pkt: Option<&ff::Packet>, decs: &mut Vec<ff::decoder::Audio>| -> Result<()> {
        let Got::Frames(frames) = decode_packet(&mut decs[k], pkt)? else {
            return Err(Error::Other(format!("invalid data in stream {}", ids[k])));
        };
        for f in frames {
            let o = &mut out[k];
            rs[k].resample(Some(&f), tbs[k], &mut |g| add_mono(o, g))?;
        }
        Ok(())
    };
    loop {
        let mut pkt = ff::Packet::empty();
        match pkt.read(&mut ictx) {
            Ok(()) => {
                if let Some(k) = ids.iter().position(|&i| i == pkt.stream()) {
                    run(k, Some(&pkt), &mut decs)?;
                }
            }
            Err(ff::Error::Eof) => break,
            Err(e) => return Err(Error::Other(format!("av_read_frame: {e}"))),
        }
    }
    for k in 0..ids.len() {
        run(k, None, &mut decs)?; // demux's flush packets, in stream order
    }
    drop(run);
    for (k, r) in rs.iter_mut().enumerate() {
        let o = &mut out[k];
        r.resample(None, tbs[k], &mut |g| add_mono(o, g))?;
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// WavPack float is lossless: what's written decodes to the same bits, at the same rate and length (a stem of the
    /// cache: any float, a 2^-23 grid or not; one sample over 0 dBFS; a length that isn't a whole block).
    #[test]
    fn wavpack_round_trip_is_exact() {
        let dir = std::env::temp_dir().join(format!("audio-wv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("s.wv");
        let n = 44_100 * 3 + 17;
        let left: Vec<f32> = (0..n).map(|i| (i as f32 * 0.013).sin() * 0.7 + (i % 7) as f32 * 1e-7).collect();
        let mut right: Vec<f32> = (0..n).map(|i| ((i as f32 * 0.002).cos() * 8_388_608.0).round() / 8_388_608.0 * 0.5).collect();
        right[1000] = 1.37;
        write_wavpack(&p, &left, &right, 48_000).unwrap();
        let d = decode(&p).unwrap();
        assert_eq!((d.sample_rate, d.channels, d.stereo.len()), (48_000, 2, 2 * n));
        let same = d.stereo.chunks(2).zip(left.iter().zip(&right)).all(|(g, (l, r))| g[0].to_bits() == l.to_bits() && g[1].to_bits() == r.to_bits());
        assert!(same, "decoded bits differ");
        // pushed in blocks of odd sizes: the same file
        let q = dir.join("blocks.wv");
        let mut w = WavPack::create(&q, 48_000).unwrap();
        let mut at = 0;
        for k in [1usize, 999, 4096, 77_777].iter().cycle() {
            let e = (at + k).min(n);
            w.push(&left[at..e], &right[at..e]).unwrap();
            at = e;
            if at == n {
                break;
            }
        }
        w.finish().unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), std::fs::read(&q).unwrap());
        // read back a block at a time: decode's samples, then nothing
        let mut r = Reader::open(&p).unwrap();
        assert_eq!(r.rate(), 48_000);
        let mut got: [Vec<f32>; 2] = [vec![], vec![]];
        for k in [3usize, 50_000, 1, 99_999].iter().cycle() {
            let b = r.read(*k).unwrap();
            if b[0].is_empty() {
                break;
            }
            assert!(b[0].len() == *k || got[0].len() + b[0].len() == n, "short only at the end");
            got[0].extend(&b[0]);
            got[1].extend(&b[1]);
        }
        assert!(r.read(10).unwrap()[0].is_empty());
        let same = got[0].iter().zip(&left).chain(got[1].iter().zip(&right)).all(|(a, b)| a.to_bits() == b.to_bits());
        assert!(got[0].len() == n && same, "the reader's samples differ");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every export format: the lossless ones give back exactly what was written (integer formats: samples on their
    /// grid, one at full scale either way), at the rate and length written; the lossy ones keep the length (their
    /// encoder delay undone where decode undoes it) and stay close. Written with an odd length, in odd blocks.
    #[test]
    fn every_codec_round_trips() {
        let dir = std::env::temp_dir().join(format!("audio-codecs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let n = 44_100 * 2 + 333;
        let wave = |i: usize, f: f32| (i as f32 * f).sin() * 0.6 + (i as f32 * f * 3.1).sin() * 0.2;
        let on = |x: f32, bits: u32| {
            let full = (1i64 << (bits - 1)) as f32;
            (x * full).round().clamp(-full, full - 1.0) / full
        };
        let lossless: &[(&str, &str, Codec)] = &[
            ("wav16.wav", "wav", Codec::Pcm { bits: 16, float: false, big_endian: false }),
            ("wav24.wav", "wav", Codec::Pcm { bits: 24, float: false, big_endian: false }),
            ("wav32.wav", "wav", Codec::Pcm { bits: 32, float: true, big_endian: false }),
            ("aiff16.aiff", "aiff", Codec::Pcm { bits: 16, float: false, big_endian: true }),
            ("aiff24.aiff", "aiff", Codec::Pcm { bits: 24, float: false, big_endian: true }),
            ("f16.flac", "flac", Codec::Flac { bits: 16 }),
            ("f24.flac", "flac", Codec::Flac { bits: 24 }),
            ("a16.m4a", "ipod", Codec::Alac { bits: 16 }),
            ("a24.m4a", "ipod", Codec::Alac { bits: 24 }),
        ];
        for (rate, (name, mux, codec)) in [44_100u32, 48_000].iter().flat_map(|r| lossless.iter().map(move |c| (*r, c))) {
            let bits = codec.int_bits();
            let put = |x: f32| bits.map_or(x, |b| on(x, b));
            let mut l: Vec<f32> = (0..n).map(|i| put(wave(i, 0.031))).collect();
            let mut r: Vec<f32> = (0..n).map(|i| put(wave(i, 0.0071))).collect();
            l[10] = put(-1.0);
            r[20] = put(1.0);  // full scale: the largest value the format holds
            let p = dir.join(format!("{rate}-{name}"));
            let mut e = Encoder::create(&p, mux, *codec, rate).unwrap();
            let mut at = 0;
            for k in [1usize, 777, 4096, 30_001].iter().cycle() {
                let to = (at + k).min(n);
                e.push(&l[at..to], &r[at..to]).unwrap();
                at = to;
                if at == n {
                    break;
                }
            }
            e.finish().unwrap_or_else(|x| panic!("{name} at {rate}: {x}"));
            let d = decode(&p).unwrap();
            assert_eq!((d.sample_rate, d.channels, d.stereo.len()), (rate, 2, 2 * n), "{name} at {rate}");
            let same = d.stereo.chunks(2).zip(l.iter().zip(&r)).all(|(g, (a, b))| g[0] == *a && g[1] == *b);
            assert!(same, "{name} at {rate}: decoded samples differ");
        }
        // decode keeps AAC's priming (1024) and Opus's pre-skip (312), as PyAV does (skip_manual); MP3's LAME header
        // has its delay undone
        let lossy: &[(&str, &str, Codec, u32, i64)] = &[
            ("aac.m4a", "ipod", Codec::Aac { kbps: 256 }, 44_100, 1024),
            ("lame.mp3", "mp3", Codec::Mp3 { kbps: 320 }, 44_100, 0),
            ("opus.opus", "opus", Codec::Opus { kbps: 256 }, 48_000, 312),
        ];
        for (name, mux, codec, rate, delay) in lossy {
            // a chirp, 100 Hz to 5 kHz: one best lag
            let l: Vec<f32> = (0..n).map(|i| {
                let t = i as f64 / f64::from(*rate);
                (0.5 * (std::f64::consts::TAU * (100.0 * t + 2450.0 / 2.0 * t * t)).sin()) as f32
            }).collect();
            let p = dir.join(name);
            let mut e = Encoder::create(&p, mux, *codec, *rate).unwrap();
            e.push(&l, &l).unwrap();
            e.finish().unwrap();
            let d = decode(&p).unwrap();
            assert_eq!((d.sample_rate, d.channels), (*rate, 2), "{name}");
            // the best lag near 0 and the error there, against the signal's own level
            let got: Vec<f32> = d.stereo.chunks(2).map(|c| c[0]).collect();
            let at = |lag: i64| {
                let (mut err, mut sig) = (0.0f64, 0.0f64);
                for i in 5000..n - 5000 {
                    let j = i as i64 + lag;
                    let g = if j >= 0 && (j as usize) < got.len() { got[j as usize] } else { 0.0 };
                    err += f64::from(g - l[i]).powi(2);
                    sig += f64::from(l[i]).powi(2);
                }
                10.0 * (err / sig).log10()
            };
            let (lag, db) = (-3000i64..=3000).map(|k| (k, at(k))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            println!("{name}: {} samples decoded of {n}, best lag {lag}, error {db:.1} dB", got.len());
            assert!(db < -30.0, "{name}: {db:.1} dB");
            assert_eq!(lag, *delay, "{name}'s delay as decoded");
        }
        assert!(Encoder::create(&dir.join("x.opus"), "opus", Codec::Opus { kbps: 128 }, 44_100).is_err(), "Opus is 48 kHz");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `seek(n)` then `read` gives the very samples `skip(n)` then `read` gives, from the start or after a read, near
    /// (read on) or far (the container's seek), in every stream of `path`; past the end, nothing.
    fn seek_matches_skip(path: &Path, streams: usize) {
        let len = decode(path).unwrap().stereo.len() / 2;
        let rate = Reader::open(path).unwrap().rate() as usize;
        for nth in 0..streams {
            for (before, at) in [(0, 0), (0, 1000), (0, rate * 6 + 17), (0, rate * 10), (0, len - 4000), (0, len + 5),
                                 (777, rate * 12 + 3), (rate * 7, rate * 7 + 1)] {
                let mut a = Reader::open_nth(path, nth).unwrap();
                let mut b = Reader::open_nth(path, nth).unwrap();
                a.read(before).unwrap();
                b.read(before).unwrap();
                a.skip(at - before).unwrap();
                b.seek(at).unwrap();
                let (x, y) = (a.read(50_000).unwrap(), b.read(50_000).unwrap());
                assert_eq!(x[0].len(), y[0].len(), "{} stream {nth}, {before} then {at}: lengths", path.display());
                let differ = x.iter().zip(&y).map(|(u, v)| u.iter().zip(v).filter(|(p, q)| p.to_bits() != q.to_bits()).count())
                    .sum::<usize>();
                assert!(differ == 0, "{} stream {nth}, {before} then {at}: {differ} samples differ", path.display());
            }
        }
    }

    /// The stems cache's WavPack, FLAC and a stem file (AAC in MP4, five streams): seeking far gives what reading on
    /// gives, bit for bit. A tone in each AAC stream: where AAC's noise substitution (PNS) is used, random noise by
    /// the format, a seek can't give the same noise (the decoder's generator is at another point); FFmpeg's encoder
    /// uses it on noise, Traktor's and NUO's stem files (AAC-LC, 320 kbps) don't (`seek_is_exact_on_real_stem_files`).
    #[test]
    fn seek_is_exact() {
        let dir = std::env::temp_dir().join(format!("audio-seek-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let n = 44_100 * 20 + 123;
        let mut seed = 1u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0 - 0.5
        };
        let l: Vec<f32> = (0..n).map(|i| (i as f32 * 0.021).sin() * 0.4 + noise() * 0.3).collect();
        let r: Vec<f32> = (0..n).map(|i| (i as f32 * 0.0043).sin() * 0.4 + noise() * 0.3).collect();
        let wv = dir.join("s.wv");
        write_wavpack(&wv, &l, &r, 44_100).unwrap();
        seek_matches_skip(&wv, 1);
        let fl = dir.join("s.flac");
        let mut e = Encoder::create(&fl, "flac", Codec::Flac { bits: 24 }, 44_100).unwrap();
        e.push(&l, &r).unwrap();
        e.finish().unwrap();
        seek_matches_skip(&fl, 1);
        let mut parts = vec![];
        for k in 0..5 {
            let p = dir.join(format!("{k}.m4a"));
            let tone: Vec<f32> = (0..n).map(|i| (i as f32 * (0.02 + k as f32 * 0.013)).sin() * 0.5).collect();
            let mut e = Encoder::create(&p, "ipod", Codec::Aac { kbps: 320 }, 44_100).unwrap();
            e.push(&tone, &tone).unwrap();
            e.finish().unwrap();
            parts.push(p);
        }
        let stem = dir.join("s.stem.mp4");
        mux(&stem, "mp4", &parts.iter().map(|p| p.as_path()).collect::<Vec<_>>()).unwrap();
        seek_matches_skip(&stem, 5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same on real stem files (`SEEK_FILES`: paths, one per line): `SEEK_FILES=list cargo test -p audio -- --ignored`.
    #[test]
    #[ignore]
    fn seek_is_exact_on_real_stem_files() {
        let list = std::env::var("SEEK_FILES").expect("SEEK_FILES");
        for p in std::fs::read_to_string(list).unwrap().lines().filter(|l| !l.is_empty()) {
            seek_matches_skip(Path::new(p), 5);
            let end = decode(Path::new(p)).unwrap().stereo.len() / 2 - 44_100;
            let time = |seek: bool| {
                let t = std::time::Instant::now();
                let mut r = Reader::open_nth(Path::new(p), 1).unwrap();
                if seek { r.seek(end).unwrap() } else { r.skip(end).unwrap() }
                r.read(44_100).unwrap();
                t.elapsed().as_secs_f64() * 1000.0
            };
            println!("{p}: same; a second near the end: {:.0} ms read on, {:.0} ms seeking", time(false), time(true));
        }
    }

    /// A WAV file of `frames` (interleaved, `ch` channels) in PCM format `tag` (1 int, 3 float), `bits` per sample.
    fn wav(path: &Path, data: &[u8], sr: u32, ch: u16, bits: u16, tag: u16) {
        let block = ch * bits / 8;
        let mut f = std::fs::File::create(path).unwrap();
        f.write_all(b"RIFF").unwrap();
        f.write_all(&(36 + data.len() as u32).to_le_bytes()).unwrap();
        f.write_all(b"WAVEfmt ").unwrap();
        f.write_all(&16u32.to_le_bytes()).unwrap();
        f.write_all(&tag.to_le_bytes()).unwrap();
        f.write_all(&ch.to_le_bytes()).unwrap();
        f.write_all(&sr.to_le_bytes()).unwrap();
        f.write_all(&(sr * block as u32).to_le_bytes()).unwrap();
        f.write_all(&block.to_le_bytes()).unwrap();
        f.write_all(&bits.to_le_bytes()).unwrap();
        f.write_all(b"data").unwrap();
        f.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
        f.write_all(data).unwrap();
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("audio-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d.join(name)
    }

    #[test]
    fn s16_stereo_scaled_exactly() {
        let v: Vec<i16> = (0..2000).map(|i| ((i * 37) % 65536 - 32768) as i16).collect();
        let p = tmp("s16.wav");
        wav(&p, &v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>(), 48000, 2, 16, 1);
        let d = decode(&p).unwrap();
        assert_eq!((d.sample_rate, d.channels, d.skipped, d.lost()), (48000, 2, 0.0, 0.0));
        let want: Vec<f32> = v.iter().map(|&x| x as f32 * (1.0f32 / 32768.0)).collect();
        assert_eq!(d.stereo, want);
    }

    /// What's short of the header's length is lost, whatever was skipped; without one, the skipped packets are.
    #[test]
    fn lost_seconds() {
        let d = |skipped, stated| Decoded { stereo: vec![0.0; 2 * 8000 * 10], sample_rate: 8000, channels: 2, skipped, stated }.lost();
        assert_eq!((d(0.0, Some(12.5)), d(0.5, Some(10.0)), d(0.0, Some(9.9))), (2.5, 0.0, 0.0));
        assert_eq!((d(1.5, None), d(0.0, None)), (1.5, 0.0));
    }

    /// A FLAC file cut short: its header still says how long it was (encoded by hand: constant subframes, mono, 8 kHz).
    #[test]
    fn a_file_cut_short_says_so() {
        let crc = |bits: u32, poly: u32, b: &[u8]| b.iter().fold(0u32, |mut c, &x| {
            c ^= (x as u32) << (bits - 8);
            for _ in 0..8 {
                c = if c >> (bits - 1) & 1 == 1 { (c << 1) ^ poly } else { c << 1 } & ((1 << bits) - 1);
            }
            c
        });
        let (block, frames, sr) = (4096u16, 40u64, 8000u64);
        let mut f = b"fLaC\x80\0\0\x22".to_vec(); // STREAMINFO, the last block, 34 bytes
        f.extend([block.to_be_bytes(), block.to_be_bytes()].concat());
        f.extend([0; 6]);
        f.extend((sr << 44 | 15 << 36 | frames * block as u64).to_be_bytes()); // rate, 1 channel, 16 bits, samples
        f.extend([0; 16]);
        let head = f.len();
        for i in 0..frames as u8 {
            let mut x = vec![0xFF, 0xF8, 0xC4, 0x08, i]; // 4096 samples at 8 kHz, mono, 16 bits
            x.push(crc(8, 0x07, &x) as u8);
            x.extend([0, 0x10, i]); // a constant subframe and its sample
            let c = crc(16, 0x8005, &x) as u16;
            x.extend(c.to_be_bytes());
            f.extend(x);
        }
        let p = tmp("cut.flac");
        std::fs::write(&p, &f).unwrap();
        let d = decode(&p).unwrap();
        assert_eq!((d.seconds(), d.stated, d.lost()), (20.48, Some(20.48), 0.0));
        std::fs::write(&p, &f[..head + (f.len() - head) / 2]).unwrap();
        let d = decode(&p).unwrap();
        assert!(d.stated == Some(20.48) && (d.lost() - 10.24).abs() < 0.6, "{} of {:?}", d.seconds(), d.stated);
    }

    #[test]
    fn mono_in_left_channel() {
        let v: Vec<f32> = (0..1500).map(|i| (i as f32 * 0.01).sin() * 1.3).collect();
        let p = tmp("mono-f32.wav");
        wav(&p, &v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>(), 44100, 1, 32, 3);
        let d = decode(&p).unwrap();
        assert_eq!((d.sample_rate, d.channels), (44100, 1));
        let left: Vec<f32> = d.stereo.iter().step_by(2).copied().collect();
        assert_eq!(left, v);
        assert!(d.stereo.iter().skip(1).step_by(2).all(|&x| x == 0.0));
    }

    #[test]
    fn u8_goes_through_the_resampler() {
        let v: Vec<u8> = (0..4000).map(|i| (i * 7 % 256) as u8).collect();
        let p = tmp("u8.wav");
        wav(&p, &v, 22050, 2, 8, 1);
        let d = decode(&p).unwrap();
        assert_eq!(d.stereo.len(), v.len());
        // swresample's u8 to float: (x - 128) / 128
        let want: Vec<f32> = v.iter().map(|&x| (x as f32 - 128.0) * (1.0 / 128.0)).collect();
        assert_eq!(d.stereo, want);
    }

    #[test]
    fn missing_file_is_not_found() {
        assert!(matches!(decode(Path::new("/no/such/file.flac")), Err(Error::NotFound(_))));
    }

    /// tests/test_decode.py's missing_and_unreadable: a file that isn't audio is an error, not a missing file (Python's
    /// ValueError, where a missing one is FileNotFoundError).
    #[test]
    fn junk_is_unreadable_not_missing() {
        let p = tmp("junk.mp3");
        std::fs::write(&p, b"not audio at all".repeat(10)).unwrap();
        assert!(matches!(decode(&p), Err(Error::Other(_))));
        assert!(matches!(decode_stems(&p, 44100), Err(Error::Other(_))));
    }

    #[test]
    fn plain_file_has_no_stems() {
        let p = tmp("plain.wav");
        wav(&p, &[0u8; 400], 44100, 2, 16, 1);
        assert!(decode_stems(&p, 44100).unwrap().is_none());
    }
}

/// ffprobe's time print (`ts * av_q2d(time_base)` as "%f", "N/A" without a timestamp).
fn ffprobe_time(ts: i64, tb: ff::Rational) -> String {
    if ts == ffi::AV_NOPTS_VALUE {
        return "N/A".into();
    }
    format!("{:.6}", ts as f64 * (tb.numerator() as f64 / tb.denominator() as f64))
}

/// What `traktor.audio_offset`'s ffprobe prints for the first audio stream (`-select_streams a:0`): its sample rate
/// and either its `start_time` (packet = false, the MP3 call) or the first packet's `pts_time` (packet = true, the
/// m4a call with `-read_intervals %+#1`), as ffprobe formats them. None where ffprobe prints nothing: the file
/// doesn't open, has no audio stream, or (packet) no packet.
pub fn probe_offset(path: &Path, packet: bool) -> Option<(i64, String)> {
    let mut ictx = open_input(path).ok()?;
    let st = ictx.streams().find(|s| s.parameters().medium() == ff::media::Type::Audio)?;
    let (idx, tb) = (st.index(), st.time_base());
    let sr = unsafe { (*(*st.as_ptr()).codecpar).sample_rate } as i64;
    if !packet {
        return Some((sr, ffprobe_time(st.start_time(), tb)));
    }
    for (s, pkt) in ictx.packets() {
        if s.index() == idx {
            return Some((sr, ffprobe_time(pkt.pts().unwrap_or(ffi::AV_NOPTS_VALUE), tb)));
        }
    }
    None
}
