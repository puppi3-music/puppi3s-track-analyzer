"""Export SC-Former Small (ZFTurbo's MSST, v1.0.24, MIT weights) to ONNX: the network only, for the Rust side.

The STFT before it and the masking and iSTFT after it stay outside (Rust does them), so the graph is plain tensor
maths with one fixed shape per chunk (CoreML wants static shapes). Inside the network, FeatureConversion's
torch.fft.rfft / irfft (norm="ortho", over the last axis) become matrix products with the same DFT, built in float64
and stored as float32: ONNX's DFT op runs on neither CoreML nor WebGPU, a MatMul runs everywhere.

    python dsp/scformer_export.py OUT.onnx --work logs/stems21 [--check AUDIO] [--side-only]

--work holds msst/repo (the MSST checkout) and ckpt/ (config and checkpoint), as dsp/stems_ref.py uses them.
--check: 8 s of AUDIO through PyTorch's whole forward, and through torch.stft -> the ONNX file on the CPU -> the
model's own istft; prints the SDR between them per stem.

OUT with .json is the sidecar crates/separate reads (rate, chunk, overlap, stems, STFT, tensor names and shapes);
--side-only writes only that, beside an ONNX file exported before.

Input "spec": [1, 4, 2048, FRAMES], the chunk's STFT (n_fft 4096, hop 1024, SCFormer's window: a Hann of n_fft + 2
points without its two zeros, no centring, padded as SCFormer.stft does, last bin dropped), channels as (left re,
left im, right re, right im).
Output "mask": [1, 4 sources, 4, 2048, FRAMES], the complex masks, channels as (left re, left im, right re, right im).
Sources in the config's order: vocals, bass, drums, other.
"""

import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np
import torch
from torch import nn

CONF = 'scformer_fp16_musdb_moises_sdr_9.3759.yaml'
CKPT = 'scformer_fp16_musdb_moises_sdr_9.3759.ckpt'


def dft(n, inverse):
    """rfft (n real -> n//2+1 complex) or irfft (n//2+1 complex -> n real) along the last axis, norm="ortho", as
    (real part, imaginary part) matrices."""
    k = np.arange(n // 2 + 1)[:, None]
    t = np.arange(n)[None, :]
    ang = 2 * np.pi * k * t / n
    if not inverse:  # X[k] = sum_t x[t] e^(-i ang) / sqrt(n): [n, k]
        return (np.cos(ang).T / math.sqrt(n), -np.sin(ang).T / math.sqrt(n))
    # irfft: the imaginary parts of bin 0 and of bin n/2 play no part, every other bin counts twice: [k, n]
    w = np.full((n // 2 + 1, 1), 2.0)
    w[0] = 1.0
    if n % 2 == 0:
        w[-1] = 1.0
    return (w * np.cos(ang) / math.sqrt(n), -w * np.sin(ang) / math.sqrt(n))


def matmul_fft(self, x):
    """FeatureConversion.forward with its FFTs as matrix products (float32, as the original runs them)."""
    x = x.float()
    if self.inverse:
        h = self.channels // 2
        xr, xi = x[:, :h], x[:, h:]
        n = 2 * (int(x.shape[3]) - 1)
        cr, ci = (torch.from_numpy(m).float() for m in dft(n, True))
        return xr @ cr + xi @ ci
    cr, ci = (torch.from_numpy(m).float() for m in dft(int(x.shape[3]), False))
    return torch.cat([x @ cr, x @ ci], dim=1)


def model(work):
    work = Path(work)
    sys.path.append(str(work / 'msst/repo'))
    from utils.settings import get_model_from_config
    from models.sc_former import sc_former
    net, conf = get_model_from_config('sc_former', str(work / 'ckpt' / CONF))
    w = torch.load(work / 'ckpt' / CKPT, map_location='cpu', weights_only=True)  # never runs code in the file
    for k in ('state', 'state_dict', 'model_state_dict'):
        if k in w:
            w = w[k]
    net.load_state_dict({k: v.float() if v.is_floating_point() else v for k, v in w.items()}, strict=True)
    return net.eval(), conf, sc_former


class Core(nn.Module):
    """SCFormer.forward between its stft and the masking (eval, every source)."""

    def __init__(self, m):
        super().__init__()
        self.m = m

    def forward(self, x):
        m = self.m
        x = m.first_conv(x)
        skips, lengths, origs = [], [], []
        for sd in m.encoder:
            x, skip, ln, orig = sd(x)
            skips.append(skip)
            lengths.append(ln)
            origs.append(orig)
        x = m.separation_net(x)
        masks = []
        for source in m.sources:
            y = x
            for level, (fusion, su) in enumerate(m.decoders[source]):
                d = len(skips) - 1 - level
                y = fusion(y, skips[d])
                y = su(y, lengths[d], origs[d])
            masks.append(nn.functional.glu(y, dim=1))
        return torch.stack(masks, dim=1)


def spec_in(m, chunk):
    """SCFormer.forward's input to first_conv for a [1, 2, L] chunk: (the STFT, the network's input, frames)."""
    L = chunk.shape[-1]
    frames = math.ceil(L / m.hop_length) + m.nfft // m.hop_length - 1
    frames += frames % 2
    spec = m.stft(chunk, frames)
    x = torch.view_as_real(spec).permute(0, 1, 4, 2, 3).reshape(1, 4, spec.shape[2], frames)
    return spec, x, frames


def side(m, conf, frames):
    """The sidecar: everything crates/separate needs to run the ONNX file."""
    L, S = int(conf.audio.chunk_size), len(m.sources)
    return {
        'model': 'scformer', 'msst_type': 'sc_former', 'checkpoint': CKPT,
        'sample_rate': int(conf.audio.get('sample_rate', 44100)), 'chunk': L,
        'overlap': int(conf.inference.num_overlap), 'config_overlap': int(conf.inference.num_overlap),
        'demix': 'MSST generic: reflect-pad the track by chunk - step on both sides (if longer than twice that), '
                 'step = chunk / overlap, last chunk padded (reflect if over half a chunk, else zeros), linear fades '
                 'of chunk / 10 (none at the track ends), sum / weights',
        'stems': list(m.sources), 'precision': 'float32', 'front_end': 'scformer',
        'stft': {'n_fft': int(m.nfft), 'hop': int(m.hop_length),
                 'window': '0.5 * (1 - cos(2 pi (n + 1) / (n_fft + 1))), float64 stored as float32',
                 'center': False, 'pad': 'zeros: n_fft - hop before, to (frames - 1) * hop + n_fft after',
                 'frames': 'ceil(chunk / hop) + n_fft / hop - 1, made even', 'top_bin': 'dropped (zero in the istft)',
                 'normalized': False},
        'mask': 'complex product with the STFT, then the istft: irfft, window, overlap-add, / summed squared window',
        'input': {'name': 'spec', 'shape': [1, 4, int(m.nfft) // 2, frames], 'layout': 'b (s ri) f t'},
        'output': {'name': 'mask', 'shape': [1, S, 4, int(m.nfft) // 2, frames], 'layout': 'b n (s ri) f t'},
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('out')
    ap.add_argument('--work', default='logs/stems21')
    ap.add_argument('--check')
    ap.add_argument('--side-only', action='store_true')
    a = ap.parse_args()
    m, conf, mod = model(a.work)
    L = int(conf.audio.chunk_size)
    frames = math.ceil(L / m.hop_length) + m.nfft // m.hop_length - 1
    frames += frames % 2
    Path(a.out).with_suffix('.json').write_text(json.dumps(side(m, conf, frames), indent=1) + '\n')
    if a.side_only:
        return
    ref = None
    if a.check:
        import soundfile as sf
        y, sr = sf.read(a.check, dtype='float32', always_2d=True)
        assert sr == 44100, sr
        mid = max(0, y.shape[0] // 2 - L // 2)
        chunk = torch.from_numpy(np.ascontiguousarray(y[mid:mid + L].T))[None]
        with torch.no_grad():
            ref = m(chunk)[0].numpy()
    else:
        chunk = torch.randn(1, 2, L) * 0.1
    spec, x, frames = spec_in(m, chunk)
    mod.FeatureConversion.forward = matmul_fft
    torch.backends.mha.set_fastpath_enabled(False)
    with torch.no_grad():
        torch.onnx.export(Core(m), (x,), a.out, input_names=['spec'], output_names=['mask'],
                          opset_version=17, dynamo=False)
    print(a.out, 'chunk', L, 'frames', frames, 'sources', list(m.sources))
    if ref is None:
        return
    import onnxruntime as ort
    s = ort.InferenceSession(a.out, providers=['CPUExecutionProvider'])
    mask = torch.from_numpy(s.run(None, {'spec': x.numpy()})[0])
    B, S = 1, len(m.sources)
    mask = mask.view(B, S, 2, 2, *mask.shape[-2:])
    mask = torch.view_as_complex(mask.permute(0, 1, 2, 4, 5, 3).contiguous())
    with torch.no_grad():
        out = m.istft(spec.unsqueeze(1) * mask, L)[0].numpy()
    for k, name in enumerate(m.sources):
        e = np.sum((out[k] - ref[k]) ** 2)
        print(f'{name}: {10 * np.log10(np.sum(ref[k] ** 2) / max(e, 1e-30)):.1f} dB against PyTorch')


if __name__ == '__main__':
    main()
