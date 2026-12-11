# <img src="puppi3-icon.png" alt="" width="40" align="center"> Puppi3's Track Analyzer

Local music analysis for a DJ's Mac, Windows or Linux computer: BPM, key, subgenre, mood, your own colour scale and a hype score, synced into **Traktor Pro 4** or **Rekordbox** (and optionally Lexicon). Everything runs on your computer, with a web page to work in. Free.

**[Download](https://github.com/puppi3-music/puppi3s-track-analyzer/releases/latest)** · **[Guide](https://puppi3-music.github.io/puppi3s-track-analyzer/track-analyzer/)** · **[Full reference](track-analyzer/README.md)** · **[What's new](track-analyzer/CHANGELOG.md)**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="track-analyzer/docs/img/cues-dark.png">
  <img src="track-analyzer/docs/img/cues-light.png" alt="A track's waveform in the web page, coloured by lows, mids and highs, with the DJ's own hot cues 1-8 on top, suggested cues below it named Start, Phrase, Lift, Breakdown and Drop, and six loop ideas L1-L6 described by their sound">
</picture>

*One track in the web page: your own hot cues, and the cues and mix loops the analyzer suggests.*

> **2.0 is in beta.** It has a new page, is faster, and comes with installers (on a Mac, Apple silicon only). Get it from the [releases page](https://github.com/puppi3-music/puppi3s-track-analyzer/releases); its notes say how to try it next to 1.x. This page describes the current release, 1.5.0.

## What it does

- **Analyses every track:** BPM, key with its Camelot code, loudness, one of 45 DJ subgenres, mood, instruments and vocals.
- **Learns from you:** colours for uncoloured tracks, and cue points, based on how you've coloured and cued your own.
- **Scores hype from 1 to 10**, and plans sets and warm-up, peak and closing crates with keys that mix.
- **Syncs into your DJ app**, with a preview before it writes, a backup, and an undo.
- **Checks recorded mixes:** a timeline of the set, and a tracklist checked against your DJ app's history.

## Quick start

Download the zip from the [latest release](https://github.com/puppi3-music/puppi3s-track-analyzer/releases/latest) (under **Assets**) and unzip it, or clone this repo and open its `track-analyzer` folder. Then, in that folder:

- **Mac:** double-click **`Start Puppi3's Track Analyzer.command`**. If macOS won't open it the first time, go to **System Settings → Privacy & Security**, scroll down and press **Open Anyway** (on macOS 14 or older: right-click it and choose **Open**).
- **Windows:** double-click **`Start Puppi3's Track Analyzer.bat`**. If Windows warns that it's from the internet, choose **More info → Run anyway**.
- **Linux:** run `./"Start Puppi3's Track Analyzer.command"` from a terminal in that folder. Traktor and Rekordbox don't run on Linux, so you scan a folder of music instead.

The first time, it installs what it needs (a few minutes), then opens the analyzer's web page, where the Setup tab walks you through the rest. The [guide](https://puppi3-music.github.io/puppi3s-track-analyzer/track-analyzer/) shows each task step by step.

## Licence

© 2026 puppi3-music (DJ Puppi3). GNU Affero General Public License v3 (see [LICENSE](LICENSE)). Third-party models and code keep their own licences, listed in [THIRD-PARTY.md](track-analyzer/THIRD-PARTY.md) and [`dsp/NOTICE.md`](track-analyzer/dsp/NOTICE.md).
