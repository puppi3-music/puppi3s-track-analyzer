# Stems (2.1)

Choosing the models (Phase 0). `dsp/stems_ref.py` times and scores them in PyTorch, `dsp/stems_ab.py` makes a blind
listening test. Neither is part of the app.

## Speed on an Apple M1 Pro (2026-12-14, float32, batch 1)

| Model | Weights' licence | Parameters | Seconds per minute of audio | Raw stems' sum misses the mix by |
|---|---|---|---|---|
| htdemucs | unclear | 42 M | 4.5 | -30.9 dB |
| SC-Former Small | MIT | 20 M | 9.6 | -27.5 dB |
| BS-RoFormer SW (reference only) | none | 175 M | 88 | -36.1 dB |
| SubRoformer | MIT | 97 M | 195 | -37.5 dB |
| SubRoformer perceptual | MIT | 97 M | 197 | -23.4 dB |

One clip of 20 s (27 s for SW), PyTorch on Metal.

- SubRoformer is slow because of its windows: 2 s each with fourfold overlap, 1.5 s of work per window. fp16 autocast
  doesn't help in PyTorch.
- Its authors' CoreML version (fp16) takes 0.44 s per window on the GPU: 52 s per minute of audio, 26 at twofold
  overlap, without its signal processing around the network.
- CoreML on the Neural Engine: macOS was still compiling that model after 11 minutes (stopped). Use CPU and GPU only.

## Adding up

`stems_ref.add_up`: each STFT bin's leftover goes to the stems by their power there, then float rounding is shared out.
The sum then misses the mix by -163 dBFS RMS, for under 1.5 s per minute of audio on the CPU.

## Quality on MUSDB18-HQ (2026-12-15)

The 50 test tracks, the middle 60 s of each, after the adding-up step. SDR in dB (MSST's `sdr`, the mean over tracks);
"low" is the SDR below 150 Hz, where kick and bass meet. Bleedless and fullness are MSST's (higher is better).
Check: SC-Former on whole tracks scores 9.38, its authors' 9.3756.

| Model | Vocals | Bass | Drums | Other | Avg | Low bass / drums | Bleedless | Fullness | s/min, PyTorch on Metal |
|---|---|---|---|---|---|---|---|---|---|
| htdemucs | 8.99 | 8.46 | 10.01 | 6.15 | 8.40 | 10.3 / 13.9 | 22.2 | 17.5 | 4 |
| SC-Former | 11.13 | 8.74 | 10.75 | 7.07 | 9.42 | 10.4 / 14.3 | 27.4 | 17.7 | 8 |
| SC-Former, 4× overlap | 11.20 | 8.79 | 10.77 | 7.11 | 9.47 | 10.5 / 14.4 | 27.4 | 17.8 | 17 |
| SC-Former, TTA (3 passes) | 11.24 | 8.84 | 10.78 | 7.16 | 9.51 | 10.5 / 14.4 | 27.0 | 17.9 | 24 |
| SubRoformer | 12.98 | 8.94 | 11.78 | 8.30 | 10.50 | 10.4 / 15.2 | 36.8 | 16.8 | 182 |
| SubRoformer, 2× overlap | 12.87 | 8.72 | 11.60 | 8.17 | 10.34 | 10.2 / 14.9 | 36.5 | 16.6 | 89 |
| SubRoformer perceptual | 12.92 | 8.80 | 11.65 | 8.21 | 10.40 | 10.3 / 15.1 | 28.4 | 21.3 | 177 |
| SubRoformer perceptual, 2× | 12.79 | 8.54 | 11.45 | 8.08 | 10.22 | 10.0 / 14.8 | 27.8 | 21.1 | 88 |
| SW (no licence, reference) | 12.59 | 10.78 | 12.83 | 9.11 | 11.33 | 12.8 / 17.1 | 37.7 | 17.0 | 59 |

Combinations, from stems saved as float16 (raw rows; see the note below):

| Combination | Vocals | Bass | Drums | Other | Avg | Low bass / drums |
|---|---|---|---|---|---|---|
| SubRoformer, bass and drums averaged with SC-Former | 13.02 | 9.39 | 11.50 | 8.31 | 10.55 | 11.0 / 15.3 |
| SubRoformer + SC-Former, every stem averaged | 12.46 | 9.39 | 11.50 | 8.08 | 10.36 | 11.0 / 15.3 |
| SubRoformer + perceptual + SC-Former averaged | 12.82 | 9.37 | 11.60 | 8.27 | 10.51 | 11.0 / 15.5 |
| SubRoformer's vocals and other, SC-Former's bass and drums | 13.02 | 8.72 | 10.65 | 8.31 | 10.18 | 10.4 / 14.3 |

- **Bass is where every licensed model falls short:** 8.5-9.0 dB against SW's 10.8. SubRoformer's bass is no better than
  SC-Former's. Averaging the two models' bass gains 0.45 dB (0.6 below 150 Hz), the only combination that clearly helps.
- **Overlap:** halving SubRoformer's overlap halves its time and costs 0.16 dB. SC-Former's 4× overlap and TTA gain
  0.05-0.09 dB for 2-3× the time: not worth it.
- **Perceptual SubRoformer** trades bleed for fullness: fullness 21.3 against 16.8, bleedless 28.4 against 36.8.
- **Adding up:** by power (`sum`) or by magnitude (`sum1`) score the same; all of the leftover to "other" is worse (other
  -0.4 dB, its bleedless -3 to -10). Adding up never costs SDR (+0 to +0.4 dB).
- **Resampling loses the top band:** 44.1 -> 48 -> 44.1 kHz with soxr (VHQ or HQ) leaves 20-21 kHz 16 dB down and
  21-22 kHz almost gone, so a 48 kHz model's stems lack it until the adding-up step returns it. Sharing that band by power
  needs the stems' full precision: from float16 copies the shares go wrong there and SubRoformer's `sum` scores drop
  0.1-0.2 dB. A Rust front end should resample with the stems kept in float32, or hand the band to the stems directly.

## Listening test (2026-12-15)

`stems_ab.py`, blind: 13 tracks of the test collection (kick and bass overlapping, acid, hardcore, trance, vocal), 25 s
each where the low end is loudest, every stem scored 1-5. Six versions, all added up. Mean rank of 6 (1 is best) and
the score against each item's mean, over the 55 items scored for every version:

| Version | Mean rank | Overall | Drums | Bass | No drums | Other | Vocals |
|---|---|---|---|---|---|---|---|
| SW (reference) | 2.93 | +0.39 | +0.64 | +0.56 | +0.50 | +0.02 | -0.12 |
| SubRoformer perceptual | 3.03 | +0.24 | -0.44 | +0.10 | +0.50 | +0.52 | +0.88 |
| SubRoformer, 2× overlap | 3.27 | +0.17 | +0.18 | +0.41 | -0.35 | +0.40 | +0.38 |
| SubRoformer, bass and drums averaged with SC-Former | 3.81 | -0.16 | -0.13 | -0.28 | -0.12 | -0.23 | 0 |
| SC-Former | 3.95 | -0.34 | +0.03 | -0.44 | -0.19 | -0.35 | -1.00 |
| SubRoformer | 4.01 | -0.30 | -0.28 | -0.36 | -0.35 | -0.35 | -0.12 |

- **Noise:** the averaged version's vocals and other are the same audio as SubRoformer's, yet got another score half
  the time (0.67 apart on average). SubRoformer at 2× overlap came out 0.49 above 4× (4 of 13 tracks the other way), the
  reverse of their 0.16 dB SDR gap. Gaps under about 0.5 are noise here.
- **Holds up:** perceptual SubRoformer beats plain SubRoformer (10 tracks to 2, Wilcoxon p 0.02) and SC-Former (9 to 3,
  p 0.05). The ear prefers its fullness to plain SubRoformer's lower bleed. Its weak stem is drums: synth comes through.
- **Doesn't show:** averaging the bass with SC-Former (+0.45 dB SDR) wasn't heard. Halving SubRoformer's overlap wasn't
  either. SW's lead in drums and bass matches its SDR.
- Scorer's notes: on tracks without vocals every version leaves some sound in vocals; SC-Former puts drums in other and
  vocals, and synth in vocals.
