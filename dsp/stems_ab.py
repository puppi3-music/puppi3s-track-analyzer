#!/usr/bin/env python3
"""A blind listening test of the stem models: which letter is which model is only in key.json.

  stems_ab.py make LIST.txt OUT [--models a,b,c] [--seconds 25]     LIST: one audio file per line, "file @ 1:30" to
                                                                    choose where the excerpt starts
  stems_ab.py score OUT SCORES.json                                 (the page's Copy button gives the scores)

OUT/listen.html opens by double-click: it plays every version in step and keeps the scores in the browser. The same
audio is in OUT/audio/ as FLAC. Each model gets 10 s of music before and after the excerpt, and its stems add up to
the track (stems_ref.add_up; "model:raw" leaves that out). All versions of a track share one gain.
A version can be a combination, as stems_ref.py's: "mix:vocals/other=subroformer;bass/drums=subroformer+scformer"
(a+b: their raw stems averaged, then added up). Each model runs once per excerpt; its raw stems are kept in
OUT/raw/<model>/ (float32), so combinations reuse them and a stopped run picks up where it was.
"""
import argparse, base64, io, json, random, re, sys
from collections import defaultdict
from pathlib import Path
import numpy as np
import stems_ref as R

PAD = 10
ITEMS = [('drums', 'Drums', 'Is the kick whole and punchy? Any bass notes or melody in it?'),
         ('bass', 'Bass', 'Is it full and steady? Can you hear the kick in it, or holes where the kick hits?'),
         ('nodrums', 'Everything but drums', 'What you get with the drums muted: any kick or hats left over?'),
         ('other', 'Other', 'Synths and pads: full, or thin and watery?'),
         ('vocals', 'Vocals', 'Skip it if the track has none (then it should be near silent)')]


def where(mix, secs):
    """The excerpt with the most low end: kick and bass together."""
    p = np.cumsum(np.concatenate([[0], (R.low(mix) ** 2).sum(0)])); n = int(secs * R.SR)
    a = np.arange(PAD * R.SR, mix.shape[-1] - n - PAD * R.SR, R.SR)
    return float(a[np.argmax(p[a + n] - p[a])] / R.SR) if len(a) else 0.0


def plan(v):
    """A version -> ({stem: [models to average]}, way): "scformer", "sw:raw", "mix:vocals/other=a;bass/drums=a+b"."""
    way = 'raw' if v.endswith(':raw') else 'sum'; v = v.removesuffix(':raw')
    if not v.startswith('mix:'): return {i: [v] for i in R.STEMS}, way
    pl = {}
    for part in v[4:].split(';'):
        stems, models = part.split('=')
        for i in (R.STEMS if stems == 'all' else stems.split('/')): pl[i] = models.split('+')
    if sorted(pl) != sorted(R.STEMS): sys.exit(f'{v}: name each of {", ".join(R.STEMS)} once')
    return pl, way


def make(a):
    import soundfile as sf, torch
    tracks = []
    for l in a.list.read_text().splitlines():
        l = l.strip()
        if not l or l.startswith('#'): continue
        m = re.match(r'(.*?)\s+@\s*(?:(\d+):)?([\d.]+)$', l)
        p = Path(m[1] if m else l).expanduser()
        if not p.exists(): sys.exit(f'Not found: {p}')
        tracks.append((p, int(m[2] or 0) * 60 + float(m[3]) if m else None))
    (a.out / 'audio').mkdir(parents=True, exist_ok=True); (a.out / 'data').mkdir(exist_ok=True)
    clips = []
    for p, t in tracks:
        mix = R.read(p); t = where(mix, a.seconds) if t is None else t
        s = max(0, int((t - PAD) * R.SR)); e = int((t + a.seconds + PAD) * R.SR); o = int(t * R.SR) - s
        clips.append((p, t, mix[:, s:e], o)); R.say(f'{p.stem[:50]}: {int(t // 60)}:{t % 60:04.1f}')
    plans = {v: plan(v) for v in a.models}
    runs = list(dict.fromkeys(m for p, _ in plans.values() for ms in p.values() for m in ms))
    raw = lambda m, k: a.out / 'raw' / m / f'{k + 1}.npy'
    same = json.dumps([[str(p), t, a.seconds] for p, t, _, _ in clips])
    if (a.out / 'raw/clips.json').exists() and (a.out / 'raw/clips.json').read_text() != same:
        sys.exit(f'{a.out}/raw holds stems of other excerpts: delete it or pick another OUT')
    (a.out / 'raw').mkdir(parents=True, exist_ok=True); (a.out / 'raw/clips.json').write_text(same)
    for name in runs:   # a model at a time: only one is in memory
        todo = [k for k in range(len(clips)) if not raw(name, k).exists()]
        if not todo: R.say(f'{name}: already done'); continue
        m = R.Model(name, a.device, a.work, a.batch); raw(name, 0).parent.mkdir(parents=True, exist_ok=True)
        for k in todo:
            x = R.four(m.sources, m(clips[k][2])); np.save(raw(name, k), np.stack([x[i] for i in R.STEMS]).astype('f4'))
            R.say(f'{name}: {k + 1} of {len(clips)}')
        del m; torch.mps.empty_cache() if a.device == 'mps' else None
    rnd = random.SystemRandom(); key = {}; info = []
    for k, (p, t, mix, o) in enumerate(clips):
        got = {}
        for v, (pl, way) in plans.items():
            src = {m: np.load(raw(m, k)) for m in {m for ms in pl.values() for m in ms}}
            x = np.stack([np.mean([src[m][j] for m in pl[i]], 0) for j, i in enumerate(R.STEMS)])
            x = dict(zip(R.STEMS, x if way == 'raw' else R.add_up(mix, x)))
            x['nodrums'] = x['bass'] + x['other'] + x['vocals']
            got[v] = {i: y[:, o:o + int(a.seconds * R.SR)] for i, y in x.items()}
        vs = list(a.models); rnd.shuffle(vs); L = [chr(65 + i) for i in range(len(vs))]; key[str(k + 1)] = dict(zip(L, vs))
        orig = mix[:, o:o + int(a.seconds * R.SR)]
        g = .97 / max(.97, np.abs(orig).max(), *(np.abs(y).max() for v in vs for y in got[v].values()))
        data = {}
        def put(nm, y):
            f = a.out / 'audio' / f'{k + 1:02d}-{nm}.flac'; sf.write(f, (y * g).T, R.SR, 'PCM_24')
            data[nm] = base64.b64encode(f.read_bytes()).decode()
        put('original', orig)
        for l, v in zip(L, vs):
            for i, _, _ in ITEMS: put(f'{i}-{l}', got[v][i])
        (a.out / 'data' / f'{k + 1}.js').write_text(f'got({k + 1},{json.dumps(data)})')
        info.append({'n': k + 1, 'name': p.stem, 'at': f'{int(t // 60)}:{int(t % 60):02d}', 'letters': L})
    (a.out / 'key.json').write_text(json.dumps(key, indent=1))
    page = (Path(__file__).parent / 'stems_ab.html').read_text()
    (a.out / 'listen.html').write_text(page.replace('/*DATA*/', f'const ID={json.dumps(a.out.name + str(rnd.random()))},'
        f'TRACKS={json.dumps(info)},ITEMS={json.dumps(ITEMS)};'))
    R.say('done: open', a.out / 'listen.html')


def score(a):
    key = json.loads((a.out / 'key.json').read_text()); S = json.loads(a.scores.read_text()); D = defaultdict(list); notes = []
    for k, v in S.items():   # "track|item|letter": 1-5, "track|item|note": text
        t, i, l = k.split('|')
        if l == 'note': notes.append((t, i, re.sub(r'\b([A-H])\b', lambda m: f"{m[1]} ({key[t].get(m[1], '?')})", v)))
        else: D[key[t][l], i].append(v)
    ms = sorted({m for m, _ in D}, key=lambda m: -np.mean([x for (n, _), v in D.items() if n == m for x in v]))
    print(f'{"":20s}' + ''.join(f'{i:>10s}' for i, _, _ in ITEMS) + '       all')
    for m in ms:
        al = [x for i, _, _ in ITEMS for x in D.get((m, i), [])]
        print(f'{m:20s}' + ''.join(f'{np.mean(D[m, i]):7.2f}/{len(D[m, i]):<2d}' if D.get((m, i)) else f'{"-":>10s}' for i, _, _ in ITEMS) + f'{np.mean(al):10.2f}')
    for t, i, n in notes: print(f'track {t}, {i}: {n}')


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    q = p.add_subparsers(dest='cmd', required=True)
    m = q.add_parser('make'); m.add_argument('list', type=Path); m.add_argument('out', type=Path)
    m.add_argument('--models', type=lambda v: v.split(','), default=list(R.MODELS)); m.add_argument('--seconds', type=float, default=25)
    m.add_argument('--work', type=Path, default=R.HERE.parent / 'logs/stems21'); m.add_argument('--device', default='mps')
    m.add_argument('--batch', type=int, default=1)
    s = q.add_parser('score'); s.add_argument('out', type=Path); s.add_argument('scores', type=Path)
    a = p.parse_args(); globals()[a.cmd](a)
