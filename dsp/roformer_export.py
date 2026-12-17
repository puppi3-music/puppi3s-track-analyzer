"""Export SubRoformer perceptual (sub_roformer, MIT weights) or BS-RoFormer SW (bs_roformer, reference only: its weights
have no licence, so its ONNX file stays on this machine) to ONNX: the network only, for the Rust side.

As in dsp/scformer_export.py, the signal processing before and after the network stays outside (Rust does it), so the
graph is plain tensor maths with one fixed shape per chunk (CoreML wants static shapes). A JSON sidecar next to the
ONNX file (OUT with .json) holds everything Rust needs: rate, chunk, overlap, stems and their order, the front end and
the tensor layouts.

    python dsp/roformer_export.py subroformer-p OUT.onnx --work logs/stems21 [--check AUDIO ...]
    python dsp/roformer_export.py sw OUT.onnx --work logs/stems21 [--check AUDIO ...]

--work holds msst/repo (the MSST checkout) and ckpt/ (configs and checkpoints), as dsp/stems_ref.py uses them.
--check: one chunk from the middle of each AUDIO (resampled to the model's rate with soxr) through PyTorch's whole
forward, and through the same model with its network swapped for the ONNX file on the CPU; prints the SNR between
them per stem (the bar is 60 dB).

SubRoformer's front end (checked 2026-12-16): the config's "learnable STFT" is not learned: the config sets no
stft_backend, so it resolves to torch.stft, and the checkpoint has no stft_transform.w. The waveform filterbank before
it (dsp3) is not a plain convolution either: an analytic signal by FFT over the whole chunk, 128 fixed FIR band-passes
of 48000 taps run by FFT convolution, a fixed-point demodulation per band and decimation by 60. Its filters are
firwin2 designs, but the checkpoint stores them in float16 and loading overwrites the computed ones, so Rust must use
the stored values: OUT with .frontend.bin holds them (float32, little-endian, offsets in the sidecar).

SubRoformer: input "features" [1, 128, 201, 128] = (channel, 32-point STFT bin, re/im) x frames x bands, channel
index (c * 32 + f) * 2 + ri; output "mask" [1, 4, 128, 201, 128], the complex masks in the same layout.
SW: input "spec" [1, 1151, 4100] = frames x (bin, channel, re/im), index (f * 2 + c) * 2 + ri; output "mask"
[1, 6, 1151, 4100] in the same layout.
"""

import argparse
import contextlib
import json
import sys
from pathlib import Path

import numpy as np
import torch
from einops import rearrange
from torch import nn

MODELS = {
    'subroformer-p': ('sub_roformer', 'subroformer_base_4stem_silu.yaml', 'sub_roformer_base_4stem_silu.ckpt', 2),
    'sw': ('bs_roformer', 'BS-Rofo-SW-Fixed.yaml', 'BS-Rofo-SW-Fixed.ckpt', 2),
}


def model(work, name):
    work = Path(work)
    sys.path.append(str(work / 'msst/repo'))
    from utils.settings import get_model_from_config
    kind, conf, ckpt, _ = MODELS[name]
    net, conf = get_model_from_config(kind, str(work / 'ckpt' / conf))
    w = torch.load(work / 'ckpt' / ckpt, map_location='cpu', weights_only=True)  # never runs code in the file
    for k in ('state', 'state_dict', 'model_state_dict'):
        if k in w:
            w = w[k]
    net.load_state_dict({k: v.float() if v.is_floating_point() else v for k, v in w.items()}, strict=True)
    return net.eval(), conf


# What CoreML can't take, written as maths it can (export only; checked 2026-12-16 at verbose level, ONNX Runtime
# 1.32): Gather with a scalar index on rank-5 data (SubRoformer's RoPE.rotate: x[..., 0]), ReduceL2 (torch.norm,
# F.normalize), Expand (F.normalize's expand_as), empty Slices and Neg (rotary_embedding_torch's apply_rotary_emb and
# rotate_half, whose rotation covers the whole head: t_left and t_right are empty). Each rewrite runs the same
# arithmetic but the L2 norms (a sum and a square root instead of torch's norm kernel: rounding only).

def l2(x, dim):
    return torch.sqrt((x * x).sum(dim=dim, keepdim=True))


def rope_rotate(self, x, w):
    """sub_roformer.RoPE.rotate with slices of the last axis instead of indexing it."""
    x0, x1, w0, w1 = x.narrow(-1, 0, 1), x.narrow(-1, 1, 1), w.narrow(-1, 0, 1), w.narrow(-1, 1, 1)
    return torch.cat([w0 * x0 - w1 * x1, w0 * x1 + w1 * x0], dim=-1)


def rmsnorm2d(self, x):
    """sub_roformer.RMSNorm2d.forward."""
    return x / (l2(x, 1) * (x.shape[1] ** -0.5) + self.eps) * self.scale


def grn(self, x):
    """sub_roformer.GRN.forward."""
    gx = l2(x, 1)
    return self.gamma * (x * (gx / (gx.mean(dim=-1, keepdim=True) + 1e-6))) + self.beta + x


def rmsnorm(self, x):
    """bs_roformer.RMSNorm.forward (F.normalize: x / max(|x|, 1e-12))."""
    return x / l2(x, -1).clamp_min(1e-12) * self.scale * self.gamma


def rotary(freqs, t, start_index=0, scale=1., seq_dim=-2):
    """rotary_embedding_torch.apply_rotary_emb for a rotation over the whole last axis."""
    rot_dim, seq_len = freqs.shape[-1], t.shape[seq_dim]
    assert start_index == 0 and rot_dim == t.shape[-1], (start_index, rot_dim, t.shape)
    freqs = freqs[-seq_len:].to(t)
    p = t.reshape(*t.shape[:-1], -1, 2)
    half = torch.cat([p.narrow(-1, 1, 1) * -1., p.narrow(-1, 0, 1)], dim=-1).reshape(t.shape)
    return (t * freqs.cos() * scale) + (half * freqs.sin() * scale)


# WebGPU (2026-12-16): a Split into SW's 62 bands fails ("AddVariableImpl": a shader binds one buffer per output),
# and a Concat of 62 inputs would hit the same limit. Bands are taken one Slice at a time and joined 8 at a time:
# the same values, no arithmetic.

def cat8(xs, dim):
    while len(xs) > 1:
        xs = [torch.cat(xs[i:i + 8], dim=dim) if len(xs[i:i + 8]) > 1 else xs[i] for i in range(0, len(xs), 8)]
    return xs[0]


def band_split(self, x):
    """bs_roformer.BandSplit.forward."""
    outs, at = [], 0
    for n, to_feature in zip(self.dim_inputs, self.to_features):
        outs.append(to_feature(x.narrow(-1, at, n)).unsqueeze(-2))
        at += n
    return cat8(outs, -2)


def mask_estimator(self, x):
    """bs_roformer.MaskEstimator.forward."""
    return cat8([mlp(x.narrow(-2, i, 1).squeeze(-2)) for i, mlp in enumerate(self.to_freqs)], -1)


@contextlib.contextmanager
def for_coreml(name):
    """The rewrites above in place of the originals, for the export only."""
    if MODELS[name][0] == 'sub_roformer':
        mod = sys.modules['models.sub_roformer.sub_roformer']
        swaps = [(mod.RoPE, 'rotate', rope_rotate), (mod.RMSNorm2d, 'forward', rmsnorm2d), (mod.GRN, 'forward', grn)]
    else:
        import rotary_embedding_torch.rotary_embedding_torch as rt
        mod = sys.modules['models.bs_roformer.bs_roformer']
        swaps = [(mod.RMSNorm, 'forward', rmsnorm), (rt, 'apply_rotary_emb', rotary),
                 (mod.BandSplit, 'forward', band_split), (mod.MaskEstimator, 'forward', mask_estimator)]
    old = [(o, k, getattr(o, k)) for o, k, _ in swaps]
    for o, k, f in swaps:
        setattr(o, k, f)
    try:
        yield
    finally:
        for o, k, f in old:
            setattr(o, k, f)


# SubRoformer (sub_roformer.SBRoformer, dsp3 front end, analysis_type stft, mask_mode features)

class SubCore(nn.Module):
    """SBRoformer.predict_mask: the 32-point STFT's features -> the stems' masks."""

    def __init__(self, m):
        super().__init__()
        self.m = m

    def forward(self, features):
        return self.m.predict_mask(features)


def sub_features(m, chunk):
    """SBRoformer.separate up to predict_mask, for a [1, 2, L] chunk."""
    return m.analysis(m.sb_filter.analysis(m.pad_audio(chunk, m.sb_factor)))


def sub_run(m, chunk, net):
    """SBRoformer.separate with predict_mask replaced by net (features -> mask)."""
    keep = m.predict_mask
    m.predict_mask = net
    try:
        return m.separate(chunk)
    finally:
        m.predict_mask = keep


def sub_side(m, conf, out, frames):
    sb = m.sb_filter
    w, up, fc = (t.detach().float().numpy().astype('<f4') for t in (sb.w, sb.up, sb.f_center))
    blob = out.with_suffix('.frontend.bin')
    with open(blob, 'wb') as f:
        for a in (w, up, fc):
            f.write(a.tobytes())
    return {
        'front_end': 'subband',
        'subband': {
            'about': 'SBRoformer dsp3 (frontend/subband/dsp3/subband_fast_triangle.py) on each channel: '
                     'pad the chunk with zeros to a multiple of factor; analytic signal (fft, bins 1..L/2-1 doubled, '
                     'L/2+1.. zeroed, ifft); per band polyphase_fftconvolve with filters[band] and stride factor, '
                     'then shift_frequency by -centre (fixed point: phase step round(|f| * 2^32 + sr/2) div sr, '
                     'signed, wrapped to 32 bits; sample index n * factor). Synthesis: polyphase_fftupsample of '
                     'band * factor with upsample, shift_frequency by +centre at the full rate, sum over bands, real '
                     'part, trimmed to the chunk.',
            'factor': int(sb.factor),
            'bands': int(w.shape[0]),
            'bandpass_len': int(w.shape[1]),
            'upsample_len': int(up.shape[0]),
            'file': blob.name,
            'filters': {'offset': 0, 'shape': list(w.shape)},
            'upsample': {'offset': w.nbytes, 'shape': list(up.shape)},
            'centres_hz': {'offset': w.nbytes + up.nbytes, 'shape': list(fc.shape)},
        },
        'stft': {'about': 'torch.stft on each complex band signal, then the inverse with length = band length',
                 'n_fft': m.n_fft, 'hop': m.stft_hop_length, 'window': 'hann, periodic', 'center': True,
                 'pad_mode': 'reflect', 'normalized': True, 'onesided': False, 'input': 'complex'},
        'mask': 'complex product with the features, then the inverse STFT, then the subband synthesis',
        'input': {'name': 'features', 'shape': [1, m.feature_dim, frames, int(w.shape[0])],
                  'layout': 'b (c f ri) t k'},
        'output': {'name': 'mask', 'shape': [1, m.num_stems, m.feature_dim, frames, int(w.shape[0])],
                   'layout': 'b n (c f ri) t k'},
    }


# BS-RoFormer SW (bs_roformer.BSRoformer)

class SWCore(nn.Module):
    """BSRoformer.forward between the STFT and the masking (eval, every stem)."""

    def __init__(self, m):
        super().__init__()
        self.m = m

    def forward(self, x):
        m = self.m
        x = m.band_split(x)
        for i, block in enumerate(m.layers):
            assert len(block) == 2 and not m.skip_connection
            time_t, freq_t = block
            x = rearrange(x, 'b t f d -> b f t d')
            b, f = x.shape[:2]
            x = time_t(x.reshape(b * f, *x.shape[2:])).reshape(b, f, *x.shape[2:])
            x = rearrange(x, 'b f t d -> b t f d')
            b, t = x.shape[:2]
            x = freq_t(x.reshape(b * t, *x.shape[2:])).reshape(b, t, *x.shape[2:])
        x = m.final_norm(x)
        return torch.stack([fn(x) for fn in m.mask_estimators], dim=1)


def sw_spec(m, chunk):
    """[1, 2, L] -> (the STFT [2, 1025, T] complex, the network's input [1, T, 4100])."""
    s = torch.stft(chunk[0], **m.stft_kwargs, window=m.stft_window_fn(device='cpu'), return_complex=True)
    x = rearrange(torch.view_as_real(s), 's f t c -> t (f s c)')[None]
    return s, x


def sw_run(m, chunk, net):
    """BSRoformer.forward written out, with the network (spec -> mask) as net."""
    s, x = sw_spec(m, chunk)
    mask = rearrange(net(x), 'b n t (f c) -> b n f t c', c=2)
    spec = rearrange(s, 's f t -> (f s) t')[None, None]
    y = spec * torch.view_as_complex(mask.contiguous())
    y = rearrange(y, 'b n (f s) t -> (b n s) f t', s=m.audio_channels)
    if m.zero_dc:
        y[:, 0] = 0.
    a = torch.istft(y, **m.stft_kwargs, window=m.stft_window_fn(device='cpu'), return_complex=False,
                    length=chunk.shape[-1])
    return rearrange(a, '(b n s) t -> b n s t', s=m.audio_channels, n=mask.shape[1])


def sw_side(m, frames):
    k = m.stft_kwargs
    bins = k['n_fft'] // 2 + 1
    return {
        'front_end': 'stft',
        'stft': {'n_fft': k['n_fft'], 'hop': k['hop_length'], 'win_length': k['win_length'],
                 'window': 'hann, periodic', 'center': True, 'pad_mode': 'reflect',
                 'normalized': bool(k['normalized']), 'onesided': True},
        'mask': 'complex product with the STFT, bin 0 zeroed' if m.zero_dc else 'complex product with the STFT',
        'zero_dc': bool(m.zero_dc),
        'input': {'name': 'spec', 'shape': [1, frames, bins * 2 * 2], 'layout': 'b t (f s ri)'},
        'output': {'name': 'mask', 'shape': [1, len(m.mask_estimators), frames, bins * 2 * 2],
                   'layout': 'b n t (f s ri)'},
    }


def load_chunk(path, sr, L):
    """The middle L samples of path at sr, [1, 2, L] float32."""
    import soundfile as sf
    y, r = sf.read(path, dtype='float32', always_2d=True)
    y = y[:, :2] if y.shape[1] > 1 else np.repeat(y, 2, 1)
    if r != sr:
        import soxr
        y = soxr.resample(y, r, sr, quality='VHQ').astype('f4')
    mid = max(0, y.shape[0] // 2 - L // 2)
    y = y[mid:mid + L]
    if y.shape[0] < L:
        y = np.pad(y, ((0, L - y.shape[0]), (0, 0)))
    return torch.from_numpy(np.ascontiguousarray(y.T))[None]


def snr(ref, est):
    ref, est = ref.astype(np.float64), est.astype(np.float64)
    return 10 * np.log10(np.sum(ref ** 2) / max(np.sum((est - ref) ** 2), 1e-30))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('name', choices=sorted(MODELS))
    ap.add_argument('out')
    ap.add_argument('--work', default='logs/stems21')
    ap.add_argument('--check', nargs='*', default=[])
    a = ap.parse_args()
    out = Path(a.out)
    m, conf = model(a.work, a.name)
    sub = a.name.startswith('subroformer')
    sr, L = int(conf.audio.sample_rate), int(conf.audio.chunk_size)
    stems = list(conf.training.instruments)
    torch.backends.mha.set_fastpath_enabled(False)
    chunk = torch.randn(1, 2, L) * 0.1
    # The wrappers must be in eval mode: export gives a module back the mode it had, and a new nn.Module trains, so
    # the model would come back training (SW's dropout on, the --check reference then random).
    with torch.no_grad():
        if sub:
            core, x, iname = SubCore(m).eval(), sub_features(m, chunk), 'features'
            frames = int(x.shape[2])
        else:
            core, (_, x), iname = SWCore(m).eval(), sw_spec(m, chunk), 'spec'
            frames = int(x.shape[1])
        with for_coreml(a.name):
            torch.onnx.export(core, (x,), str(out), input_names=[iname], output_names=['mask'],
                              opset_version=17, dynamo=False)
    side = {'model': a.name, 'msst_type': MODELS[a.name][0], 'checkpoint': MODELS[a.name][2],
            'sample_rate': sr, 'chunk': L, 'overlap': MODELS[a.name][3], 'config_overlap': int(conf.inference.num_overlap),
            'demix': 'MSST generic: reflect-pad the track by chunk - step on both sides (if longer than twice that), '
                     'step = chunk / overlap, last chunk padded (reflect if over half a chunk, else zeros), linear '
                     'fades of chunk / 10 (none at the track ends), sum / weights',
            'stems': stems, 'precision': 'float32'}
    side.update(sub_side(m, conf, out, frames) if sub else sw_side(m, frames))
    out.with_suffix('.json').write_text(json.dumps(side, indent=1) + '\n')
    print(out, 'chunk', L, 'at', sr, 'Hz, frames', frames, 'stems', stems, flush=True)
    if not a.check:
        return
    import onnxruntime as ort
    s = ort.InferenceSession(str(out), providers=['CPUExecutionProvider'])
    net = lambda f: torch.from_numpy(s.run(None, {iname: f.numpy()})[0])
    run = sub_run if sub else sw_run
    worst = np.inf
    for path in a.check:
        chunk = load_chunk(path, sr, L)
        with torch.no_grad():
            ref = m(chunk)[0].numpy()
            if not sub:  # sw_run is BSRoformer.forward written out: it has to give the same
                own = sw_run(m, chunk, SWCore(m))[0].numpy()
                print(f'  written-out forward: {min(snr(ref[k], own[k]) for k in range(len(stems))):.1f} dB')
            est = run(m, chunk, net)[0].numpy()
        got = [snr(ref[k], est[k]) for k in range(len(stems))]
        worst = min(worst, *got)
        print(Path(path).name[:50], ' '.join(f'{n} {g:.1f}' for n, g in zip(stems, got)), 'dB against PyTorch',
              flush=True)
    print(f'worst stem: {worst:.1f} dB', 'OK' if worst >= 60 else 'BELOW 60 dB')


if __name__ == '__main__':
    main()
