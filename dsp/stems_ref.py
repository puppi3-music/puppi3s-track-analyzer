#!/usr/bin/env python3
"""Reference runs of the stem models we may ship, in PyTorch: how long they take and how good they are.

Only for choosing models (docs/notes/stems.md), never part of the app. It needs its own Python environment and
ZFTurbo's Music-Source-Separation-Training (MIT) checked out, with the checkpoints beside it:
  <work>/msst/repo, <work>/ckpt, <work>/venv     (--work, default logs/stems21)

  stems_ref.py time  FILE [--seconds 60] [--models a,b] [--device mps|cpu]
  stems_ref.py musdb FOLDER [--limit 3] [--seconds 60] [--name musdb]   scores each test track (or the middle of it)
                                                                        into <work>/<name>.csv; resumes
  stems_ref.py table                                       the averages of what musdb scored so far

Model names take endings: -o2/-o4 (overlap), -tta (also runs the channel-swapped and the inverted mix, averages the 3).
musdb --save keeps each run's raw stems (float16, <work>/saved<seconds>/<model>/), --save-only only does that.
Then "mix:vocals/other=subroformer;bass/drums=scformer" scores a combination of saved stems ("a+b" averages them),
and --ways picks how the stems are made to add up: raw, sum (by power), sum1 (by magnitude), toother (all to other).
  stems_ref.py split FILE OUT [--start s] [--seconds s]    float WAVs of every model's stems
  stems_ref.py ref FILE OUT --models scformer [--raw-only | --mix-only]  the Rust engine's check (crates/separate): OUT/mix.f32 (the
                                                           input separate-probe reads), each model's whole-track stems
                                                           as MSST's demix gives them (<model>.raw.npy, [stem, 2, n]) and
                                                           after add_up (<model>.sum.npy); --device cpu for the 60 dB bar
                                                           --model-mix M48: for a model not at 44.1 kHz (SubRoformer),
                                                           M48 is the mix at its rate as Rust made it (separate-probe
                                                           resample OUT/mix.f32 M48 44100 48000): demixed as it is
                                                           (<model>.raw48.npy), then julius back to 44.1 kHz (.raw.npy)
                                                           and add_up against the 44.1 kHz mix (.sum.npy), as the app
  stems_ref.py cmp OUT RUSTDIR --models scformer [--way raw|sum|raw48]   SNR of separate-probe's stems against those

Stems are always compared at 44.1 kHz, as vocals, bass, drums and other (SW's guitar and piano go into other).
Each is scored twice: "raw", as the model gives it, and "sum", after the step that makes the stems add up to the mix.
"""
import argparse, csv, os, sys, time, warnings
from pathlib import Path
import numpy as np, torch
warnings.filterwarnings('ignore')

HERE = Path(__file__).resolve().parent
SR = 44100
STEMS = ['vocals', 'bass', 'drums', 'other']
MODELS = {  # name: (model type, config, checkpoint)
    'htdemucs': None,
    'scformer': ('sc_former', 'scformer_fp16_musdb_moises_sdr_9.3759.yaml', 'scformer_fp16_musdb_moises_sdr_9.3759.ckpt'),
    'subroformer': ('sub_roformer', 'subroformer_base_4stem.yaml', 'sub_roformer_base_4stem.ckpt'),
    'subroformer-p': ('sub_roformer', 'subroformer_base_4stem_silu.yaml', 'sub_roformer_base_4stem_silu.ckpt'),
    'sw': ('bs_roformer', 'BS-Rofo-SW-Fixed.yaml', 'BS-Rofo-SW-Fixed.ckpt'),
    # vocals only (and the rest as "other"): Kim's Mel-Band RoFormer, MIT, huggingface.co/KimberleyJSN/melbandroformer
    'kim': ('mel_band_roformer', 'config_vocals_mel_band_roformer_kj.yaml', 'MelBandRoformer.ckpt'),
}


def say(*a): print(time.strftime('%H:%M:%S'), *a, flush=True)


def resample(x, a, b):
    if a == b: return x
    import soxr
    return soxr.resample(x.T, a, b, quality='VHQ').T.astype('f4')


def fit(x, n):
    return x[..., :n] if x.shape[-1] >= n else np.pad(x, [(0, 0)] * (x.ndim - 1) + [(0, n - x.shape[-1])])


def parse(name):
    opts = set()
    while (e := name[name.rfind('-'):]) in ('-o2', '-o4', '-tta'): opts.add(e); name = name[:-len(e)]
    return name, opts


class Model:
    def __init__(s, name, device, work, batch=None):
        s.name, s.device = name, torch.device(device)
        base, s.opts = parse(name)
        if base == 'htdemucs':
            from demucs.pretrained import get_model
            s.net = get_model('htdemucs').models[0].to(device).eval(); s.sources = list(s.net.sources); s.sr = SR
            return
        repo = str(work / 'msst/repo')
        if repo not in sys.path: sys.path.append(repo)
        import yaml
        from ml_collections import ConfigDict
        from utils.settings import get_model_from_config
        s.kind, conf, ckpt = MODELS[base]
        s.net, s.conf = get_model_from_config(s.kind, str(work / 'ckpt' / conf))
        w = torch.load(work / 'ckpt' / ckpt, map_location='cpu', weights_only=True)   # never runs code in the file
        for k in ('state', 'state_dict', 'model_state_dict'):
            if k in w: w = w[k]
        s.net.load_state_dict({k: v.float() if v.is_floating_point() else v for k, v in w.items()}, strict=True)
        s.net = s.net.to(device).eval(); s.sr = int(s.conf.audio.get('sample_rate', SR))
        s.sources = list(s.conf.training.instruments)
        for o in ('-o2', '-o4'):
            if o in s.opts: s.conf.inference.num_overlap = int(o[2])
        if batch: s.conf.inference.batch_size = batch

    def __call__(s, mix, track=None):
        """mix [2, n] float32 at 44.1 kHz -> every source of the model [k, 2, n] at 44.1 kHz."""
        if '-tta' in s.opts:
            return (s.one(mix) + s.one(np.ascontiguousarray(mix[::-1]))[:, ::-1] - s.one(-mix)) / 3
        return s.one(mix)

    def one(s, mix):
        n = mix.shape[-1]
        with torch.no_grad():
            if parse(s.name)[0] == 'htdemucs':   # as the app does it: demucs.separate's normalization, shifts=0, overlap=0.25
                from demucs.apply import apply_model
                x = torch.from_numpy(mix); ref = x.mean(0); m, d = ref.mean(), ref.std()
                y = apply_model(s.net, ((x - m) / d)[None], device=s.device, shifts=0, split=True, overlap=.25)[0]
                return (y * d + m).cpu().numpy()
            from utils.model_utils import demix
            out = demix(s.conf, s.net, resample(mix, SR, s.sr), s.device, s.kind)
            got = {k: fit(resample(np.asarray(out[k]), s.sr, SR), n) for k in s.sources if k in out}
            left = [k for k in s.sources if k not in got]   # a one-target model (kim): the rest is the mix minus it
            assert len(left) <= 1, (s.name, left)
            for k in left: got[k] = mix - sum(got.values())
            return np.stack([got[k] for k in s.sources])


class Saved:
    """A combination of saved stems: "mix:vocals/other=a;bass/drums=b+c" (b+c: their average)."""
    def __init__(s, name, work, seconds):
        s.name, s.sources, s.dir = name, STEMS, work / f'saved{int(seconds or 0)}'
        s.plan = {}
        for part in name[4:].split(';'):
            stems, models = part.split('=')
            for x in (STEMS if stems == 'all' else stems.split('/')): s.plan[x] = models.split('+')
        assert sorted(s.plan) == sorted(STEMS), name

    def __call__(s, mix, track):
        got = {m: np.load(s.dir / m / f'{track}.npy').astype('f4') for m in {m for v in s.plan.values() for m in v}}
        return np.stack([np.mean([got[m][STEMS.index(x)] for m in s.plan[x]], 0) for x in STEMS])


def add_up(mix, src, nfft=4096, hop=1024, power=2, sources=None):
    """Mixture consistency: each bin's leftover (mix - sum of the stems) goes back to the stems by their power there
    (power=1: by magnitude; power=0 with sources: all of it to other)."""
    w = torch.hann_window(nfft, dtype=torch.float64)
    S = lambda x: torch.stft(torch.from_numpy(x.astype('f8')), nfft, hop, window=w, return_complex=True)
    if power == 0:
        out = src.astype('f8').copy(); out[sources.index('other')] += mix - src.sum(0); return out.astype('f4')
    left = S(mix - src.sum(0)); P = torch.stack([S(x).abs() ** power for x in src])
    tot = P.sum(0); share = torch.where(tot > 1e-20, P / tot.clamp_min(1e-20), 1 / len(src))
    n = mix.shape[-1]
    out = np.stack([x + torch.istft(left * g, nfft, hop, window=w, length=n).numpy() for x, g in zip(src, share)])
    out += (mix - out.sum(0)) / len(src)   # what float rounding left
    return out.astype('f4')


def four(sources, src):
    """-> {vocals, bass, drums, other}: sources we have no separate slot for are part of other."""
    out = {k: np.zeros_like(src[0]) for k in STEMS}
    for k, x in zip(sources, src): out[k if k in STEMS else 'other'] += x
    return out


def sdr(ref, est): return float(10 * np.log10((np.sum(ref.astype('f8') ** 2) + 1e-8) / (np.sum((ref.astype('f8') - est) ** 2) + 1e-8)))


def low(x):
    """Below 150 Hz: where the kick and the bass fight."""
    from scipy.signal import butter, sosfiltfilt
    return sosfiltfilt(butter(6, 150, fs=SR, output='sos'), x, axis=-1)


def bleed_full(ref, est, device):
    from utils.metrics import bleed_full as f
    return [float(v) for v in f(ref, est, device=device)]


def db(x): return 20 * np.log10(np.sqrt(np.mean(np.square(x, dtype='f8'))) + 1e-30)


def read(path, start=0, seconds=None):
    """Any audio file as [2, n] float32 at 44.1 kHz, through FFmpeg."""
    import subprocess
    cmd = ['ffmpeg', '-v', 'error', '-ss', str(start)] + (['-t', str(seconds)] if seconds else []) + \
          ['-i', str(path), '-vn', '-ac', '2', '-ar', str(SR), '-f', 'f32le', '-']
    return np.frombuffer(subprocess.run(cmd, check=True, capture_output=True).stdout, 'f4').reshape(-1, 2).T.copy()


def cmd_time(a):
    mix = read(a.file, a.start, a.seconds); secs = mix.shape[-1] / SR
    for name in a.models:
        t = time.time(); m = Model(name, a.device, a.work, a.batch); load = time.time() - t
        m(mix[:, :SR * 12]); t = time.time(); src = m(mix); dt = time.time() - t
        t = time.time(); s2 = add_up(mix, src); tc = time.time() - t
        par = sum(p.numel() for p in m.net.parameters()) / 1e6
        mem = torch.mps.driver_allocated_memory() / 1e9 if a.device == 'mps' else 0
        say(f'{name:14s} {a.device}  {dt / secs * 60:6.1f} s per minute of audio ({secs / dt:.1f}x real time), load {load:.1f} s, '
            f'{par:.0f} M params, GPU memory {mem:.1f} GB | adds up: raw {db(mix - src.sum(0)) - db(mix):.1f} dB under the mix, '
            f'after {db(mix - s2.astype("f8").sum(0)):.0f} dBFS (+{tc / secs * 60:.1f} s per minute)')
        del m
        if a.device == 'mps': torch.mps.empty_cache()


def cmd_musdb(a):
    import soundfile as sf
    sys.path.append(str(a.work / 'msst/repo'))
    tracks = sorted(p for p in a.folder.iterdir() if (p / 'mixture.wav').exists())
    if a.limit: tracks = tracks[::max(1, len(tracks) // a.limit)][:a.limit]
    out = a.work / f'{a.name}.csv'
    done = {(r['model'], r['track']) for r in csv.DictReader(open(out))} if out.exists() and not a.save_only else set()
    keep = lambda m, t: a.work / f'saved{int(a.seconds or 0)}' / m / f'{t.name}.npy'
    if a.save_only: done = {(m, t.name) for m in a.models for t in tracks if keep(m, t).exists()}
    f = open(out, 'a', newline=''); w = csv.writer(f)
    if not done and out.stat().st_size == 0: w.writerow('model track stem way sdr low_sdr bleedless fullness seconds time'.split())
    todo = [(m, t) for m in a.models for t in tracks if (m, t.name) not in done]; k = 0; t0 = time.time(); cur = None
    say(len(todo), 'runs to do,', len(done), 'already scored in', out)
    for name, t in todo:
        if cur is None or cur.name != name:
            cur = None
            if a.device == 'mps': torch.mps.empty_cache()
            cur = Saved(name, a.work, a.seconds) if name.startswith('mix:') else Model(name, a.device, a.work, a.batch)
        n = sf.info(t / 'mixture.wav').frames; k0 = max(0, n - int(a.seconds * SR)) // 2 if a.seconds else 0
        rd = lambda s: sf.read(t / f'{s}.wav', dtype='float32', always_2d=True, start=k0, stop=n - k0)[0].T
        mix = rd('mixture'); refs = {s: rd(s) for s in STEMS}; lows = {s: low(refs[s]) for s in ('bass', 'drums')}
        t1 = time.time(); src = cur(mix, t.name); dt = time.time() - t1; rows = []; line = []
        if a.save or a.save_only:
            keep(name, t).parent.mkdir(parents=True, exist_ok=True)
            np.save(keep(name, t), np.stack([four(cur.sources, src)[x] for x in STEMS]).astype('f2'))
        if a.save_only:
            k += 1; say(f'[{k}/{len(todo)}] {name}  {t.name[:34]:34s} {dt:.0f} s, saved'); continue
        ways = {'raw': lambda: src, 'sum': lambda: add_up(mix, src), 'sum1': lambda: add_up(mix, src, power=1),
                'toother': lambda: add_up(mix, src, power=0, sources=cur.sources)}
        for way in a.ways:
            x = ways[way]()
            est = four(cur.sources, x)
            for s in STEMS:
                if db(refs[s]) < -60: continue   # not in this excerpt: an SDR against silence means nothing
                b = bleed_full(refs[s], est[s], a.device)
                rows.append([name, t.name, s, way, sdr(refs[s], est[s]), sdr(lows[s], low(est[s])) if s in lows and db(lows[s]) > -60 else '',
                             *b, mix.shape[-1] / SR, dt])
            line.append(f"{way} " + ' '.join(f'{r[2][0]} {r[4]:.1f}' for r in rows if r[3] == way))
        w.writerows(rows); f.flush(); k += 1
        say(f'[{k}/{len(todo)}] {name}  {t.name[:34]:34s} {dt:.0f} s | SDR {" | ".join(line)} | '
            f'about {(time.time() - t0) / k * (len(todo) - k) / 60:.0f} min left')
    say('done')


def cmd_table(a):
    from collections import defaultdict
    D = defaultdict(list)
    for r in csv.DictReader(open(a.work / f'{a.name}.csv')):
        for c in ('sdr', 'low_sdr', 'bleedless', 'fullness'):
            if r[c]: D[r['model'], r['way'], c, r['stem']].append(float(r[c]))
        D[r['model'], r['way'], 'speed', ''].append(float(r['time']) / float(r['seconds']) * 60)
    models = list(dict.fromkeys(k[0] for k in D)); W = list(dict.fromkeys(k[1] for k in D)); wid = max(map(len, models)) + 2
    for c, how in (('sdr', np.mean), ('low_sdr', np.mean), ('bleedless', np.mean), ('fullness', np.mean)):
        print(f'\n{c} (mean over tracks)'); st = [s for s in STEMS if any(k[2] == c and k[3] == s for k in D)]
        print(f'{"":{wid + 8}s}' + ''.join(f'{s:>9s}' for s in st) + '      avg   tracks  s/min')
        for m in models:
            for way in W:
                v = [how(D[m, way, c, s]) for s in st if D.get((m, way, c, s))]
                if v: print(f'{m:{wid}s}{way:8s}' + ''.join(f'{x:9.2f}' for x in v) +
                            f'{np.mean(v):9.2f}{len(D[m, way, c, st[0]]):9d}{np.mean(D[m, way, "speed", ""]):7.1f}')


def cmd_split(a):
    import soundfile as sf
    mix = read(a.file, a.start, a.seconds); a.out.mkdir(parents=True, exist_ok=True)
    for name in a.models:
        m = Model(name, a.device, a.work, a.batch); x = add_up(mix, m(mix))
        for s, y in four(m.sources, x).items(): sf.write(a.out / f'{name}.{s}.wav', y.T, SR, 'FLOAT')
        say(name, 'done')


def cmd_ref(a):
    mix = read(a.file, a.start, a.seconds); a.out.mkdir(parents=True, exist_ok=True)
    mix.tofile(a.out / 'mix.f32')   # left channel, then right
    say('mix', mix.shape[-1], 'samples')
    if a.mix_only: return
    for name in a.models:
        m = Model(name, a.device, a.work, a.batch); t = time.time()
        if a.model_mix:
            from utils.model_utils import demix
            import julius
            m48 = np.fromfile(a.model_mix, 'f4').reshape(2, -1)
            with torch.no_grad():
                out = demix(m.conf, m.net, m48, m.device, m.kind)
            raw48 = np.stack([np.asarray(out[k], dtype='f4') for k in m.sources])
            np.save(a.out / f'{name}.raw48.npy', raw48)
            raw = fit(julius.resample_frac(torch.from_numpy(raw48), m.sr, SR).numpy(), mix.shape[-1])
        else:
            raw = m(mix)
        say(name, f'raw in {time.time() - t:.0f} s', m.sources); np.save(a.out / f'{name}.raw.npy', raw.astype('f4'))
        if not a.raw_only:
            t = time.time(); np.save(a.out / f'{name}.sum.npy', add_up(mix, raw)); say(name, f'add_up in {time.time() - t:.0f} s')
        del raw


def cmd_cmp(a):
    for name in a.models:
        ref = np.load(a.out / f'{name}.{a.way}.npy', mmap_mode='r')
        import json
        srcs = json.loads((a.work / 'onnx' / f'{parse(name)[0]}.json').read_text())['stems']   # the sidecar's order = the model's
        worst = None
        # a stem under -80 dBFS RMS is silent: its error is scored against the mix's level instead (the user's rule,
        # 2026-12-17: float rounding on a -114 dBFS stem can't reach 60 dB of its own level)
        mixp = a.out / 'mix.f32'
        mix_e = np.sum(np.fromfile(mixp, 'f4').astype('f8') ** 2) if mixp.exists() else None
        for k, stem in enumerate(srcs):
            got = np.fromfile(a.rustdir / f'{stem}.f32', 'f4').reshape(-1, 2).T
            r = np.asarray(ref[k])
            assert got.shape == r.shape, (stem, got.shape, r.shape)
            p = np.sum(r.astype('f8') ** 2); e = np.sum((r.astype('f8') - got) ** 2)
            db = 10 * np.log10(max(p, 1e-30) / max(e, 1e-30)); lvl = 10 * np.log10(max(p / r.size, 1e-30))
            note = ''
            if lvl < -80 and mix_e is not None:
                score = 10 * np.log10(mix_e / max(e, 1e-30)); note = f' (silent: {lvl:.0f} dBFS; {score:.1f} dB vs the mix)'
            else:
                score = db; note = f' ({lvl:.0f} dBFS)'
            worst = score if worst is None else min(worst, score)
            print(f'{name} {a.way} {stem}: {db:.1f} dB, max diff {np.max(np.abs(r - got)):.2e}{note}')
        print(f'{name} {a.way} worst: {worst:.1f} dB ({"OK" if worst >= 60 else "UNDER 60"})')


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    q = p.add_subparsers(dest='cmd', required=True)
    for c in ('time', 'musdb', 'table', 'split', 'ref', 'cmp'):
        s = q.add_parser(c); s.add_argument('--work', type=Path, default=HERE.parent / 'logs/stems21')
        s.add_argument('--device', default='mps'); s.add_argument('--batch', type=int); s.add_argument('--limit', type=int)
        s.add_argument('--models', type=lambda v: v.split(','), default=list(MODELS))
        s.add_argument('--name', default='musdb'); s.add_argument('--save', action='store_true')
        s.add_argument('--save-only', action='store_true'); s.add_argument('--ways', type=lambda v: v.split(','), default=['raw', 'sum'])
        s.add_argument('--start', type=float, default=0); s.add_argument('--seconds', type=float)
        if c in ('time', 'split', 'ref'): s.add_argument('file', type=Path)
        if c in ('split', 'ref', 'cmp'): s.add_argument('out', type=Path)
        if c == 'ref': s.add_argument('--raw-only', action='store_true'); s.add_argument('--mix-only', action='store_true'); s.add_argument('--model-mix', type=Path)
        if c == 'cmp': s.add_argument('rustdir', type=Path); s.add_argument('--way', default='sum', choices=['raw', 'sum', 'raw48'])
        if c == 'musdb': s.add_argument('folder', type=Path)
    a = p.parse_args(); globals()['cmd_' + a.cmd](a)
