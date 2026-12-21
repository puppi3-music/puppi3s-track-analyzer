# <img src="puppi3-icon.png" alt="" width="40" align="center"> Puppi3's Track Analyzer

Local music analysis for a DJ's Mac, Windows or Linux computer: BPM, key, subgenre, mood, your own Traktor colour scale and a hype score, synced into **Traktor Pro 4** or **Rekordbox 7** (and optionally Lexicon). Fully offline, no length limit, free.

> **Already installed?** Day-to-day use is in the **[guide](https://puppi3-music.github.io/puppi3s-track-analyzer/)** (2.0's own is **Guide** at the foot of the page, and `docs/GUIDE.html` in the project). It takes each task in the web page step by step, with how to read the result and how to undo it, and gives every command its own section. This README is the full reference. How much faster 2.0 is: [docs/SPEED.md](docs/SPEED.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/cues-dark.png">
  <img src="docs/img/cues-light.png" alt="A track's waveform in the web page, coloured by lows, mids and highs, with the DJ's own hot cues 1-7 and loop 8 on top, suggested cues below it named Start, Bass in, Phrase, Breakdown, Drop and Outro, six loop ideas L1-L6 in the order they come, the box with what's left to decide, and whether the beat grid is on the kicks">
</picture>

*One track in the web page: your hot cues on Traktor's beat grid, and the cues and mix loops the analyzer suggests (learned from where you put yours). Loop ideas are named by what plays in them, and every pad plays from the page.*

## What you get

For every MP3, WAV, FLAC, AIFF or M4A:

| | |
|---|---|
| **BPM** | A whole number, fitted to the beat of the whole track and folded into 85–220 (a 170 BPM track heard as 85 is reported as 170). |
| **Key** | Key name plus **Camelot** code (8A, 11B, …), the wheel DJs use for harmonic mixing. |
| **Loudness** | Integrated **LUFS** (overall loudness), loudness range, and an energy curve through the track. |
| **DJ subgenre** | 45 DJ genres (Acid Trance, Hard Trance, Progressive Trance, Techno, Melodic House & Techno, Psytrance, …), top 3 with scores. No training needed. |
| **Discogs styles** | The raw top 5 of the 400 styles the genre models know. |
| **Mood, instruments, vocals** | Aggressive / happy / party / relaxed / sad, the strongest instruments, and how much of the track has a voice. |
| **Colour** | A Traktor colour for uncoloured tracks, learned from the tracks you've already coloured (Traktor's 7 colours read as a scale, Red … Magenta). |
| **Hype** | 1–10 within your collection, from the rave sound and energy. |
| **Sets and crates** | A set planned along an arc of colour and hype with keys that mix, and warm-up / peak / closing crates, as Traktor playlists if you like. |
| **DJ mixes** | Files over 12 minutes get a timeline in 2-minute segments. With `--tracklist`, a recorded mix is checked track by track against Traktor's history of that session. |

When a track is in your Traktor collection, Traktor's own BPM and key are stored too (you may have fixed the beatgrid by hand). They win for search, mix suggestions, hype filters and tag writes.

## Contents

1. [Install](#1-install-one-time)
2. [Scan your collection](#2-scan-your-collection)
3. [Genres in your files and in Traktor](#3-genres-in-your-files-and-in-traktor) · [Rekordbox](#rekordbox-instead-of-traktor) · [Sync everything](#sync-everything-into-your-dj-app)
4. [Colours: learned from your colour-coding](#4-colours-learned-from-your-colour-coding)
5. [Hype (1–10), sets and crates](#5-hype-110-sets-and-crates)
6. [Your catalogue at your play tempo](#6-your-catalogue-at-your-play-tempo-tempo-view)
7. [How the analysis works](#7-how-the-analysis-works)
8. [Optional: learn your own genres](#8-optional-learn-your-own-genres)
9. [All commands](#9-all-commands) · [Settings](#settings) · [Project layout](#project-layout) · [Good to know](#good-to-know)

Everything runs from the web page. In a terminal, every command starts with `dj-track-analyzer` ([Running a command](#running-a-command) shows how to set that up). Anything that changes your files or Traktor has a `--dry-run` that shows what would happen and changes nothing.

---

## 1. Install (one time)

Download the file for your computer from the [latest release](https://github.com/puppi3-music/puppi3s-track-analyzer/releases/latest) (under **Assets**):

| Your computer | Download | Then |
|---|---|---|
| Mac with Apple silicon (M1 or later), macOS 14 or newer | `puppi3s-track-analyzer-<version>-macos-arm64.dmg` | [Mac](#mac-the-dmg) |
| Windows 10 or 11 (x64) | `puppi3s-track-analyzer-<version>-setup.exe` | [Windows](#windows-the-setup) |
| Linux x86_64 with apt (Ubuntu 24.04, Debian 13 and later) | `puppi3s-track-analyzer_<version>_amd64.deb` | [Linux](#linux-the-deb) |
| Any of these without installing, or another Linux (Fedora 39 and later) | `puppi3s-track-analyzer-<version>.zip` | [Portable: the zip](#portable-the-zip) |

The installers aren't signed with a paid Apple or Microsoft certificate, so macOS and Windows warn the first time you open one: each section shows the extra click. On an Intel Mac, keep using 1.5. To build the app yourself from a clone, see [Build from source](#build-from-source).

### Mac: the .dmg

1. Open the `.dmg` and drag **Puppi3's Track Analyzer** onto **Applications**.
2. Open it from Applications. The first time, macOS says it can't verify the app: press **Done**, go to **System Settings → Privacy & Security**, scroll down to the line about Puppi3's Track Analyzer and press **Open Anyway** (then **Open Anyway** again, with your password). On macOS 14 you can instead right-click the app and choose **Open**. Only the first time.
3. The analyzer runs in the background, with no window or Dock icon, and opens the web page in your browser. Opening it again while it runs just opens the page. To stop it, press **Quit the analyzer** at the bottom of the page's Setup tab.

To uninstall, drag the app from Applications to the Bin. Your [data folder](#where-your-data-is) stays.

### Windows: the setup

1. Run the `setup.exe` you downloaded. If your browser warns that it isn't commonly downloaded, choose **Keep**. When Windows says **Windows protected your PC**, choose **More info → Run anyway**.
2. It installs for your user only, with no admin prompt, into `%LOCALAPPDATA%\Programs\Puppi3's Track Analyzer`, adds **Puppi3's Track Analyzer** to the Start menu (and to the desktop if you tick it), and starts it. Microsoft's Visual C++ runtime comes with it.
3. The analyzer runs in the background, with no window, and opens the web page in your browser. Opening it again from the Start menu while it runs just opens the page. To stop it, press **Quit the analyzer** at the bottom of the page's Setup tab.

To uninstall: **Settings → Apps → Installed apps** (Windows 10: **Apps & features**), **Puppi3's Track Analyzer → Uninstall**. Your [data folder](#where-your-data-is) stays.

### Linux: the .deb

1. In a terminal, in the folder the download went to (usually Downloads), install it with apt, which asks for your password:
   ```bash
   sudo apt install ./puppi3s-track-analyzer_<version>_amd64.deb
   ```
   apt also installs `curl` and `xdg-utils` if they're missing. A note that the download "is performed unsandboxed as root" is harmless: apt is reading a file from your home folder.
2. Open **Puppi3's Track Analyzer** from your apps menu, or run `puppi3s-track-analyzer` in a terminal. It runs in the background and opens the web page in your browser. To stop it, press **Quit the analyzer** at the bottom of the page's Setup tab.

To uninstall: `sudo apt remove puppi3s-track-analyzer`. Your [data folder](#where-your-data-is) stays. What runs on Linux and what doesn't (no Traktor): [Linux](#linux).

### Portable: the zip

The zip runs from any folder with nothing installed, and updates itself in that folder. Unzip it (on Windows: right-click, **Extract All**), open the folder, and start its launcher:

- **Mac:** double-click **`Start Puppi3's Track Analyzer.command`**. If macOS won't open it the first time, go to **System Settings → Privacy & Security**, scroll down and press **Open Anyway** (on macOS 14: right-click it and choose **Open**).
- **Windows:** double-click **`Start Puppi3's Track Analyzer.bat`**. If Windows warns that it's from the internet, choose **More info → Run anyway**.
- **Linux:** run `./"Start Puppi3's Track Analyzer.command"` from a terminal in the folder (it opens the page with `xdg-open`).

A Terminal (on Windows, Command Prompt) window starts the analyzer and the web page opens in your browser. There's nothing to install: the zip holds the program and the audio decoder it uses (on Windows with Microsoft's Visual C++ runtime) in `bin/`. Keep the window open while you use the page; close it to stop. Double-click again any time: if the page is already running, it just opens it.

### The Setup tab

However you installed it, the page starts on its **Setup** tab, a checklist that:

- downloads the models and TensorFlow, which runs them (see [What the first start downloads](#what-the-first-start-downloads))
- scans your Traktor collection or a music folder
- learns your colours and cue points
- installs ffmpeg and rubberband (with Homebrew on a Mac, if you have it; on Windows with winget and Rubber Band's own build)
- puts the results into your files and Traktor
- finds stems Traktor lost track of and links them back (see [Stems Traktor lost track of](#stems-traktor-lost-track-of))

Each button runs the same command as below, in the background, with a progress bar and a live log. **Stop** is safe: scans carry on where they stopped next time.

### Where your data is

Your scans, models, training, settings and saved logs are kept in one folder for your user, the **data folder**, outside the app. Updating, reinstalling or uninstalling the app leaves it as it is.

| System | The data folder |
|---|---|
| Mac | `~/Library/Application Support/Puppi3's Track Analyzer` |
| Windows | `%LOCALAPPDATA%\Puppi3's Track Analyzer` |
| Linux | `~/.local/share/puppi3s-track-analyzer` (`$XDG_DATA_HOME/puppi3s-track-analyzer` when that's set) |

- The bottom of the Setup tab shows it, next to **Quit the analyzer**.
- The installers and the zip use the same data folder, so you can change from one to the other and keep everything.
- A zip folder with a `data/` folder of its own (from 1.x) moves it, and its `logs/`, into the data folder on 2.0's first start, once, and says so in the window. If the data folder already has files, nothing is written over: the zip's `data/` is left unused, and the window says that too.
- A git clone keeps its own `data/` and `logs/`. `TRACK_ANALYZER_HOME` picks any other folder ([Settings](#settings)).

To remove everything, uninstall the app as above, then delete the data folder.

### Updating

The **Setup** tab says when a new release is out, with its notes. Press **Update now…**: it shows what changes, then installs it. Your data folder isn't touched. How it installs depends on how you installed the app:

- **Mac app:** it downloads the new `.dmg`, checks it, puts the new app in place of this one (the old one is kept in the data folder's `app-backups/`), and the page starts again with the new version. If the app can't be replaced where it is (opened from the disk image or a folder you can't write to), the card links the `.dmg` instead: drag the new app onto Applications as the first time.
- **Windows setup:** it downloads the new `setup.exe` and checks it; the page then restarts, the setup runs without asking anything, and the app starts again by itself.
- **Linux .deb:** apt installs packages, and it needs your password, so the card links the new `.deb` with the line to type in the folder it went to, and a **Copy** button: `sudo apt install ./puppi3s-track-analyzer_<version>_amd64.deb`. Then press **Restart** on the card: until then the page still runs the version it started with, and says so.
- **Zip:** it replaces the app's files in its folder (backed up first in the data folder's `app-backups/`), and the page starts again with the new version.

Going back: **Go back to …** on the same card returns to the version you had (the Mac app kept, the earlier release's setup, or the zip's backed-up files). On a `.deb` the card links the earlier release's `.deb` with the same line instead; apt asks before installing an older version, answer **y**.

If a release needs a step afterwards (genres again, a rescan, your tempo views again, new models), the card offers it as a button.

To check, the page asks GitHub for the newest release at most every 6 hours, and nothing else is sent. Untick **check when the page opens** to turn that off (**Check now** still works).

**Stable or Dev.** The zip's card has an **Updates: Stable / Dev** switch. Stable (the default) installs only finished releases. Dev installs the newest work in progress, rebuilt after every change to the app: new things arrive first, but may have bugs. Switching back to Stable never goes back a version: you keep the dev build until the next release is out. The installers stay on Stable (dev builds come only as a zip), and a git clone follows `main` anyway.

**Betas and release candidates.** A beta (say 2.0.0b1) or release candidate (2.0.0rc1) is never offered to a copy on a release: download it from [Releases](https://github.com/puppi3-music/puppi3s-track-analyzer/releases), where it's marked **Pre-release**. Once you're on one, the card offers that version's newer betas and release candidates, then the release.

Other ways to update:

- In a terminal: `dj-track-analyzer update` (`--check`, `--dry-run`, `--undo`), then start the app again. On Windows it only downloads and checks the setup, which installs the new version when the app starts again (if the page is open, press **Quit the analyzer** first). For a `.deb` it says to use the card's line.
- A clone: `git pull` (only on `main` without local changes of your own), then build again (`sh scripts/app-build.sh`). If a pull moves the app from `track-analyzer/` to the top of the folder, the update moves `data/`, `logs/` and your own untracked files after it; start the app again from there.

**From 1.x.** 1.x was a zip, and its update card installs 2.0 like any other release: update through the card first. 2.0's first start moves the zip's `data/` into the [data folder](#where-your-data-is), and from then on the zip and the installers both find it. Tracks already scanned aren't analysed again, and colour, cue and genre models trained in 1.x are converted (the old files are kept for going back to 1.x, which doesn't see models trained in 2.0). Afterwards the card offers **Download the new analysis models**: 2.0 runs the models on a TensorFlow of its own, downloaded once (the Python install isn't used any more). On an Intel Mac, keep using 1.5: 2.0 needs Apple silicon, and its launcher says so.

- **Installed a package straight away instead?** Then the app starts empty, because 1.x's data is still in its zip folder's `data/`. Quit the analyzer (Setup tab), copy everything in that `data/` folder into the data folder, replacing what's there (with nothing scanned yet there's nothing to lose), copy the zip folder's `logs/` (your analysed mixes) into it too, and start it again.
- **Back to 1.x.** There's no **Go back** button to 1.x. By hand: quit 2.0, download and unzip the zip of [release 1.5.0](https://github.com/puppi3-music/puppi3s-track-analyzer/releases/tag/v1.5.0), copy everything in the data folder into that folder's `data/` (copy, don't move: 2.0 keeps its own), and start 1.5.0's launcher, which sets itself up as 1.x always did. Models trained in 2.0 aren't seen by 1.x; the ones from 1.x are still there.

Each release's notes are in [CHANGELOG.md](CHANGELOG.md).

### What the first start downloads

The download holds the app. The rest comes from where it's published, the first time it's needed, and is kept in the [data folder](#where-your-data-is)'s `models/`:

| What | When | From | Size |
|---|---|---|---|
| Essentia's models: EffNet-Discogs, MAEST and the style, mood and instrument heads on them | **Download** on the Setup tab, or `dj-track-analyzer setup` | [a copy on GitHub](https://github.com/puppi3-music/puppi3s-track-analyzer/releases/tag/models-essentia-1), else [essentia.upf.edu](https://essentia.upf.edu/models/); each file checked by SHA-256 | about 360 MB, mostly MAEST (`--no-maest` skips it: smaller, EffNet-only genres) |
| TensorFlow 2.15, which runs them | the same step | Mac: Google's `tensorflow-macos` package on PyPI; Linux and Windows: Google's own TensorFlow library | 209 MB (Mac), 114 MB (Linux), 79 MB (Windows) |
| Demucs, which tells which parts play in a loop idea | the first time a track's loop ideas are opened | this project's [releases](https://github.com/puppi3-music/puppi3s-track-analyzer/releases/tag/models-demucs-1) | 174 MB |
| Linux and Windows: the GPU plugin (Microsoft's WebGPU plugin for ONNX Runtime) that runs Demucs on the GPU | with Demucs, unless the Setup tab's **Stems on the GPU** says CPU only; or **Download plugin** there | this project's [releases](https://github.com/puppi3-music/puppi3s-track-analyzer/releases/tag/plugin-webgpu-1), into `plugins/` | 7 MB (Linux), 14 MB (Windows) |

Each file is checked against its pinned SHA-256 before it's used. Nothing else is downloaded, and the analysis runs offline after that.

- **Model server unreachable?** `setup` tries a few ways, then prints a download link for each file it couldn't get. Open them in a browser, drop the files into the data folder's `models/`, and run `setup` again to confirm.

### Running a command

Everything is on the web page, and each button runs a command. To run one yourself, the program is `dj-track-analyzer`. The `.deb` puts it on your PATH already. Otherwise put its folder on your PATH once (then open a new terminal window):

```bash
# The Mac app (zsh)
echo "export PATH=\"/Applications/Puppi3's Track Analyzer.app/Contents/MacOS:\$PATH\"" >> ~/.zshrc
# The zip on a Mac (zsh), from the unzipped folder
echo "export PATH=\"$PWD/bin/macos-arm64:\$PATH\"" >> ~/.zshrc
# The zip on Linux (bash), from the unzipped folder
echo "export PATH=\"$PWD/bin/linux-x86_64:\$PATH\"" >> ~/.bashrc
```

On Windows, in PowerShell, for the setup's install or (the second line) from the unzipped folder:

```powershell
[Environment]::SetEnvironmentVariable("Path", "$env:LOCALAPPDATA\Programs\Puppi3's Track Analyzer\bin;" + [Environment]::GetEnvironmentVariable("Path", "User"), "User")
[Environment]::SetEnvironmentVariable("Path", "$PWD\bin\windows-x86_64;" + [Environment]::GetEnvironmentVariable("Path", "User"), "User")
```

A build from source has it in `target/release/` instead. Test it on a track:

```bash
dj-track-analyzer setup                       # the models and TensorFlow, if the page hasn't fetched them yet
dj-track-analyzer analyze ~/Music/some-track.mp3
```

Under `genre_basis` it should say `"models": "EffNet + MAEST"`. If it says only `EffNet`, the reason is next to it under `maest`. Commands find the [data folder](#where-your-data-is) wherever you start them. Examples that end in `… 2>&1 | tee logs/scan.txt` save the output into a `logs/` folder in the current folder: run them from the zip's folder, or give `tee` any path you like. For the tempo view (section 6) also install Rubber Band: `brew install rubberband` (Linux: `sudo apt install rubberband-cli`, 3.0 or newer), or **Install** on the Setup tab.

- **Speed.** The first track takes a few extra seconds while TensorFlow loads; after that a typical track takes about 10–15 seconds on an M1 Pro Mac (MAEST is about half of that).
- **Requirements.** One of:
  - a Mac with Apple silicon (M1 or later) and macOS 14 or newer (Intel Macs: keep using 1.5)
  - Windows 10 or 11 on x64 (see below)
  - Linux on x86_64 with glibc 2.38 or newer (Ubuntu 24.04, Debian 13, Fedora 39 and later; see below)
- **How it measures.** The analyzer is one program written in Rust. Its signal processing (loudness, resampling, the models' mel input, key, BPM) is Essentia's, ported so that it gives the same results on every platform: Essentia's, or a millionth or less off where its maths is more exact. Audio is decoded with FFmpeg 8.1 (PyAV's build, shipped beside the program) and the models run on TensorFlow 2.15, the version Essentia used.
- **Vocals and synths in loop ideas.** SC-Former (Demucs until you download SC-Former on the Setup tab) separates each loop idea into drums, bass, synths and vocals, or the track's stems from the stems cache are used when it has them, so the loop buttons say "vocals", "vocal bits", "synth", "no bass" or "drums + bass only". Whether a loop has a kick comes from the drum stem, with no bassline in the way, so it hears quiet and filtered kicks the full-mix measurement misses. It runs only on the loops, when you open a track (a few seconds, then cached), on the GPU when its stems match the CPU's (CoreML on a Mac, WebGPU on Linux and Windows), else on the CPU: the Setup tab's **Stems on the GPU** says which and why, and lets you choose (`dj-track-analyzer gpu`). Male / female isn't detected: no model tried could tell them apart in club tracks.
- **A stems cache.** **Make stems…** on a selection of tracks (Tracks tab), or for every scanned track (Setup tab, **Stems cache**), splits each track into stems once and keeps them losslessly: Fast (SC-Former, about 7 s per minute of audio on an M1 Pro's GPU), Best (SubRoformer, about 45 s) or Best+ (BS-RoFormer SW, downloaded on the Setup tab or built from your own file, 6 stems; 4 in Traktor, where guitar and piano go into Other). They add up to the track exactly, sit at its exact time, and take about 42 MB per minute of audio (4 stems). The dialog says the time and disk first; a batch waits while Traktor or Rekordbox is open and asks first on battery; a stopped one resumes with **Resume**. The cache keeps up to 50 GB (the least recently used tracks' stems go first) in a folder you can move. Loop parts and exports use them.
- **Stem exports.** **Export stems…** (a selection on the Tracks tab, or **Stems: Export…** in a track's panel) writes each track's stems as files: four stems (drums, bass, music, vocals), every stem the model makes, a folder per track for Ableton Live, or DJ tools (an instrumental, an acapella, drums + bass and a drumless version). FLAC, WAV or AIFF by default, so they add up to the track; on the Full page also ALAC, AAC, MP3 and Opus. Files are named from a template with the BPM and key, and tagged with the track's artist, title, genre, BPM, key and cover. They go in a folder under Music (Setup tab, **Stems cache**), and stems not made yet are made first. **Undo last export** deletes what the last export wrote. The app only ever replaces files it wrote itself. Sync everything's **Stems** step puts the DJ tools in Traktor or Rekordbox, in a "Track Analyzer stems" playlist, with the track's BPM and key (in Traktor also its beat grid, locked). Rekordbox, Serato and Engine DJ make their own stems and don't read stem files, so there the DJ tools work as tracks of their own. Stems Traktor already has (its own, or NUO Stems' made for it) can be exported instead: **Traktor's** in the dialog. Nothing is made and no stems model is needed; each stem file is lined up with its track by its sound. They're AAC inside Traktor's file, so they add up to the track only approximately.
- **Stems in the track's player.** The panel's player plays the stems your DJ app plays, always four: in Traktor, the track's stem file (Traktor's own, NUO Stems' or this app's), or the stems a Make stems for Traktor run is about to write while it waits for Traktor to close. Mute or solo each one, also in a loop. Stems made only for an export aren't played. **Make stems for Traktor…** is there when Traktor has none, **Better stems…** when they're Traktor's own. Rekordbox makes its stems live on the deck and reads no stem file, so with Rekordbox the player has none.

### Build from source

A clone has no program in it: build it with Rust (`rustup`, from [rustup.rs](https://rustup.rs)), on a Mac with Apple silicon, Linux x86_64 or Windows (from Git Bash inside Visual Studio's developer prompt):

```bash
git clone https://github.com/puppi3-music/puppi3s-track-analyzer.git
cd puppi3s-track-analyzer
sh scripts/app-build.sh          # a few minutes: target/release/dj-track-analyzer, with FFmpeg's libraries beside it
```

The script downloads PyAV's FFmpeg libraries (checked by SHA-256) and FFmpeg 8.1's headers. The launchers then start `target/release/`'s build, and everything else is as above. `sh scripts/app-build.sh suite` runs the tests.

### Linux

Everything that works on your music files works on Linux (x86_64 only: the decoder has no other Linux build): scanning, BPM, key, genres, moods, hype, tags, search, mix checks, clips, the tempo view, and the web page. Without Traktor, scans use the analyzer's own BPM and key.

Traktor and Rekordbox don't run on Linux, so the steps that read or write a DJ app's library don't apply:

- `traktor`, `sync` and `scan --traktor` (scan your folders instead)
- colours, cue points and beat grids
- `tempo load` / `native` / `nml`
- `hype --traktor`, and `hype --gems` (it needs Traktor's stars and play counts, so it finds nothing)
- `analyze --tracklist` and `--chapters`
- Lexicon (`--lexicon`)

`set` and `crates` work, without stars; their `--traktor`, `--playlist` and `set --arc mine` need Traktor.

Install the `.deb` or run the zip as above ([Linux: the .deb](#linux-the-deb), [Portable: the zip](#portable-the-zip)). Install the tools with your package manager, for example `sudo apt install ffmpeg rubberband-cli`. The tempo view needs Rubber Band 3.0 or newer (Ubuntu 24.04 and Debian 12 have it; Ubuntu 22.04's 2.0 is too old). A drive that isn't plugged in (under `/media`, `/run/media` or `/mnt`) keeps its tracks in the database, as on a Mac.

### Windows

Everything works on Windows 10 and 11 (x64), Traktor and Lexicon included, with the same results as on a Mac. Install it with the setup or run the zip as above ([Windows: the setup](#windows-the-setup), [Portable: the zip](#portable-the-zip)).

Good to know:

- On the **Setup** tab, **Install with winget** installs ffmpeg, and **Install** under Rubber Band downloads Rubber Band's own Windows build (4.0.0) into the data folder's `tools/`. Nothing else on your PC changes.
- Scans run at below-normal priority, so the PC stays usable while one uses every core; whatever you're doing comes first.
- Traktor's collection is found in `Documents\Native Instruments\Traktor <version>`, as on a Mac, also when Documents is in OneDrive or moved to another drive. If it isn't found, choose it on the Setup tab (**Browse…**, or paste its path). Writes to Traktor refuse while Traktor (`Traktor Pro 4.exe`) is running, as on a Mac.
- A drive letter that isn't plugged in keeps its tracks in the database, as an unplugged drive does on a Mac.
- Paths longer than 260 characters need Windows' long path support turned on.
- Windows on Arm runs the x64 build emulated (untested).

### Checking a recorded mix

```bash
dj-track-analyzer analyze ~/path/Recording_2026-01-31_22h00m00s.wav --tracklist
```

Traktor saves a history file for every session (`Documents/Native Instruments/Traktor <version>/History/`): each track played, on which deck, when it started. Its own recordings are named after the time they started, so `--tracklist` finds the right history file and places each track in the recording.

- For a recording with another name, add `--start 22:00:00`.
- To use a particular history file, pass its path after `--tracklist`.

If no history file covers the recording, the mix is analysed without the check and the result says why, so `--tracklist` works on any file. That happens when Traktor hasn't written the history yet (it writes it when it closes), or when the recording's start can't be told (another app's recording without `--start`). A history file you name, or `--chapters`, has to work, or it stops.

After the JSON, a mix gets a readable summary (genre, tempo, loudness, mood, key lock, a table of the tracks
with their keys and genres, and the timeline's genres); `--json-only` leaves it out. In the JSON, under
`tracklist`, per track:

- **Key:** Traktor's key against the key heard (by the same key CNN as your library) in the middle of the track's main stretch, from its start to the next track's start. Long blends and effects are normal, so the tool measures how long after Traktor logs a start a track takes over (`blend_lag_seconds`): the delay at which most keys match. `matches_per_lag` shows how clearly that lag won. A mismatch can still be the other deck; a track with under 30 s of its own gets no verdict.

  `library_camelot` is our key of the track alone. `transition` rates the change from the track before, key to key as heard (same key, one step, two steps or clash on the Camelot wheel), totalled in `transitions`.
- **Mood:** `heard_mood` is the track's mood as played (its stretch of the mix). Next to it are `own_mood` (the track alone at its own tempo) and, with a tempo view near the tempo played, `view_mood` and `view_genre`.
- **Key lock:** history files don't record it. It's taken as on, unless the keys fit the pitch-shifted
  keys (key lock off) clearly better.
- **Tempo:** the track's own BPM, the BPM it was played at and the change (`speed`).
- **Genre:** how the mix sounds as played, at the BPM you played it. Speeding a track up and your mixing (stems, layers, effects) both really change it, and both count. Only one thing is held back: sped up, the models hear psytrance in almost any four-on-the-floor (a pop track at 145 gets called psytrance). As in the [tempo view](#6-your-catalogue-at-your-play-tempo-tempo-view), psy counts only up to 1.5× what each track had at its own tempo, so scan the tracks first.

  With a tempo view near the mix's tempo (`tempo scan`), `mixing` lists the styles your mixing pushed up or down against each track alone at that tempo (part of that can be the other deck still playing). The label without the psy limit is kept as `dj_genre_uncorrected` (also per track and timeline segment), and the library's genre per track as `library_genre`.

**Standalone pieces:** with `--tracklist` the analysis also looks for long blends that work as a track of their own (to post on SoundCloud): two or more tracks playing near their own level (within 12 dB, or 6 dB with `--standalone-style clean`; or down to 16 dB under but steady) for 2:30 or more; blends of 64 bars or more that fall short are listed as short edits. It also looks for solo reworks: one track alone, played changed (EQ, stems or re-arranged) in half its bars or more. A track with a stem file is measured per stem. Options: `--no-standalone` and `--no-solo-rework` skip each search; `--standalone-separate` splits tracks without a stem file with Demucs (slow; its model downloads the first time); `--standalone-pairs-only` measures only the two tracks of each change; `--standalone-style clean` (for a DJ who mostly makes clean changes) counts a track only within 6 dB of its own level instead of 12 dB (`blend`, the default). The page shows the 5 longest per section (the blend with both tracks nearest full level always among them) and folds the rest. Detail: [command reference](docs/commands/mixes.html).

**Posting the mix as a video:** `--chapters --offset 0:14` prints YouTube chapters for a video where the first track starts 0:14 in. Read that off the finished video itself: it depends on how you lined the audio up, so it can't come from the recording. The video's opening becomes an "Intro" chapter at 0:00, and very short plays fold into the next chapter (YouTube wants at least three, 10 s apart). Trimming silence off the audio file doesn't change the times: they're counted from the first track's start.

`--highlights` suggests two 40-second stretches for short clips (`--highlights 5` for five), in video times with `--offset`, each ranked (#1 best). It looks for loud stretches rising out of something quieter. That's loudness only, so pick by eye and snap to a bar.

**Clips from the video:** `clips <analysis>.json --video final.mp4` cuts quick 720p previews of every suggestion into `/tmp/clip-previews/<analysis name>/` so you can watch and choose. The JSON must come from `analyze` with `--highlights` and `--offset`. While cutting, it measures how much moves on screen in each. It ranks them by the audio and the movement together, and files start with that rank (e.g. `#1 clip-1 7m37s.mp4`).

The audio alone can't see a stretch where the DJ stands still: on a test set the audio's second pick was one of the stillest stretches of the whole video and dropped to fourth.

Then `--pick 1 4` makes those clips at full quality next to the video (1440p30 H.264; hardware encoder on a Mac, software elsewhere; `--height`, `--bitrate 16M`, `--out`). Pick suggestion numbers, or your own ranges like `20:30-21:10`. Clips are named by suggestion number (`<video>-clip-1.mp4`, `-clip-4.mp4`), own ranges like `-clip-20m30s-21m10s.mp4`. Existing clips are never overwritten without `--force`; `--dry-run` lists them.

Needs ffmpeg (the Setup tab installs it; or `brew install ffmpeg` on a Mac, `winget install ffmpeg` on Windows, `sudo apt install ffmpeg` on Linux).

**Clips someone else made:** when an editor cuts the clips, give them back to the analyzer for the posts:
`clips describe <analysis>.json CLIP.mp4 …` (or a folder of clips). Each clip is found in the recording by its
sound, so it works however the editor trimmed the audio. Each one gets a line like the clip suggestions:
- its video time, the track playing, LUFS, rise and energy;
- its own genre, top moods and BPM, from the clip's own sound.

Video times need the offset: `--offset 0:14`, or it's worked out from the analysis' clip suggestions when
they have video times. A clip whose sound isn't clearly in the recording says so (another mix, or a phone's
room sound); place it by hand with `--at 2=41:20` (clip 2 starts 41:20 into the video; repeat `--at` for
several). `--recording` names the recording if it has moved; `--save` keeps the result in the analysis' JSON;
`--json` prints JSON. About 15 seconds a clip.

On a test mix of 22 house and melodic techno tracks, all sped up 12-20% with stems layered, 12 keys matched
Traktor's and 1 was one step away. Without the tracklist the mix was called Psytrance (0.59); with it, Trance,
Tech Trance and Psytrance at 0.13-0.16 each: a trance blend, with psy only where the tracks already leaned that way.

---

## 2. Scan your collection

```bash
dj-track-analyzer scan --traktor                   # every track in your Traktor collection
dj-track-analyzer scan ~/Music/Incoming            # folders (and their subfolders)
dj-track-analyzer scan --traktor ~/Music/Incoming          # both
```

`--traktor` reads Traktor's `collection.nml` and analyses exactly the tracks Traktor knows, wherever they're stored. It lists tracks Traktor knows but whose files are missing (moved, or on a disconnected drive).

**Skipped automatically:** Traktor's bundled samples, your Traktor recordings and sample/loop folders (read from Traktor's settings, so custom locations count), hidden folders and macOS `._` files.

- **Resumable.** Ctrl-C any time and run the same command again. Later runs only analyse new or changed files and drop deleted ones. Tag edits (by this app or another tagger) don't count as changes.
- **Catches up.** Without analysing tracks again, a scan also works out the genres of tracks whose BPM changed in your DJ app (a genre you set by hand stays), and adds the fitted BPM and the key model's key to tracks scanned before those existed.
- **Damaged files.** A file that can only partly be read is analysed from the part that can. The scan's output, the track's panel and the spreadsheet's `audio_note` say how much is missing.
- **Parallel.** About half your CPU cores, at most 5 workers. Each holds the models in memory (1.5–2.5 GB with MAEST), so 32 GB is plenty.
- **Time.** About 20 seconds per track per worker; on an M1 Pro, 470 tracks took 33 minutes with 5 workers.

| Option | What it does | Default |
|---|---|---|
| `--traktor` | Scan every track in Traktor's collection | off |
| `--nml <path>` | Use another `collection.nml` | the one chosen on the Setup tab, else the newest `Documents/Native Instruments/Traktor */` |
| `--exclude <folder>` | Leave a folder out; repeat for several. Earlier results from it are removed | none |
| `--include-recordings` | Also scan your DJ apps' recordings and samples (Traktor's and Rekordbox's) | off |
| `--workers N` | Parallel analysers | half your cores, max 5 |
| `--rescan` | Analyse everything again, even unchanged files (slow; some updates need it) | off |
| `--no-grid-check` | Don't check the beat grids of the tracks just analysed (a scan does, and listens to them for cue points, once you've run `grids check`; nothing is written to Traktor) | they're checked |
| `--write-tags genre` | Tag the files right after scanning (same fields as `tag --fields`) | off |
| `--csv <file>` | Write the spreadsheet somewhere else | `collection.csv` in the data folder |

**Results:**
- `collection.csv` in the [data folder](#where-your-data-is), a spreadsheet for Numbers or Excel (column guide in [the guide](https://puppi3-music.github.io/puppi3s-track-analyzer/commands/terminal.html#res-csv)). Write it again any time with `dj-track-analyzer export [file]`.
- A database that the hype and colour tools read.
- `dj-track-analyzer stats`: tracks per genre with average BPM, common keys, a BPM histogram, tracks per colour.

### Browse it all in a web page

```bash
dj-track-analyzer web
```

Opens `http://127.0.0.1:8766/` in your browser (double-clicking `Start Puppi3's Track Analyzer.command` on a Mac, or `Start Puppi3's Track Analyzer.bat` on Windows, does the same).

- **Simple or Full.** Simple shows what you need day to day and folds the rest away; Full shows everything. **View**, at the top right, switches. New libraries start on Simple, one from 1.x on Full.
- **Keys your way.** **View → Keys** names them as Camelot (8A), Open Key (1m) or Musical (Am), everywhere on the page. You can type a key in any of the three.
- **Themes.** **View → Theme** picks the page's colours: Midnight (the default), Graphite (the look before 2.0), Puppi3, Studio, Goth Girl, Goth Baddie, Bubblegum or High contrast, each in light and dark (System follows your computer). The guide follows your pick.
- **Find anything: ⌘K** (Ctrl+K on Windows and Linux): a track, a tab, a saved view, the corrections to decide (`todo`), something to do, or a mix by its date, its name or a track you played in it.
- **Changes waiting.** What you approve or mark (cues, grid fixes, colours, genres, keys, track names) is counted in a bar at the bottom of every tab. **Review & write…** there previews and writes all but the names together, with one undo; names have a button of their own.
- **Recent changes**, on the Upkeep tab: what was written and when, with **Undo…** on the newest.
- **Guide**, at the foot of the page or under **View**: how to do each thing, step by step. It comes with the app and works offline.

The tabs (eight on Simple, nine on Full):

- **Overview**: the `stats` numbers as charts. Click a bar, column or tile to list those tracks.
- **Tracks**: a searchable, sortable list. The search field also takes filters (`bpm:124-128`, `key:8A~`, `hype:>=7`, `-genre:techno`; `?` lists them), and **☆ Save view** keeps a set of filters under a name. Click a track for its genres, styles, moods, instruments and place on your colour scale, plus what mixes well with it. A dimmed key in brackets, like 5A (8B), is the key the analyzer heard, shown only when it disagrees with Traktor's (hover for both). The filter **Key unsure: ours and Traktor's don't agree** lists the tracks where the two keys are too far apart to mix (neighbouring keys aren't listed), to check by ear.

  **Corrections**, under the waveform, has what a track needs you to decide, a line each: a key that doesn't mix with the one the analyzer heard, its beat grid, a colour that sounds like another, and cues of yours that look off the phrase. A track with nothing to decide has no such box. The line over the list counts these tracks and links to each kind (`todo:any`, `todo:key`, `todo:cues`, `todo:colour`, `todo:grid`); the tab has a dot until all are decided.

  **Check by ear**, on the key's line, plays a soft chord in Traktor's key or ours over eight looped bars, so you can hear which one fits. Then **Traktor's is right** takes the track off the **Key unsure** list, and **Use ours** (or **Neither: use …**) goes into Traktor with your next write. The choices are in the normal library; in a tempo view you can listen only.

  Each check in the **All tracks** menu shows how many tracks it would list with the other filters you've set. **⇤ Wide** widens the panel for the waveform and cues. A page refresh keeps your filters, sort, scroll position and the open track.
- **Hype**: the hype finder.
- **Colours**: the `colors review` and `colors explain` results.
- **Tempo view**: the `tempo report` results.
- **Mixes**: saved `analyze` results of recorded mixes, each with:
  - the timeline: the hype and Traktor colour of each track you played, or loudness. Click a genre, style or mood of the mix to light up where it is in the timeline and the tracklist.
  - the tracklist check, with each track's mood as played and the key change from the track before
  - clip suggestions and chapters

  **Compare two mixes** by ticking both in the list: what differs, their timelines one above the other, their numbers, and both tracklists with the tracks in both marked.

  **All N mixes** (the button above the list) adds them up (the `mixes` command). **Analyse a mix…** lists Traktor's recordings and analyses the ones you tick in the background, one after another. A mix asked for while one is analysed waits its turn, **Stop all** empties the queue, and the bar says when one of them failed.

  **Started at** gives one recording's start time when its name doesn't say it (Traktor's names do), for the tracklist check (= `--start`). **Sort** above the list orders it by when you analysed or played each mix, or by length (the page remembers your choice). A recording saved twice shows its older saves as **older copy**. **Delete…** on a mix moves its file to `logs/deleted/` (move it back to restore it).
- **Files** (Full only): any other saved JSON.
- **Upkeep**: everything that writes into your DJ app or your files: Sync everything, each part on its own, backups, undo (below).
- **Setup**: what's done and what's next, with a button for each step (below).

**View → This page shows** (at the top right) switches the page between your normal library and a tempo view; it changes only the page. While a tempo view is loaded in Traktor or Lexicon (Lexicon only if you use it), a label under the tabs says so, on every tab. They update when you come back to the page after a `tempo load` or `native` in a terminal.

Browsing changes nothing. The page only writes when you press a button that says so (holds, cue approvals, saved samples, and the writers on the Setup tab), and anything that changes your files or Traktor shows a preview first.

In a tempo view, colours show as `tempo load` puts them into Traktor: your colour moved by how the track sounds at that tempo (the track's panel also shows yours at its own tempo). Hype comes from the last scan, and `colors explain` leaves out tracks that haven't had the deep listening pass yet.

The page runs only on this computer. Stop it with Ctrl-C.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/overview-dark.png">
  <img src="docs/img/overview-light.png" alt="The Overview tab: tracks per DJ genre with average BPM, a BPM histogram, tracks per Traktor colour and a Camelot wheel of keys">
</picture>

*Overview: the whole collection by genre, BPM, colour and key. Click any bar to list those tracks.*

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/track-dark.png">
  <img src="docs/img/track-light.png" alt="A track's panel: BPM and key (Traktor's and the analyzer's), colour with the model's guess and confidence, hype, loudness, a colour scale from Red to Magenta with your colour and the model's position, then bars for the top genres, Discogs styles, moods and instruments">
</picture>

*A track's panel: Traktor's BPM and key next to the analyzer's, your colour next to the model's, hype, and what the models hear: genres, Discogs styles, moods, instruments.*

**Setup tab: everything without a terminal.** A checklist from a fresh install to everything in your DJ app:

- **Get started:** download the models, pick your DJ app (Traktor or Rekordbox) and its library, scan (your DJ app's collection, a folder, or both), score hype.
- **Learn from your own work** (optional): your colours, your cue points, your own genres.
- **Extra tools** (optional): install ffmpeg and rubberband, scan a tempo view, check the beat grids. ffmpeg and rubberband come with Homebrew on a Mac, and with winget and Rubber Band's own build on Windows; on Linux it shows the command to run.

A line at its bottom points to the next tab.

**Upkeep tab: everything that writes.** Whenever you add music or retrain: everything that changes your DJ app or your files.

- **Sync:** **Sync everything into your DJ app** on top, with when it last wrote and what's waiting (scanned tracks the DJ
  app doesn't have, tracks without a colour); under it each part on its own: Genres, Colours, Hype, From the other app.
- **Fix and tidy:** Backups (how many old ones to keep), Stems (Traktor's stem links, the stems made for it), Undo (the
  last sync, change, copy or stems) and Take back (your files' original tags, Hype out of Comment). These buttons also stay beside the rows they belong to.
- **Recent changes:** what was written and when, with **Undo…** on the newest.

A dot on the tab, with a count, says when scanned tracks are waiting for a sync. On the Simple page the single writes
fold under **One part at a time**, and Fix and tidy stays folded until it asks something.

It shows what's done and what each step needs (for example 30 coloured tracks for the colour model). "Done" covers the models, how many Traktor tracks aren't scanned yet, files changed on disk since the scan, and trained models with their dates. **Update training** and **Update beat-grids** are greyed out when nothing is new or changed since the last run (hover for why).

A button starts the step's command in the background, one at a time. A progress bar and the live log show on the page and in a bar at the top of every tab, and **Stop** works like Ctrl-C (scans keep what's done). The command is shown, so you can run the same thing in a terminal later. Stopping the web page stops a running step too.

The Upkeep tab's writers each show **Preview…** first (the command's `--dry-run`: how much changes and, for most, a row for every track with its old and new values), then **Write it**, then **Undo**:

| Button | Same as | Undo |
|---|---|---|
| Genre tags in your files | `tag` (`--multi` when "close runner-up genres" is ticked) | `untag` |
| Sync everything into Traktor | `sync` (tick the steps in the preview: `--only`) | **Undo the last sync…** (`sync --undo`) |
| Copy Rekordbox into Traktor (when both are found) | `sync --copy` | **Undo the last copy…** (`sync --copy --undo`) |
| Genres, colours and Smartlists in Traktor | `traktor` (`--no-colors` when "colours too" is off) | `traktor --undo` |
| Hype in Traktor's Comment | `hype --traktor` | `traktor --undo`, or **Take it out…** (`hype --traktor --remove`) |
| Colour new tracks | `colors apply` | `traktor --undo` |
| Recolour clear disagreements | `colors review --apply --yes` (also on the Colours tab) | `traktor --undo` |
| Recolour or keep the listed tracks you pick | Mark rows **Approve** / **Keep** in the Colours tab (or tick several), then **Write…** (`colors review --apply --planned`; one by one: `--track PATH`) | `traktor --undo` |
| Load into Traktor (tempo view) | `tempo load` (`--lexicon` when ticked; also on the Tempo view tab) | `tempo native` |
| Switch Traktor to another tempo view | `tempo load --bpm 165 --switch` (Tempo view tab, or the header line's button) | `tempo load --previous` |
| Stem links in Traktor: **Check and repair…** | `stems` (check), `stems --fix --only …` (the ticked moves); **Send to Trash…**: `stems --trash --only …`; **Make stems**: `stems --make [--replace-traktors] [--limit N] [--quality …]`; **Check them all**: `stems --sound` | **Undo the stem repair** / **Undo the stems made for Traktor** (`stems --undo`); **Keep the new stems** (`stems --keep`) deletes the originals kept; the Trash: put them back from there |
| **Export stems…** (Tracks tab, or a track's panel) | `stems-export` (the dialog's choices are its options; files, not your DJ app) | **Undo last export** (`stems-export --undo`) |
| Backups: **Undo the last change…** | `traktor --undo` (refuses if Traktor saved since; **Undo anyway** is `--force`) | |

With Rekordbox chosen, the buttons say Rekordbox instead of Traktor. The writers refuse while your DJ app is open, exactly as in a terminal; the preview says so and offers **Check again**. The Hype tab has the Comment button as well.

**Hold a track's genre or colour.** In **Tracks**, tick tracks (the header box ticks every track shown), press **Hold** and choose **Hold genre** or **Hold colour**, or use the switches in a track's panel. Release a track the same way. A held genre or colour stays as it is in your files, Traktor and Lexicon. These skip it and count it as `genre_held` / `colour_held`: `tag`, `scan --write-tags`, `traktor` (also with `--overwrite-colors`), `colors review --apply` and `tempo load`.

Holding writes nothing at the time; it only changes the analyzer's own list. The colour hold is the same list as `colors review`'s "keep always". From a terminal:

```bash
dj-track-analyzer hold                                       # list held tracks
dj-track-analyzer hold --genre "Artist - Title"              # hold the genre of tracks whose path contains this
dj-track-analyzer hold --colour "Title" --release            # take one off the colour hold list
```

**Edit a track by hand.** Press **✎ Edit** at the top right of a track's panel: its BPM, key (Camelot), colour, genre and hype become fields where they're shown.

- **Save** writes colour, key and genre into Traktor too, plus the Hype in Traktor's Comment where the Comment already has one from `hype --traktor`. Quit Traktor first. A backup is made, and **Undo** in the panel puts the track back.
- **Cancel** leaves it as it was.

A colour you set is kept always and counts as yours when the colour model trains; a genre you set is held. Genre, hype and BPM stay yours when the analysis runs again (`scan`, `regenre`, hype scoring); **↺** next to one goes back to the analysis.

A BPM you set changes what the analyzer uses (search, mix suggestions, genre rules, sets, tempo views) but not Traktor: Traktor's BPM goes with its beat grid, which the analyzer never writes. Editing works in the normal library; colour, key and genre are refused while a tempo view is loaded in Traktor. From a terminal:

```bash
dj-track-analyzer edit "Title" --colour Magenta --key 8A --hype 3 --dry-run          # show what would change
dj-track-analyzer edit "Title" --genre "Progressive Trance" --bpm 128
dj-track-analyzer edit "Title" --clear genre --clear hype                            # back to the analysis
dj-track-analyzer edit                                                               # list tracks edited by hand
```

**Cue points and a mix loop, learned from yours.** The analyzer can learn where you put cues. It measures every bar on Traktor's own beat grid (loudness, bass, kick, brightness, timbre), and learns from the tracks you cued yourself which bars you cue and where you put your mix loop.

Each track's panel in the web page then shows its waveform with your cues on top and the suggestions below, plus a suggested loop. The waveform is coloured like DJ software (lows red, mids green, highs blue, ticks every 8 bars). Suggestions are named by what happens there: Intro, Drop, Breakdown, Kick in, Bass in, Lift, Outro, Phrase. Zoom in (+, pinch, ⌘+scroll or Ctrl+scroll, double-click) down to a single beat: close in, the waveform is cut from the audio at the screen's own resolution, down to single samples.

```bash
dj-track-analyzer cues train                   # learn from your cues (listens to the cued tracks first, ~13 min once)
dj-track-analyzer cues scan                    # listen to the other tracks with a beat grid too
dj-track-analyzer cues show "Title"            # suggestions for one track, next to yours
```

**Loop ideas.** Each track gets up to 6 loops, in your most common loop length. They're numbered L1-L6 as they come in the track, and the one most like your own loops is marked **most like yours** (**best match** with the starter model). They are:

- the two most like where you put your own loops
- two peak-energy loops: the cleanest-looping stretches within 1.5 dB of the track's loudest, with the kick playing. They stay outside the first and last 15% of the track, where DJ intros and outros sit (looser when too few qualify).
- then the stretches that loop most cleanly anywhere in the track: bars that sound alike at a steady level, starting on the bar grid chosen in training, at least 8 bars apart

Each is described by its sound (Peak groove, Lighter groove, No kick: pads / melody, very steady). On the test collection, the DJ's own loop was within 4 bars of one of the five ideas other than the peak ones 70% of the time (one suggestion alone: 34%). Each loop has:

- a pad that plays it looped
- a tick box to approve it as a loop cue
- a length menu (1-16 bars, as many as fit before the end; see Loop length below)
- **Save sample**: a WAV of exactly that loop in the DJ app's sample folder (Traktor's, or Rekordbox's sampler folder `~/Music/rekordbox/Sampler`), in a subfolder you pick (default `Track Analyzer loops`)

The sample is gapless and sample-identical to the track. It keeps the source sample rate and, for lossless files, the source's bit depth; MP3s are saved as 32-bit float, since their loud masters decode above full scale.

Every loop gets the same tiny fades at its two ends that Traktor puts on its own captured samples (64 samples, about 1.5 ms). Traktor reads a little past the end of a looping sample, and a loop cut from a loud groove would click there. Otherwise the samples are the track's own, cut on Traktor's timeline (see **Listen**), so they start exactly on Traktor's beat.

**smooth loop point** (off by default) fades the loop's last 5 ms into the audio just before its start, the way samplers do. A sound ringing over the end then isn't cut off with a click. It changes the loop pads too, so you can hear it before saving. Every other sample stays exact (saved as "…, smooth").

A loop that's already saved isn't saved twice: it shows **✓ saved in** its folder instead. "Already saved" means the same track, start, length and smoothing, in any sample folder, found by the note each sample carries. Files are never overwritten. **Open folder** and, after saving, **Show in Finder** (**Show in file manager** on Linux) take you to them. Needs ffmpeg.

**Listen.** Above the waveform is a small deck:

- ▶ Play, your hot cues 1-8 and every suggestion as pads: click one to jump there and play (loops play looped).
- A ▶ next to each item in the approve list. Corrections get ▶ yours and ▶ there; ▶ there plays the bar picked in its list, so you can hear which bar the phrase starts on.
- While something plays, its ▶ turns into ⏸, which stops it.

Click the waveform to move the playhead (it plays on only if it was already playing). Keys: Space plays/pauses, 1-8 hit your cues, ←/→ jump a bar, shift+←/→ a phrase (8 bars), ⌘/Ctrl+scroll zooms the waveform. Only files in your scanned library can be played, and only on this computer; a snapshot file has no audio.

Everything in the page runs on Traktor's timeline. Most MP3s start with a header frame and encoder padding (about 51 ms) that other decoders skip and Traktor plays. So the player, the waveform and the cue measurements shift those files to match Traktor's beat grid exactly (checked against Traktor's own captures). The first play of such a track takes a few seconds while a matching copy is prepared.

**at 145 BPM** (shown once you've scanned a tempo view; on by default while you browse one; with several views, the one you're browsing, else 145) plays the track as the view hears it. It's stretched with key lock by Rubber Band's R3 engine (it sounds best to the ear; the scan uses R2, which the models hear more truly), from the tempo the view's scan stretched from. It sounds like the scan's whole-track stretch, though the samples differ. Cue pads, loops, the waveform and bar/beat stay on the track's own timeline, so switching mid-play carries on from the same beat. Saved samples stay at the track's own tempo.

One Rubber Band uses one core (≈30 s for a track), so the player stretches 15 s pieces 8 at a time. Each piece starts 4 s early so the stretcher has settled, and the pieces are joined with a 30 ms crossfade. That takes ≈6 s for a 4-minute track; it starts when you open the track, and the last few tracks are kept.

**Approve and write them.** Under the waveform, tick the suggested cues and loop you want, and any proposed correction of your own cues. New cues and loops are listed together, one line each, in the order they play; suggestions on a cue you already have are only counted, on the last line. A correction is a yellow arrow: one of your cues the model would put 1-2 bars away, or onto the downbeat. It's judged by a model that never saw that track's cues, since some off-grid cues are on purpose.

Each correction has a list of other bars the model found for that cue, each with its score. They are the bar before and after, nearby bars it scores well, the suggested cues, and the downbeat of its own bar. ★ marks the proposal, and picking one ticks the move. Hovering a bar in the list lights it, and the cue where it is now, on the waveform.

To change your cues by hand:

- Move a cue: drag it on the waveform to another beat. The move is ticked under **Your cues moved by hand** (a cue you set by hand just moves).
- Move a cue that has no correction onto a suggestion: use **move my cue here…** next to that suggested cue. The move appears under **Your cues moved by hand**, ticked, where you can still pick another bar.
- Add a cue: **C** (or **+ Cue**) sets a new cue where the playhead is, on the nearest beat. Each new cue has a slot menu (a loop's shows once you tick it, when the panel is narrow): **Auto** takes a free hot-cue slot, or pick one your cue holds and that cue and the ones after it move up a slot. With a free slot, a folded list under **New cues and loops** offers more places for a new cue (lower scores, away from your cues and the suggestions).
- Delete one of your cues, loops or fade / load markers from Traktor: press the ✕ on its pad (or tick it under **Delete your cues**). Its slot is left free.
- **Number cues in order** puts your cue points 1-7 (and any new ones) in the order they play, filling the slots no loop holds. The pads show the new numbers at once and **Approve ticked** keeps it.

A volume slider on the deck sets the page's playback level only.

**Approve ticked** only remembers your choice. To write it:

1. Quit Traktor.
2. Press **Write to Traktor…** (in the track's panel or at the top of the Tracks tab). Before writing anything, it lists every new and moved cue across all approved tracks, and anything that won't fit.

It refuses while Traktor is open and makes a backup first. **Undo** afterwards puts it back, and brings your approvals back too. The same from a terminal:

```bash
dj-track-analyzer cues apply --dry-run          # what would be added / moved
dj-track-analyzer cues apply                    # write it (backup; undo: traktor --undo)
```

Approved items move into a **✓ Approved** group and show as your cues everywhere, as they'll be in Traktor: on the waveform, the pads and keys 1-8 (green = new, → = moved). They no longer count as corrections. **Ignore** hides a correction you disagree with (Restore brings it back; it returns by itself only if the cue moves). **Rescan track** measures the track's audio again and re-reads its beat grid and cues from Traktor's collection, which Traktor saves when it quits.

New cues go only into free hot-cue slots: cue points in 1-7, the loop in slot 8 when free. They're skipped within a bar of one of your cues (for a cue you set at the playhead, only on the same spot). If your hot cues were in time order, they stay so. A new cue between your 3 and 4 becomes 4, and your 4, 5, 6 become 5, 6, 7 (loops keep their slots). Deleted cues go first, and deleting one in slots 1-7 slides the ones after it back to close the gap (slot 8 stays).

Until you write, a pad that changes slot shows both numbers, like **4→5**, and **Delete your cues** names it the same way (Cue 4 → 5). So you always know which cue in Traktor you're deleting. Your own cues are only moved where you ticked a correction, and only if they're still where they were. A track whose beat grid changed after you approved is left alone. The Tracks filter **Cues approved, not written to Traktor yet** lists what's waiting.

`train` reports how often its suggestions land on the bars you cued, for tracks it never saw (cross-validated). On a test collection of about 470 tracks, 61% of suggested cues were on a bar the DJ cued and 64% of their cues were found. A cue every 16 bars gets 29% / 35%. The loop landed within 4 bars of theirs 36% of the time. Needs at least 30 tracks with 3+ of your own cue points; train again after cueing more.

**Loop length.** The length menu starts on the length you'd likely give a loop there. `cues train` also learns your loop lengths (1, 2, 4 or 8 bars) from how cleanly the audio loops at each length where you put your own loops. It keeps that only if it picks your length more often than always using your most common one (on the test collection 54% against 45% for always 4 bars). Otherwise it's your most common length. Changing the length of an approved loop saves it straight away.

**Beat grids that sit on the kicks.** The cue suggestions, loops and samples all trust Traktor's beat grid, so the analyzer can check that grid. In up to six 8-bar stretches where the kick plays, it finds where the kick lands against the grid lines. Each track's panel shows the result under its waveform, beside **Beat grid**:

- *on the kicks*: within a few ms
- *kick +14 ms*: a grid off by 10 ms or more, the same all through the track
- *BPM drifts*: the kick slides against the grid from start to end. Traktor's BPM is slightly off, which moving the grid can't fix; check it in Traktor.
- *couldn't tell*

To check a grid yourself:

- **Check it closely** zooms the waveform in to two beats where the kick was measured, with the grid lines bright. The kick's attack should start on the line. A proposed fix shows as yellow dashed lines. **Done checking** goes back.
- **click on the beat**, beside the player's volume, plays a click on every beat with the music turned down.

For a grid that's off:

- **▶ Click on the grid now** and **▶ Click on the moved grid** loop four bars in the player with a click on each grid line, so you can hear which is right. Switch between them while it plays.
- The box sets how far to move it.
- **Approve** remembers it, and **The grid is right** stops proposing it (until the grid changes): the panel then says "✓ marked as right", and **Take back** undoes it.

If the track has a stem file, the panel says whether the stem lines up with the track. Traktor uses one grid for both, so a stem that's off needs remaking first. (A grid set on a stem made without the MP3's 51.2 ms lead-in is off by exactly that, and the fix is set to it.)

Then quit Traktor and press **Write grid fixes to Traktor…** (in the panel or at the top of the Tracks tab). It lists what moves and makes a backup. Then it moves each approved grid together with every cue, loop and marker of that track (so they stay on the beat), and your approved cues for it. It offers **Undo**, which also brings back your approvals. The Tracks filter **Grid off the kicks or drifting** lists the tracks to look at. Checking takes about 3 minutes for 470 tracks the first time, then only new and changed grids. After that first check, every scan also checks the grids of the tracks it analyses and listens to them for cue points (`scan --no-grid-check`, or unticking **Check beat grids too** on the Setup tab, skips it):

```bash
dj-track-analyzer grids check                    # measure every track with a beat grid (cached)
dj-track-analyzer grids show "Title"             # one track's reading, and whether its stem file lines up
dj-track-analyzer grids apply --dry-run          # what the approved fixes would move
dj-track-analyzer grids apply                    # write them (Traktor closed; backup; undo: traktor --undo)
```

On the test collection, 403 of 473 grids were on the kicks (median 0 ms), 62 off, 2 drifting and 6 unclear. 41 of the off ones had been set on stem files that left out the MP3 lead-in.

**Starter model.** Until you train your own, suggestions and loop ideas come from a starter model that ships with the app. It learned from one DJ's hand-placed cues on that test collection (cues on 8-bar phrases, a 4-bar mix loop near the end). Run `cues scan` so it can hear your tracks. It doesn't propose corrections of your own cues; `cues train` replaces it.

**Share it.** **View → Export snapshot** (top right) saves the whole page as one HTML file, with the data inside: open it in any browser, offline, or send it to someone. It includes track names, file paths, playlists and play counts. A snapshot can't change anything, and mix suggestions in it use the default rule (same genre, BPM ±4%). From a terminal: `dj-track-analyzer web --export set.html`.

The Mixes and Files tabs read `logs/`. To get a mix there:

- Analyse it from the Mixes tab: **Analyse a mix…** takes one of Traktor's recordings, or drop any mix file on it. It's saved as `logs/<recording>.json`, replacing an earlier analysis of it.
- Save one there yourself with `analyze <mix> --tracklist --out logs/<name>.json`.
- Drop a JSON file saved elsewhere onto the page.

Use `--logs <folder>` (repeatable) to read other folders, `--port` for another port and `--no-open` to keep the browser closed. The launchers take the same options from a terminal: `./"Start Puppi3's Track Analyzer.command" --no-open` (give files and folders by their full path).

---

## 3. Genres in your files and in Traktor

### Write genres into the files' tags

Uses the saved scan; nothing is analysed again.

```bash
dj-track-analyzer tag --multi --dry-run            # 1. preview "old genre → new genre", changes nothing
dj-track-analyzer tag --multi                      # 2. write the genre tag
```

| Option | What it does | Default |
|---|---|---|
| `tag <folder>` | Only files in that folder | everything scanned |
| `--multi` | Tracks between two genres get both: `Acid Trance; Hard Trance` | off |
| `--multi-ratio 0.7` | With `--multi`: a runner-up needs at least this share of the top score | 0.7 |
| `--max-genres 3` | With `--multi`: most genres per track | 3 |
| `--fields genre,bpm,camelot` | Also write BPM and key. Fields: `genre`, `bpm`, `key` (Am, F#…) or `camelot` (8A…), not both | `genre` |
| `--min-score 0.3` | Skip weak guesses (see `genre_score` in the CSV); those keep their current genre | 0 |
| `--use-my-genre` | Write your trained genres instead, where one fits (section 8; **Genres used** on Both or Mine only does this always) | off |
| `--dry-run` | Preview the first 15 changes | off |

With `--multi`, clear-cut tracks keep one genre, and a runner-up that overlaps a chosen genre (Hard Trance + Trance) is left out so Smartlists can still tell them apart. **Navidrome** splits on `;`, lists the track under each genre, and picks the change up on its next library scan.

**Safety.** Before the first change to each file, its original genre, BPM and key tags are saved. Files that changed since they were scanned are skipped. Running `tag` again only touches files whose tags differ.

**Undo:**

```bash
dj-track-analyzer untag --dry-run
dj-track-analyzer untag                         # everything
dj-track-analyzer untag ~/Music/X               # one folder
```

### Put genres into Traktor and build genre Smartlists

Traktor keeps its own copy of every track's tags in `collection.nml`, so new file tags don't reliably show up on their own. `traktor` edits the collection directly.

> **Quit Traktor first.** It rewrites the collection when it closes, which would undo the change, so the command refuses while Traktor is running.

```bash
dj-track-analyzer traktor --dry-run                # preview
dj-track-analyzer traktor                          # do it, then start Traktor
```

What it changes, and nothing else (cue points, beatgrids, play counts and your playlists stay byte-for-byte the same):
- **Genre** of every scanned track in the collection, set to the file's genre tag (so run `tag` first).
- **Colour** of tracks that have none yet, once you've trained a colour model (section 4). Colours you set are never changed.
- A playlist folder **Genres (Track Analyzer)** with one **Smartlist** (a saved search that updates itself) per genre, e.g. *Hard Trance* = Genre contains "Hard Trance". Only for this app's genre names and your trained ones; a shop tag like "melodic techno, indie dance" doesn't get a Smartlist. Names inside other names are handled: *Trance* excludes Acid/Hard/Tech/Progressive Trance and Psytrance, *Techno* excludes Acid/Hard/Dub/Industrial Techno and Melodic House & Techno, *Hardcore* excludes Happy Hardcore.

Each run makes that folder match your genres, so keep customised copies of a Smartlist outside it. A Smartlist whose genre isn't in any file's tag any more is taken out; the preview lists those first. A track whose file can't be reached (a drive that isn't plugged in) keeps its genre's Smartlist, and accepting genres on the Tracks tab leaves the other Smartlists in.

| Option | What it does | Default |
|---|---|---|
| `--dry-run` | Preview only | off |
| `--undo` | Restore `collection.nml` from before the last run; run again to step back further | |
| `--undo --force` | Restore even though Traktor saved the collection since (loses what Traktor saved: plays, cues, edits) | |
| `--smartlists-only` / `--no-smartlists` | Only rebuild the Smartlists / only update genres | |
| `--restamp` | Only save each file's current modified time again (below); `--undo` takes it back | |
| `--genres-from-analysis` | Genres straight from the analysis (as `tag --multi` picks them; a genre set by hand as typed), leaving your files' tags as they are. Traktor may bring back a file's own genre when it re-reads that file's tags; writing again fixes it. On the page: "only in Traktor" | |
| `--no-colors` | Don't colour uncoloured tracks | |
| `--color-min-confidence 0.3` | Only colour the more reliable guesses | 0 |
| `--overwrite-colors` | Also replace colours you set yourself. Not recommended | off |
| `--nml <path>` | Another collection | newest Traktor folder |

Before every change it saves `collection.nml.before-track-analyzer-<date-time>` next to the collection, and it checks the result is valid before saving.

Old backups stay until you choose how many to keep: **Tidy up…** at **Old backups of Traktor's collection** on the Setup tab shows what would go. From then on every write, from the page or the terminal, keeps the newest 10 (or 20, or 50) of each kind (writes, crates and sets, tempo view switches, Traktor's settings) and the ones the last sync or copy needs for its undo.

> **Tested with Traktor Pro 4.5:** Traktor opens and saves a collection edited this way, and the genre Smartlists show the right tracks.

**Files touched by a sync tool.** Traktor reads a file's tags again when you load it into a deck if the file's modified time isn't the one it noted, and the file's own genre and comment then replace what the analyzer wrote (a tempo view's genre: the track leaves that view's genre Smartlist). Every write here notes the files' times, but a tool such as Syncthing can touch the files again later without changing them. When that happened, a line under the header on the page says how many tracks it affects and names the first few. It tells apart files touched since, tracks whose date in Traktor is later than their file's (Traktor changed the track itself; whether it reads those tags again isn't known) and tracks with no date in Traktor. It comes with **Fix…** (Traktor closed, a preview first): it notes the files' current times again, and with a tempo view loaded gives back the view's values Traktor already read away. A file whose title, artist, album or comment changed since Traktor read it is left alone. From a terminal: `dj-track-analyzer traktor --restamp --dry-run`, then without `--dry-run`; `traktor --undo` takes it back, also while a tempo view is loaded.

### Rekordbox instead of Traktor

On the web page's **Setup** tab, step 2, pick **DJ app: Rekordbox** and its `master.db` (found automatically, or **Browse…**). From then on, everything this README says about Traktor works with Rekordbox too:

- scan (`scan --traktor` reads every DJ app it finds)
- genres and colours
- hype in the Comment
- sets and crates as playlists
- cues and grid fixes
- the tempo view
- recorded mixes, checked against Rekordbox's History

A `--nml` path is Traktor's and is ignored with Rekordbox.

- **Quit Rekordbox before writing**; previews work while it's open.
- Before every write, `master.db` (and, for grid fixes, the tracks' analysis files) is copied to the data folder's `rekordbox-backups/`. `traktor --undo` puts back the last one, and refuses if Rekordbox changed the library since (`--force` restores anyway and loses those changes). It skips the backups made by loading a tempo view or switching back: `tempo native` undoes a load.
- Rekordbox has 8 fixed colours (Pink … Purple) rather than Traktor's 7; the colour scale is mapped onto them.
- **Grid fixes** (`grids apply`) rewrite the beat grid in the track's analysis file as one steady tempo, and move its cues with it. Tracks Rekordbox hasn't analysed are listed and left alone; tracks with tempo changes in their grid are listed, not moved. Re-analysing a track in Rekordbox replaces the grid.
- Works on Mac and Windows. Tested with Rekordbox 7.

### Sync everything into your DJ app

One command (or the Setup tab's **Sync everything into …** button) writes everything the analyzer has into the DJ app chosen on the Setup tab, with one preview and one undo:

| Step | What it writes |
|---|---|
| `tracks` | Points tracks whose file moved at the new file (found by file name, and size when the app stores it; two candidates → left alone and listed), and adds analysed tracks the app doesn't have yet |
| `colours` | Colours you accepted or picked on the page, and the recolours you approved on its Colours tab |
| `genres` | Genres, predicted colours for uncoloured tracks, genre Smartlists / smart playlists |
| `genre_picks` | Genres you accepted on the Tracks tab (**Accept suggestions → Genres**): the genre the table shows, files' tags left as they are; runs after `genres`, so these win |
| `keys` | Keys you chose under **Corrections** in a track's panel; runs after `genres`. A track whose key changed in the DJ app since you chose is left alone. Rekordbox gets them under the key name your library already uses (`9m`, `4A`, `Fm`), else Rekordbox's own (`Am`, `F#m`) |
| `hype` | Hype in the Comment |
| `cues` | Cues you approved on the page; approved cues you deleted in the DJ app since are put back (only added cues, never moves) |
| `grids` | Grid fixes you approved |
| `crates` | Warm-up, peak and closing crates as playlists |
| `samples` | Loops saved as samples on the page (Rekordbox: copied into its Sampler folder) |
| `stems` | The stems you exported as DJ tools that the app doesn't have yet, in a "Track Analyzer stems" playlist. Each takes its track's BPM and key; in Traktor also its beat grid (moved by MP3's decoder delay where there is one), locked so Traktor's analysis keeps it. Rekordbox makes the grids itself: check an acapella's or a drum stem's |

```bash
dj-track-analyzer sync --dry-run                   # preview every step, write nothing
dj-track-analyzer sync                             # quit Traktor / Rekordbox first
dj-track-analyzer sync --only tracks,cues          # just some steps
dj-track-analyzer sync --undo                      # put back the library from before the whole sync
```

A step with nothing to do is listed with its reason and skipped. Set playlists aren't rebuilt (each has its own arc and name: `set --traktor`). `--undo` also brings back the approvals the sync used (cues, grid fixes, accepted genres, chosen keys). It refuses if the DJ app changed the library since; `--undo --force` restores anyway and loses those changes.

While a tempo view is loaded, a sync writes only that view's crates (see [section 5](#warm-up-peak-and-closing-crates)) and skips the other steps.

**Copy the other app's library** (`--copy`, or the page's **Copy … into …** button): when you have both Traktor and Rekordbox, this brings what the *other* app has into the chosen one:

- tracks it lacks
- genres and colours: the other app's value wins where it has one; an empty value never erases
- hot cues and loops, into free slots (nothing of yours moves)
- Traktor's beat grids into Rekordbox (tick them on the page; untested in real Rekordbox)
- its playlists, in a **From … (Track Analyzer)** folder
- its samples

Recordings are never copied. It has its own undo, separate from the sync's. It always copies into the app chosen on the Setup tab: to copy the other way (Traktor into Rekordbox, or back), choose the other app there first.

```bash
dj-track-analyzer sync --copy --dry-run
dj-track-analyzer sync --copy --only tracks,cues,playlists
dj-track-analyzer sync --copy --undo
```

### Stems Traktor lost track of

Traktor 4 keeps the stems it makes for a track in its stems folder, under a name worked out from the track's audio fingerprint; nothing in the collection points at the file. When a track's file changes (new tags, or a sync tool rewriting it) and Traktor reads it again, the fingerprint changes: the stem stays on disk under the old name, and Traktor shows the track without stems. This is Traktor only (Mac and Windows).

On the Upkeep tab, under **Fix and tidy**, **Stem links in Traktor → Check and repair…** (there when Traktor's stems folder is found) says how many tracks have their stems and lists:

- **Stems to relink**: a stem no track uses that fits exactly one track (same artist, title and length), ticked. The repair renames the file to the name the track has now and sets Traktor's "has stems" flag.
- **More than one track fits**: pick the track, or leave it (the default: nothing moves).
- Tracks that have their stem but not Traktor's stems flag: the repair sets the flag.
- **Stems no track uses**: no track to go to, or the track has a new stem since. They stay where they are unless you tick them and press **Send to Trash…**.

Quit Traktor first. The repair shows a preview, backs up `collection.nml` beside it, and renames stem files; it never deletes one and never clears a stems flag. **Undo the stem repair…** (Upkeep tab, in the Stems heading) gives the files their old names back and puts the collection back. It refuses if Traktor saved the collection since; `--force` restores anyway and loses those changes. Stems sent to the Trash (the Recycle Bin on Windows) aren't part of the undo: put them back from there.

```bash
dj-track-analyzer stems                         # check: tracks with their stems, and the stem files no track uses
dj-track-analyzer stems --fix --dry-run         # what the repair would rename and flag
dj-track-analyzer stems --fix                   # quit Traktor first: every clear match, and the missing flags
dj-track-analyzer stems --fix --only OLD=NEW    # just these moves (stem IDs as the check lists them), also where more than one track fits
dj-track-analyzer stems --trash --dry-run       # the left-over stems that would go to the Trash (--only ID,ID for some)
dj-track-analyzer stems --undo                  # the last repair's files and collection back
```

### Stems made for Traktor

Traktor 4 makes its own stems, and NUO Stems can make them for it; this app can too, with its best models, and puts them where Traktor looks for each track's stems, so they load in a stem deck like Traktor's own. In a blind test on a test collection, stems made with BS-RoFormer SW (**Best+**) scored 4.1 of 5 against 1.9 for Traktor's own, and level with NUO Stems' (3.9 each).

The same dialog, **Stem links in Traktor → Check and repair…**, has **Make stems for Traktor**:

- **Tracks with no stem file** get one. A track Traktor hasn't analysed yet has no name for its stem: load it once in Traktor first.
- **Also replace Traktor's own stems** (a tick): stem files Traktor made itself are replaced too. Each original is moved to `Stems backup` beside Traktor's stems folder first, and stays there until **Keep the new stems…** (Upkeep tab, in the Stems heading) deletes it.
- NUO Stems' files and the ones made here are never replaced.
- Tracks in Traktor's samples and recordings folders get no stems (one-shots and sets), unless you pick one on its own in its player.
- NUO Stems lists a track with stems made here as having none: it only counts its own files. Traktor plays ours all the same. If you make that track's stems in NUO Stems, NUO's take the place of ours, and an undo here leaves NUO's file and the track's stems flag alone.
- **Stems:** **Best+** when BS-RoFormer SW is downloaded, else **Best**; **Fast** works too, but its stems are the roughest.
- **This run:** all of them, or the next 25 or 5. Each run is one undo.

Stems not made yet are made first, track by track in the jobs tray, as **Make stems** makes them (while Traktor is open they wait, unless you let them run). The stem files and Traktor's "has stems" flags are written only while Traktor is closed: a run started with it open waits for it to quit. `collection.nml` is backed up first. **Undo the stems made for Traktor** (Setup tab) deletes the files the last run made (one changed since is kept), moves Traktor's originals back, and clears only the stems flags that run set, so nothing Traktor saved since is lost. Only the last run can be undone; earlier runs' originals stay in `Stems backup` until you keep the new stems.

Each file is AAC 320 kbps with the track and its four stems (drums, bass, other, vocals), tagged like the track, and lined up to Traktor's time of the track (an MP3's lead-in included, as Traktor plays it). On Windows this hasn't been tried in Traktor yet 🧪.

```bash
dj-track-analyzer stems --make --dry-run                  # what would be made: tracks without stems, Traktor's own, the ones left alone
dj-track-analyzer stems --make                            # every track without a stem file (Best+, else Best)
dj-track-analyzer stems --make --replace-traktors --limit 25   # also Traktor's own stems, the next 25 tracks
dj-track-analyzer stems --make FILE…                      # just these tracks (or --playlist NAME)
dj-track-analyzer stems --undo                            # the last run back
dj-track-analyzer stems --keep                            # delete the originals waiting in "Stems backup"
```

### How Traktor's stems sound

A stem file can be wrong while it looks fine: made from another version of the track, or off the track's time (some stem files leave an MP3's lead-in out and play about 50 ms early against the grid). **How they sound** in the same dialog listens to each track's stem file against the track and lists the ones off in time (by how many ms) and the ones that don't match the track, with who made each. It goes by the sound, not by file dates, so a sync tool that only touches files doesn't make every stem look out of date. About a second a track the first time; a track and stem file unchanged since aren't measured again. Nothing is changed until you press **Fix…** beside the list, which asks what to do with each (below).

```bash
dj-track-analyzer stems --sound            # every track's stem file (or FILE… for some)
dj-track-analyzer stems --make --replace-flagged FILE   # ours in place of a stem file the check found off
```

The page also checks by itself: each new or changed stem file is measured in the background when the page opens and
after a scan, a sync or a stems job, while Traktor is closed and no job runs. One that doesn't line up shows in a
notice under the tabs, in the track's player and in the Upkeep tab's **Stems** section, with **Fix…**: remake NUO
Stems' in NUO Stems (it's checked again by itself), or put ours in its place (Traktor's own and ours too; never another
app's). The file there waits in `Stems backup` until **Keep the new stems**, and one undo takes the run back.
**Check new stem files by themselves** in the same section turns it off.

### After editing `dj_genres.json`

```bash
dj-track-analyzer regenre             # genres again from the saved scores, in seconds; updates the CSV
```

Your files and Traktor only change when you then run `tag --multi` and `traktor`.

### Keys of tracks scanned earlier

Tracks scanned before the key model came in have only Essentia's key. The next `scan` adds the model's key without analysing them again (about a second per track per core); `keys` does only that, and compares the keys:

```bash
dj-track-analyzer keys                 # key for tracks without one, then the comparison
```

| Option | What it does | Default |
|---|---|---|
| `--rescan` | Measure every track again | only tracks without one |
| `--workers 4` | Tracks measured at once | all cores but two |
| `--show 20` | How many of the least confident keys to list | 20 |
| `--json` | JSON instead of the report | off |

The report shows how often each key agrees with Traktor's, by kind of mistake (a fifth apart, relative or parallel major/minor, other), and the tracks the model was least sure of.

---

## 4. Colours: learned from your colour-coding

If you colour-code tracks in Traktor, the app learns your system from the tracks you've already coloured and suggests colours for the rest. It reads Traktor's 7 colours as one ordered scale:

**Red** (1) → **Orange** → **Yellow** → **Green** → **Blue** → **Violet** → **Magenta** (7)

It works best when your colours mean something that runs in that order. The labels assume Red = hardest/darkest and Magenta = softest/prettiest; the model itself just learns whatever order you use.

**Starter scale.** Until you train your own, the app uses a starter model that ships with it. It learned from one DJ's colours on a test collection of about 470 tracks (Red = hard, heavy … Magenta = peaceful, pretty). Scans predict colours with it and `colors apply` can write them. `colors review` waits for your own model, since it compares your colours with what it learned from them. After `colors train`, colours come from the starter, yours or Both (a mix: 25%, 50% or 75% yours, whichever came
closest). Training tries all three on your coloured tracks, the starter only on tracks it didn't learn from, and
uses the one with the lowest error. With fewer than 30 such tracks it uses yours. `colors train --use
starter|both|mine|auto` picks one yourself, and `colors switch [--use MODE]` shows or changes it later without
training; `--use auto` goes back to the one measured best. `cues train` and `cues switch` do the same for cue
points.

On the page this is the Setup tab's **Colours used** (at **Your colour scale**) and **Cue points used** (at **Your
cue points**): **Auto** (the best measured, also tagged **best**), **Starter**, **Both (N% yours)** and **Mine only**, each
with its measured number (colours: average error per colour, lower is better; cues: how well it finds your cue points
to the bar, higher is better). Switching colours runs a short job that recolours your scanned tracks; switching cues
takes effect at once. A model trained before this could be measured shows no numbers: press **Update training** once
(see the [guide](docs/GUIDE.html#model-switch)).

```bash
dj-track-analyzer scan --traktor                  # 1. analyse your Traktor tracks
dj-track-analyzer colors train                    # 2. learn your scale (only reads Traktor's files)
```

`colors train`:
- **First run:** a "deep listening" pass over all scanned tracks: MAEST's inner representation (texture, atmosphere, melody) plus mood, instrument and vocal scores. Cached; later runs take about a minute.
- Tries several models and keeps the one with the lowest error *averaged per colour*, so Red and Magenta count as much as the crowded middle. All scores are measured on tracks the model didn't train on.
- Prints a colour-scale check (BPM, loudness, aggressiveness per colour), the instruments that change most from Red to Magenta, and the tracks whose sound disagrees most with your colour.

**How good is it?** That depends on how consistent your colours are and how much they follow the sound. On a test collection of about 470 house/techno/trance tracks (Red = hard … Magenta = pretty), it was off by **1.10 colours** on average (always guessing the middle colour: 1.59). It was right or one step off **70%** of the time. Neighbouring colours were close to a coin flip from the sound alone; the two ends were clearly apart. `colors train` prints these numbers for your collection. Retrain whenever you've coloured more tracks.

After training, every scan predicts a `color`, a `position` (5.4 = Blue leaning Violet) and a `confidence`: how often tracks placed there really had that colour. Most tracks are 0.2–0.3.

### The colour commands

| Command | What it does | Traktor |
|---|---|---|
| `colors train` | Learn your scale (above) | can stay open |
| `colors apply` | Scan new Traktor tracks, predict their colours, colour only the uncoloured ones | **closed** (except `--dry-run`) |
| `colors review` | The tracks whose sound disagrees most with your colour, judged by a model that never saw that track's colour | can stay open |
| `colors review --apply` | Recolour only the clearest disagreements | **closed** (except `--dry-run`) |
| `colors explain` | What each colour means in your collection (below) | can stay open |
| `colors guessed` | The colours `apply` / `traktor` wrote that nobody has checked yet (below) | can stay open |
| `colors switch [--use MODE]` | Which model colours your tracks (starter / both / mine / auto); `--use` changes it, no training | can stay open |

| Option | Works with | What it does | Default |
|---|---|---|---|
| `--dry-run` | `apply`, `review --apply` | Show which colours would be set | off |
| `--min-confidence` | `apply` / `review --apply` | Only set guesses at least this reliable | 0 / 0.75 |
| `--min-gap 2.5` | `review --apply` | How many colours away from yours a track must sound | 2.5 |
| `--yes` | `review --apply` | Recolour every qualifying track without asking about each one | off |
| `--track PATH` | `review --apply` | Recolour only this track (full path, as `review` lists it), whatever the thresholds, without asking; repeat for several | off |
| `--planned` | `review --apply` | Write what's marked in the web page's Colours tab: recolour the approved tracks, keep the kept ones always | off |
| `--refresh-views` | `train` | Afterwards redo every tempo view's colours with the new model (`tempo refresh`) | off |
| `--use MODE` | `switch`, `train` | Then colour tracks with `starter`, `both` (a mix of yours and the starter's), `mine`, or `auto` (the lowest error measured on your tracks) | auto |
| `--kept` | `review` | List the tracks on your keep-always list | off |
| `--keep TEXT` | `review --kept` | Put the coloured tracks whose path contains TEXT on the keep-always list (10 matches at most) | — |
| `--forget TEXT` | `review --kept` | Take tracks whose path contains TEXT off the keep-always list | — |
| `--accept TEXT` | `guessed` | These guessed colours are right: the tracks whose path contains TEXT (10 at most), or `all` | — |
| `--workers N` | `train`, `explain`, `apply` | Parallel workers for the deep listening pass | half your cores, max 5 |
| `--no-deep` | `train` | Skip the MAEST/mood/instrument features (faster, less accurate) | off |
| `--json` | `explain` | Raw numbers instead of tables | off |
| `--nml <path>` | all | Another collection | newest Traktor folder |

`review --apply` asks about each track first (yes / no / keep always / all the rest / cancel). It skips tracks you've recoloured (or taken the colour off) since training, and ones you marked **Keep** or picked a colour for on the web page. `--yes` skips the questions, and they're skipped anyway when the input isn't a terminal.

**Keep always** (`k`) keeps your colour and puts the track on a keep-always list, so `review --apply` never suggests it again; plain `review` still lists it, marked `kept`. The list lives in the analyzer's database, not in Traktor.

- See the list: the Colours tab's **Kept always** card, or `colors review --kept`
- Add tracks: `--keep "<part of the name>"`
- Put one back in play: **Forget** on its row in **Kept always**, or `--forget "<part of the name>"`

`apply` and `review --apply` make the same backup as `traktor`, so **undo** is `traktor --undo` (Traktor closed).

**What training learns from.** Every colour you set or accepted, whoever suggested it. A recolour you said yes to in `review --apply` counts as yours. A colour `apply` or `traktor` filled in (or replaced, with `--overwrite-colors`) is the model's own guess that nobody looked at, so `train` leaves it out. Learning from its own guesses would only make the model surer of its mistakes. Such a colour counts once you change it in Traktor, or accept it:

- in a terminal: `colors guessed --accept "<part of the name>"` (or `all`)
- on the Tracks tab: pick **All tracks → Colour guessed by the app, not checked yet**, tick tracks and choose **Accept suggestions → Guessed colours are right**
- in a track's panel: **It's right**

The Setup tab shows how many colours and cued tracks are new or changed since you trained your own models, so you know when **Update training** has something to learn. A yellow dot on the Setup link means there is: the bar at the top of the tab says what, with a button to retrain and **Not now**, which clears the dot until something else changes. (It counts from the first training after this update.)

**Your no's are kept too.** Every no or ignore you give a suggestion is logged in the analyzer's database:

- a **no** or **keep always** in `review --apply`
- holds
- cue corrections you ignore
- the suggested cues you leave unticked when you write cues
- grids you mark as right (with what the check measured)
- the grid fixes you write

Training doesn't use the log yet. It's there so that, once there are enough answers, we can test whether giving them extra weight makes the suggestions better.

**`colors explain`** (first run adds about 10 minutes of analysis) shows:

- per colour, each with its correlation with your scale: approachability, moods, instruments, vocals, drop height, intro length, breakdowns, BPM, loudness, key, length, median plays and share of purchased tracks
- your playlists sorted hard → pretty
- how often each colour is played in the first, middle and last third of your sets (from Traktor's History)
- how consistent each artist's colours are

---

## 5. Hype (1–10), sets and crates

How hype a track is, ranked within your collection: 10 = more hype than 90% of your tracks. Half the score is the "rave" sound (trance, hard trance, hands-up, hardstyle rather than deep or tech house), half is energy (loudness, party and aggressive moods vs relaxed). On a test collection of about 470 house/techno/trance tracks, it matched the star ratings well enough to sort by, but not well enough to guess stars. The style half favours trance and hard dance, so it suits those collections best.

```bash
dj-track-analyzer hype                                       # most hype first
dj-track-analyzer hype --least                               # chill first
dj-track-analyzer hype --bpm 126 --key 8A --colour Yellow
dj-track-analyzer hype --gems                                # hype 8+ but 4 stars or fewer, or played at most once
```

| Option | What it does | Default |
|---|---|---|
| `--least` | Chill end first | off |
| `--colour Red` | Only this colour (yours, else predicted) | all |
| `--bpm 126` | Only tracks near this BPM | all |
| `--bpm-tolerance 4` | BPM window in % | 4 |
| `--key 8A` | Only tracks that mix with this Camelot key | all |
| `--gems` | Very hype but few stars or plays | off |
| `--limit 50` | How many tracks to show | 25 |
| `--json` | Raw output | off |

### Hype in Traktor's Comment

> **Quit Traktor first.**

```bash
dj-track-analyzer hype --traktor --dry-run             # preview
dj-track-analyzer hype --traktor                       # write "Hype 08" into Comment
dj-track-analyzer hype --traktor --remove              # take it out again (this is the undo)
```

It's added after any text already in Comment ("Check intro" becomes "Check intro · Hype 08"); re-running only updates the Hype part. A "Hype NN" left in Comment 2 from older versions is taken out; to do only that, run `hype --traktor --clean-comment2`.

Each track is marked as up to date with its file, so Traktor doesn't re-read the file's comment tag over it. The exception is a track whose file's title, artist, album or comment were edited since Traktor last read them. Those tracks are skipped and listed under `skipped_examples`, so Traktor still picks up your edits: open Traktor, load them (or run **Check Consistency**), quit, and run it again.

It refuses while Traktor is set to write tags into your files (Preferences → File Management), since Traktor would then copy "Hype NN" into the files. Turn that off, or add `--force`.

In Traktor, show the **Comment** column and sort by it. Because hype is relative, it can shift a step when you add many tracks, so re-run after big additions.

### Plan a set

A set that follows an arc on two axes at once, colour (hard ↔ pretty) and hype (chill ↔ peak), with keys that mix from track to track. Each slot of the set gets a target colour and hype from the arc. The planner picks the order that stays closest to it, avoiding:

- key clashes (same key, ±1 on the Camelot wheel and the relative major/minor count as mixing)
- the same artist twice in a row
- with `--bpm-step`, big BPM jumps

More stars help a little. It only reads, unless you add `--traktor`.

```bash
dj-track-analyzer set                                          # 20 tracks, warm-up arc
dj-track-analyzer set --arc journey --tracks 30
dj-track-analyzer set --arc Magenta/3,Red/9,Violet/6           # your own arc: colour/hype points, evenly spaced
dj-track-analyzer set --tempo 145                              # colours and hype as heard at 145 (needs that tempo view)
dj-track-analyzer set --arc peak --bpm-step 3 --bpm 124-132          # BPM rising 124 → 132, ≤3% per step
dj-track-analyzer set --playlist "My crate" --start "Opening track"
```

| Option | What it does | Default |
|---|---|---|
| `--arc NAME` | `warmup` (Magenta/2 → Green/6.5), `peak`, `journey` (pretty → hard peak → back), `closing`, `mine` (the average colour and hype in each fifth of your Traktor History sessions), or your own points like `Magenta/3,Red/9` | `warmup` |
| `--tracks 20` | How many tracks | 20 |
| `--tempo 145` | Plan with the colours and hype of that tempo view, for when you play everything at one tempo with key lock (keys stay the tracks' own) | each track at its own tempo |
| `--bpm-step 3` | Each next track within this many % of the last one's BPM | off |
| `--bpm 124-132` | Only tracks in this BPM range; with `--bpm-step` the set's BPM also rises across it | all |
| `--genre NAME` | Only tracks with this genre among their top three | all |
| `--playlist NAME` | Only tracks in this Traktor playlist | all |
| `--min-stars 4` | Only tracks with at least this many stars | all |
| `--start TEXT` / `--end TEXT` | Open / end with the track matching TEXT | |
| `--exclude TEXT` | Leave out tracks matching TEXT (repeat it for more) | |
| `--traktor [--name NAME] [--dry-run]` | Also write the set as a playlist in a **Sets (Track Analyzer)** folder in Traktor (Traktor closed). A playlist of the same name there is replaced | off |
| `--remove NAME` | Take that playlist out of the folder again (the undo) | |
| `--json` | Raw output | off |

The table shows each slot's aim next to the track chosen for it, ✗ where a key doesn't mix with the track before, and the set's length if every track played in full. Colours marked `?` are the model's guesses for tracks you haven't coloured. Writing the playlist backs up `collection.nml` first (`collection.nml.before-set-…`); undo it with `set --remove NAME` rather than `traktor --undo`, which works while a tempo view is loaded too.

### Warm-up, peak and closing crates

Three crates by rule, from colour and hype:

| Crate | Colours | Hype | Sorted |
|---|---|---|---|
| Warm-up | Green … Magenta | 1–5 (`--warmup-max-hype`) | most approachable first |
| Peak | Red … Yellow | 8–10 (`--peak-min-hype`) | most hype, then hardest first |
| Closing | Blue … Magenta | 6–10 (`--closing-min-hype`) | most hype, then prettiest first |

```bash
dj-track-analyzer crates                                 # show them (15 per crate; --limit for more)
dj-track-analyzer crates --tempo 145                     # with the 145 view's colours and hype
dj-track-analyzer crates --traktor --dry-run             # preview, then without --dry-run (Traktor closed)
dj-track-analyzer crates --remove                        # take them out again (the undo; add --tempo 145 for those)
```

With `--traktor` each crate becomes a playlist in a **Crates (Track Analyzer)** folder. Re-running replaces them, so run it again after scanning or recolouring. With `--tempo 145` the playlists are named "Warm-up @145" and so on, next to the normal ones. **Sync everything** writes the crates that go with what's loaded: with the 145 BPM view loaded the @145 ones, and after you switch to another view or back to normal, the next sync takes them out again. A track can be in more than one crate when the hype ranges overlap (with the defaults they don't). `--bpm`, `--genre`, `--playlist`, `--min-stars` and `--exclude` narrow the pool as for `set`.

Approachability is a model's guess at how easy a track is to get into; it runs with prettier colours and lower hype.

---

## 6. Your catalogue at your play tempo (tempo view)

If you play a set at one tempo with key lock, `tempo` stretches every scanned track to that tempo with [Rubber Band](https://breakfastquay.com/rubberband/) (pitch kept, like key lock; its R2 engine, which changes the sound for the models far less than R3 does). Then it analyses it again: genre, moods, colour and hype. Your normal results are never touched.

**Pick any tempo.** The default is 145; add `--bpm 140` (or any tempo) to `scan`, `report`, `export`, `nml`, `refresh` and `load`. Each tempo is a separate view with its own data in the data folder's `at-<bpm>/`, so several can exist side by side. Only one can be loaded at a time, and `native` switches back whichever one is. The examples below use the default.

```bash
dj-track-analyzer scan --traktor                     # new tracks first
dj-track-analyzer tempo scan                         # about half an hour the first time; resumable, then only new tracks
dj-track-analyzer tempo report                       # what changes at that tempo: genres, colours, hype
dj-track-analyzer tempo export                       # at-<bpm>/collection.csv
dj-track-analyzer tempo nml                          # at-<bpm>/collection.nml, a standalone copy
dj-track-analyzer tempo refresh                      # redo genres, colours, hype from the cache (seconds)
dj-track-analyzer tempo status                       # which view is loaded where
```

Run `tempo refresh` after editing `dj_genres.json` or retraining colours.

### Switch Traktor to the view and back

> **Quit Traktor first** for `load` and `native`.

```bash
dj-track-analyzer tempo load --dry-run               # preview
dj-track-analyzer tempo load                         # switch Traktor to the view
dj-track-analyzer tempo native                       # switch back (this is the undo)
```

With a view already loaded, `load` refuses. To go from that view straight to another tempo (Traktor or Rekordbox), use
`--switch`: one write, and the preview shows what really changes. `--previous` is its undo, back to the view your DJ
app had before. On the page: **Switch Traktor to 165 BPM…** on the Tempo view tab, or the button in the line under the
header when the page shows another tempo than Traktor has.

```bash
dj-track-analyzer tempo load --bpm 165 --switch --dry-run   # preview
dj-track-analyzer tempo load --bpm 165 --switch             # from the loaded view straight to 165
dj-track-analyzer tempo load --previous                     # undo: back to the view before
```

While loaded, Traktor shows per track:
- **Genre**: the genres heard at the view tempo.
- **Colour**: *your* colour, moved by how far the model thinks the track shifts at that tempo next to the rest of your collection (your Blue, one step harder → Green). Uncoloured tracks stay uncoloured.
- **Comment**: the "Hype NN" part becomes the hype at that tempo; your own text there stays.
- **Smartlists**: "Genres (Track Analyzer)" is replaced by "Genres @145 (Track Analyzer)" (@ the view tempo).
- **Clock tempo**: set to the view tempo. Tracks follow it only with Sync on and the clock as master, which Traktor doesn't save.

`native` puts back only those fields, so cue points, plays, History and tracks added meanwhile carry over. If you changed a genre, colour or Comment yourself while the view was loaded, `native` keeps your change and lists it under `kept`. The clock always goes back to your tempo.

While the view is loaded, `hype`, `stats` and `export` use the view's data (hype at the view tempo); add `--native` for each track at its own tempo.

Safety while the view is loaded:
- `traktor`, `traktor --undo`, `sync --copy`, `hype --traktor`, `colors apply`, `colors review --apply`, `cues apply`, `grids apply` and `edit` refuse to run, so they can't mix your values into the view. `colors train` and `colors explain` refuse too: they read your colours from Traktor, and the view's shifted colours would skew them.
- Sets and crates can still be written: they're playlists, not your tracks' values. `sync` writes only the view's crates and skips its other steps.
- `load` refuses while Traktor writes tags to your files (Preferences → File Management; `FileAccess.TagsSerialization` in Traktor Settings.tsi), because Traktor could write the view's genres into them and `native` only restores the collection. `--force` loads anyway.
- When a file changed since Traktor last read it, Traktor re-reads its tags on deck load and the file's genre and colour replace the view's. `load` sets each changed entry's modified stamp to the file's own time to prevent that; `native` puts the old stamp back. (Not yet confirmed in real Traktor.)
- Backups are named `collection.nml.before-tempo-view-…` and `Traktor Settings.tsi.before-tempo-view-…`; `traktor --undo` never puts them back.

| Option | Works with | What it does | Default |
|---|---|---|---|
| `--bpm 140` | all but `native`, `status` | The view's tempo; each has its own `at-<bpm>/` folder | 145 |
| `--all` | `scan` | Every tempo view you have, one after the other, instead of `--bpm` | off |
| `--workers N` | `scan` | Parallel analysers | half your cores, max 5 |
| `--rescan` | `scan` | Analyse again even if cached | off |
| `--limit 30` | `report` | Tracks per list | 15 |
| `--json` | `report` | Raw output | off |
| `--out <file>` | `export`, `nml` | Write somewhere else | `at-<bpm>/` |
| `--dry-run` | `load`, `native` | Show what would change | off |
| `--force` | `load` | Load even while Traktor writes tags to files | off |
| `--switch` | `load` | Go straight from the loaded view to this one, in one write (not with `--lexicon`); with no view loaded, a plain load | off |
| `--previous` | `load` | Load the view the DJ app had before the last `--switch` again (that switch's undo); `--bpm` is ignored | off |
| `--lexicon` | `load`, `native` | Switch Lexicon too (below) | off |
| `--nml <path>` | all | Another collection | newest Traktor folder |

**How to read it.** The genre, mood and instrument models learned from millions of tracks, each at the tempo it was released at. Almost no house was released at 145, so the models have hardly ever heard a house track there. Stretched to 145, a rolling house track sounds to them like the trance and psytrance they *did* hear at that tempo. Read the view as how the models hear the sped-up track, not as facts.

The worst case, psytrance, is held back. In the view, psy only counts as much as the track already had at its own tempo, so most tracks that turn trancey become Trance or Progressive Trance instead. A Rubber Band pass without a tempo change gives the normal results, so the shifts come from the speed. Traktor's own stretcher sounds close to Rubber Band, not identical.

> **Tested with Traktor Pro 4.5:** a `tempo scan` of about 470 tracks; loading the view into Traktor, which opened and saved it; and `tempo native` putting back every value.

### Lexicon too

`--lexicon` on `load` / `native` switches [Lexicon](https://www.lexicondj.com) as well, for browsing and USB sync. Once: open Lexicon and turn on **Settings → Integrations → Local API**.

```bash
dj-track-analyzer tempo load --lexicon --dry-run
dj-track-analyzer tempo load --lexicon
dj-track-analyzer tempo native --lexicon
```

Per track it changes these Lexicon fields:

- **genre**
- **colour**: moved by the same shift; shades other than Lexicon's 7 main colours are left alone
- **comment**: "Hype NN" after your text
- **energy**: the hype at the view tempo, 1–10, replacing Lexicon's own

It also adds a "Genres @145 (Track Analyzer)" smartlist folder. Its smartlists match a whole genre entry, so "Trance" doesn't catch "Hard Trance". If Traktor already has the view, `load --lexicon` only switches Lexicon; `native --lexicon` switches both back, restoring a field only if it still holds the view's value.

While Lexicon has the view, **don't sync Lexicon → Traktor or import from Traktor into Lexicon**. Syncing to a USB is fine; sync again after `native`.

**New tracks in Traktor.** Lexicon's *Sync to Traktor* only sends Lexicon's tracks to Traktor; it never brings in tracks added in Traktor. For those, choose **Import → Traktor** in Lexicon. When Traktor has tracks Lexicon lacks (your mix recordings aside), the web page says so in a notice at the top.

**Backup.** Before every real `load --lexicon` / `native --lexicon`, Lexicon's library is copied to the data folder's `lexicon-backups/` (newest 10). Last resort only, since it also undoes everything else changed in Lexicon since: quit Lexicon, copy the backup over `~/Library/Application Support/lexicon/main.db`, delete `main.db-wal` and `main.db-shm`.

> **Tested:** a real `load --lexicon` on about 480 tracks, with every smartlist holding exactly the expected tracks. `native --lexicon` has so far only been tested against a stand-in API.

---

## 7. How the analysis works

### Genre in three steps

1. **Find the main section.** The track is measured in ~1-second steps; anything more than 6 dB quieter than its loud parts (intros, outros, beatless breakdowns) is set aside. `main_section_share` says how much counted (0.7 = 70%).
2. **Ask two models.** **EffNet** (trained on 2 million+ tracks) listens to the whole main section; **MAEST** (4 million) to the three loudest 30-second blocks, usually the drops. Their style scores are blended 60% MAEST / 40% EffNet. If MAEST can't run, `genre_basis` says why and EffNet is used alone.
3. **Translate to DJ names** with `dj_genres.json`.

### The DJ names

The models use Discogs' style names, and some DJ terms don't exist there: "Acid Trance" comes out as **Acid** and **Trance** both scoring high. `dj_genres.json` maps styles to DJ names, each with the styles it needs and a typical BPM range:

```json
"Acid Trance": {"needs": [["Acid", "Acid House"], ["Trance", "Hard Trance", "Psy-Trance", ...]], "bpm": [135, 160]}
```

- A genre scores as high as its weakest required group, so Acid Trance needs an acid style *and* a trance style.
- Outside the BPM range a genre is scored down gradually, not excluded. Traktor's BPM is used when it has one.
- The top 3 come back as `dj_genre`.

There are 45 DJ genres, from Deep House to Speedcore. Psytrance is split by tempo into Psytrance (135-150), Darkpsy (150-165) and Hi-Tech (165-200). **Ambient** has no tempo range, so a beatless track isn't pushed out by a BPM reading. Discogs' "Neo Trance" style counts towards Melodic House & Techno, not Trance: the models give it to modern melodic house. Left out on purpose: **Electro House** (the models give Discogs' 2010s "Electro House" to most modern melodic and peak-time house). Big Room, Future House, Afro House, Organic House, Melodic Techno, Future Bass and Hard Groove don't exist as Discogs styles; train them from examples instead (section 8).

> **The built-in genres don't know hyperpop.** The genre models learned a fixed list of Discogs styles, taken when they were trained, and Hyperpop isn't on it (Discogs has the style now, but the models never saw it). So none of the 45 DJ names is Hyperpop. The same goes for scenes close to it, like digicore and glitchcore. Trans and queer artists built hyperpop, and many trans listeners call it home, so the gap hits them hardest.
>
> It says nothing about the music. Out of the box, a hyperpop track gets spread over the nearest styles the models do know (usually Glitch, Bubblegum, Dance-pop, Synth-pop, Experimental or Trap) and may come out as IDM or a pop genre. You can teach it:
> - **One track at a time:** type **Hyperpop** as the genre in a track's **✎ Edit**. It's kept from then on, through rescans and in Traktor.
> - **Your whole collection:** learn your own genres (section 8) from a Hyperpop folder of 20–50 example tracks plus at least one other genre, then set **Genres used** to **Both**. Only tracks that clearly sound like hyperpop get it; the rest keep their built-in genre.

**To change the genres:** copy the app's `resources/dj_genres.json` into the [data folder](#where-your-data-is) (so updates don't overwrite it; in the Mac app it's under **Show Package Contents** → `Contents/Resources/resources/`), edit it, run `dj-track-analyzer styles` to list all 400 style names and check for typos, then `regenre`.

### Moods, instruments and vocals

Small extra models, all downloaded by `setup`:
- **Mood:** aggressive, happy, party, relaxed, sad, each 0–1 over the main section.
- **Instruments:** 40 classes (synthesizer, bass, piano, pad, strings, bell, drum machine, …). Trained on Jamendo music rather than club tracks, so compare tracks rather than reading the numbers literally.
- **Vocals:** a voice/instrumental model over the whole track, since vocals often sit in breakdowns. `vocal_share` is the share of the track with a voice.
- **Approachability:** one number for hard ↔ pretty (higher = easier, prettier); it matches the colour scale best of all single measures.

These feed the colour model and `colors explain`, and appear in `analyze` and the CSV.

---

## 8. Optional: learn your own genres

For genres the built-in ones don't have (Hyperpop, Afro House, Big Room, …) or your own way of splitting them. The pretrained models still do the heavy lifting; you teach a small layer on top.

Make a folder with one subfolder (or one `.m3u` / `.m3u8` playlist) per genre; the name becomes the genre. At least two genres. Finder aliases and Windows shortcuts aren't followed, so use copies or playlists.

```
~/Music/Genre Training/
├── Hyperpop/             20–50 tracks
├── Pop/
├── Afro House.m3u8       a playlist works too
└── Melodic House/
```

On the **Setup** tab, **Learn your own genres**, **Learn from** offers four places for the examples:

| Learn from | What you pick | Each genre is |
|---|---|---|
| **A folder** | The folder above (**Browse…**, or paste its path) | A subfolder or playlist file |
| **Genre tags in a folder** | A folder of tagged tracks (subfolders are searched too) | The genre in each file's own tags (ID3 etc.) |
| **Traktor playlists** | The playlists to learn, ticked from a list of all of Traktor's (in folders or not) | A ticked playlist, the genre named after it; a track in two of them is left out |
| **Traktor's Genre field** | The genres to learn, ticked from a list with track counts | The tracks with that Genre; tracks with several genres in the field are left out |

Then press **Learn your own genres**. Genres with a built-in name are marked in the Genre-field list: this app may have written them (section 3), so they'd teach it its own guesses back. While a tempo view is loaded, the Genre field holds the view's genres, so that choice waits until you switch back. In a terminal:

```bash
dj-track-analyzer train ~/Music/"Genre Training"
dj-track-analyzer train --by-tag ~/Music/"Tagged Examples"
dj-track-analyzer train --traktor-playlist Hyperpop --traktor-playlist "DJ / Afro House"
dj-track-analyzer train --traktor-genre Hyperpop --traktor-genre "Afro House"
```

**Only where it fits.** Besides your examples it learns what the rest of your scanned collection sounds like (copies of the examples left out), so it needs 30 scanned tracks first. A track gets one of your genres only when it sounds more like that genre than like the rest of your music; every other track keeps its built-in genre. You don't have to train every genre you play.

**Nothing changes until you switch it on.** Afterwards each track's panel shows *Your genre* next to the built-in one, and the Setup step shows how well it did. That's a cross-validated test on your own tracks:

- how many examples it recognised
- how many of your other tracks it would give one of your genres
- the mix-ups, like `Hyperpop → built-in genre: 3`

Then pick which genres are used:

| Genres used | What a track gets |
|---|---|
| **Starter** (until you pick another) | The built-in genres only |
| **Both** | Your genre where one clearly fits, the built-in genre everywhere else |
| **Mine only** | The closest of your genres on every track, also tracks that sound like none of them (best when your genres cover all your music) |

Picking **Both** or **Mine only** first lists every track that would change. **Switch to …** then puts those genres in the Tracks tab, mix suggestions and sets. They reach your files and Traktor the next time you write genres ([section 3](#3-genres-in-your-files-and-in-traktor)), with a Smartlist per genre. **Starter** goes back. Genres you set by hand always stay. Both and Mine only need 30 example tracks with at least 10 in each genre. From a terminal: `train --use starter|both|mine`.

Add examples to weak genres and learn again; analysis is cached, so only new tracks are processed. Pick clear, typical examples, keep genres balanced, and aim for 20 (usable) to 50+ (better) per genre.

---

## 9. All commands

| Command | What it does | Changes |
|---|---|---|
| `setup [--no-maest]` | Download or check the models | model files |
| `analyze <file> [--segments 60] [--json-only] [--out FILE]` | One track as JSON; mixes get a timeline (`--segments`: step in seconds) and a readable summary after the JSON, on stderr (`--json-only` leaves it out); `--out` saves the JSON in a file instead (replacing it) | nothing, or the `--out` file |
| `analyze <mix> --highlights [N] [--clip-length 40] [--clip-mood 0] [--offset 0:14]` | Suggest the N (default 2) best stretches of a mix for short clips: loud, starting where the music rises out of something quieter. Listed in time order, each with its rank (#1 best) and `energy` (how party / aggressive it sounds, 0-1); `--clip-mood 3` also favours energetic clips, worth up to 3 LU of loudness (default 0: loudness only; untested against clips you liked). With `--offset` (how far into the finished video the first track starts, read off the video), times are given in the video | nothing |
| `mixes [--logs DIR] [--json] [--peaks [--again] \| --transcode FORMATS] [--mix NAME] [--recording FILE] [--dry-run]` | What your saved mix analyses add up to: your sets start to end (hype and loudness per 5% of each set, stretched to the same length, and their mean), keys Traktor may have wrong (heard in your mixes = our key, not Traktor's), mood as played vs each track alone and in the tempo view, your sets' mood by fifth, and key changes between tracks. Also the Mixes tab's **All N mixes** button. `--peaks` instead measures the recordings' highest peaks and where they clip (distort), and their transcoded files' levels, also the page's **Fill in what's missing**. `--transcode flac,mp3 --mix NAME` makes files to upload of a mix's recording (-14 LUFS, peaks up to -1 dB, the silence at its ends cut off; options in [the reference](docs/commands/mixes.html)), also the page's **Transcode…**; `--recording FILE` instead of `--mix` takes a recording that isn't analysed yet, by its name in the Recordings folder or its path | nothing (`--peaks`: the saved analyses; `--transcode`: new files) |
| `clips <analysis.json> --video <final.mp4> [--pick 1 4] [--height 1440] [--bitrate 16M] [--out DIR] [--previews DIR] [--force]` | 720p previews of the clip suggestions in `/tmp/clip-previews/`; with `--pick`, the chosen clips (numbers or ranges like `20:30-21:10`) at full quality next to the video. Needs ffmpeg | new video files |
| `clips describe <analysis.json> CLIP… [--offset 0:14] [--at 2=41:20] [--recording FILE] [--save] [--json]` | Clips someone else cut from the finished video (or a folder of them): each found in the recording by its sound, with its video time, the track playing, LUFS, rise, energy, and its own genre, moods and BPM. `--at` places a clip whose sound isn't found. Needs ffmpeg | nothing (`--save`: the analysis' JSON) |
| `analyze <mix> --tracklist --chapters --offset 0:14` | YouTube chapter lines from the tracklist, timed for a video where the first track starts at `--offset` | nothing |
| `analyze <mix> --tracklist [history.nml] [--start HH:MM:SS]` | A recorded mix checked against Traktor's history file: each track's key heard vs Traktor's, the tempo it was played at, key lock, and the mix's genre with the psy-at-speed habit held back (see [Checking a recorded mix](#checking-a-recorded-mix)) | nothing |
| `analyze <mix> --tracklist [--no-standalone] [--no-solo-rework] [--standalone-separate] [--standalone-pairs-only] [--standalone-style blend|clean]` | Standalone pieces (long blends that work as their own track) and solo reworks, found by default with `--tracklist`; the options skip them, split tracks without a stem file with Demucs, measure only the two tracks of each change, or set how far down a track still counts as playing (12 dB, clean: 6 dB) | nothing |
| `scan` | Analyse a collection (section 2) | app database, CSV |
| `stats` | Summary of the scanned collection | nothing |
| `export [file]` | Write the CSV again | CSV |
| `tag` / `untag` | Genres (and BPM/key) into file tags / put the old tags back | **your files** |
| `names [--dry-run] [--undo]` | Your DJ app's artist and title into files whose tags have none (only empty fields; Traktor's entries marked up to date afterwards; an artist or title the DJ app cut short at a letter like ū is made whole there) | **your files**, collection.nml or master.db (backed up) |
| `traktor` | Genres, colours and genre Smartlists into Traktor | **Traktor** (undo: `traktor --undo`) |
| `regenre` | Genres again from saved scores after editing `dj_genres.json` | app database, CSV |
| `keys` | The key model's key for tracks scanned before it, compared with Essentia's and Traktor's (see [Keys of tracks scanned earlier](#keys-of-tracks-scanned-earlier)) | app database |
| `styles` | List the 400 Discogs styles, check `dj_genres.json` | nothing |
| `update [--check] [--dry-run] [--undo]` | Install the newest release (a clone: `git pull`), keeping the data folder; `--undo` goes back to the version before (also the Setup tab's update card) | **the app's own files** (backed up in the data folder's `app-backups/`) |
| `colors train\|review\|explain\|apply\|guessed\|switch` | Your colour scale (section 4) | `apply`, `review --apply`: **Traktor** |
| `hype` | Tracks by hype, with filters (section 5) | app database; `--traktor`: **Traktor** |
| `crates [--tempo 145] [--traktor] [--remove]` | Warm-up, peak and closing crates from colour and hype (section 5) | nothing; `--traktor`: **Traktor** (undo: `crates --remove`) |
| `set [--arc …] [--tracks 20] [--tempo 145] …` | Plan a set along an arc of colour and hype, with keys that mix (section 5) | nothing; `--traktor`: **Traktor** (undo: `set --remove NAME`) |
| `tempo scan\|report\|export\|nml\|refresh\|status\|load\|native` | The tempo view, 145 by default (section 6) | `load`, `native`: **Traktor** (and Lexicon) |
| `train <folder>` | Your own genres (section 8); or `--traktor-playlist PLAYLIST` / `--traktor-genre GENRE` (repeat) from Traktor; `--use starter\|both\|mine` = **Genres used** (`--use starter`: built-in genres only; `--use both`: yours where one fits, built-in elsewhere; `--use mine`: the nearest of yours on every track) | app files |
| `web [--host 127.0.0.1] [--port 8766] [--logs DIR] [--no-open] [--export FILE.html]` | Everything in a local web page, or a snapshot file to share (see [Browse it all in a web page](#browse-it-all-in-a-web-page)) | the hold list only |
| `cues train\|scan\|show\|switch [track] [--workers N] [--rescan] [--use MODE]` | Cue points and a mix loop per track, learned from the cues you set yourself (see [Browse it all in a web page](#browse-it-all-in-a-web-page)) | app database and model file |
| `cues apply [--dry-run]` | Write the cues and corrections you approved in the web page | **Traktor** (undo: `traktor --undo`) |
| `grids check\|show\|apply [track] [--workers N] [--rescan] [--dry-run]` | Check that Traktor's beat grids sit on the kicks; `apply` moves the grids you approved in the web page, with their cues (see [Browse it all in a web page](#browse-it-all-in-a-web-page)) | `check`: app cache; `apply`: **Traktor** (undo: `traktor --undo`) |
| `hold [--genre TEXT \| --colour TEXT] [--release]` | List, add or remove tracks whose genre / colour the writers leave alone | the hold list (app database) |
| `edit [TRACK] [--colour C] [--key K] [--genre G] [--hype N] [--bpm N] [--clear FIELD] [--no-traktor] [--dry-run]` | Set a track's values by hand, or list the tracks edited by hand; `--clear colour`, `--clear genre`, `--clear hype` or `--clear bpm` goes back to the analysis (the panel's ✎ Edit does the same) | collection.nml (colour, key, genre, Hype in Comment; backup) + app database |
| `sync [--dry-run] [--only STEPS] [--undo [--force]]` | Everything into the DJ app chosen on the Setup tab in one go: tracks, colours, genres, genre_picks, keys, hype, cues, grids, crates, samples, stems (see [Sync everything](#sync-everything-into-your-dj-app)) | **Traktor or Rekordbox** (undo: `sync --undo`) |
| `sync --copy [--dry-run] [--only STEPS] [--undo]` | The other DJ app's tracks, genres, colours, hot cues, grids, playlists and samples into the chosen one | **Traktor or Rekordbox** (undo: `sync --copy --undo`) |
| `gpu [--download scformer\|subroformer\|sw] [--use auto\|cpu\|gpu] [--check] [--clear-cache] [--own-model FILE] [--check-own] [--remove-own]` | Which device stems are made on (CoreML, WebGPU or the CPU) and why not the GPU; `--download` fetches a stems model after saying its size, the compiled copy CoreML keeps and its licence (Setup tab: **Stems on the GPU**, **Download SC-Former** / **Download SubRoformer**), `--use` saves the choice, `--check` (**Check now**) opens the stems models already downloaded, checks the GPU again (whatever was remembered: one that failed before is tried again) and times each, saying in words what it runs on and how fast, `--clear-cache` deletes the compiled CoreML models (Mac). `--download sw` fetches BS-RoFormer SW's checkpoint (699 MB) from its uploader's page on Hugging Face, pinned to one version and checked by its SHA-256, builds the model from it (700 MB) and deletes the download; the model comes with no licence (Setup tab: **Download SW…**; Best+ stems use it). `--own-model` builds it from your own `BS-Rofo-SW-Fixed.ckpt` instead (**Have the file already? Add it instead**). `--check-own` checks and times it the same way, which takes about 4 minutes the first time on a Mac, and `--remove-own` deletes it, but not your file | nothing; `--download`, `--own-model`, `--remove-own`: the models folder; `--use`: settings.json |
| `stems-cache [--make [FILE…] [--playlist NAME] [--all]] [--quality fast\|best\|best+\|traktor] [--overlap N] [--no-add-up] [--resume] [--forget] [--run-anyway] [--on-battery] [--dry-run] [--limit GB] [--folder PATH] [--clear]` | The stems cache: each track's stems made once and kept, losslessly (loop parts use them). `--make` makes them for files, a playlist or every scanned track, skipping tracks that have them; it says the time and disk first and refuses a batch bigger than the cache's limit or one that would leave the drive under 15 GB free. Quality: `fast` (SC-Former), `best` (SubRoformer), `best+` (BS-RoFormer SW); alone, `--quality` saves the default. `--make --quality traktor` lines up the stems Traktor already has (its own or NUO Stems') with each track instead: the player, loop parts and exports then read them where they are, nothing copied, no stems model needed. A track with several uses Best+, then Best, then Traktor's, then Fast. Before each track it waits while Traktor or Rekordbox is open (`--run-anyway` doesn't); on battery, a long batch needs `--on-battery`. Stopped, the rest waits for `--resume` (or `--forget`). `--limit` (default 50 GB: the least recently used tracks' stems go), `--folder` moves the cache, `--clear` empties it. With no option: what it holds (Setup tab: **Stems cache**; Tracks tab: **Make stems…**) | the stems cache (the data folder's `stems/`, or the folder chosen); `--limit`, `--folder`, `--quality`: settings.json |
| `stems-export [FILE…] [--playlist NAME] [--all] [--profile four\|full\|ableton\|dj-tools\|traktor] [--format FORMAT] [--bitrate KBPS] [--rate source\|44100] [--template TEXT] [--to FOLDER] [--quality fast\|best\|best+\|traktor] [--run-anyway] [--on-battery] [--dry-run] [--undo]` | Tracks' stems written as files. Profiles: `four` (drums, bass, music, vocals; FLAC 24-bit), `full` (every stem the model makes; FLAC 24-bit), `ableton` (every stem in a folder per track; 32-bit float WAV), `dj-tools` (instrumental, acapella, drums + bass, drumless; AIFF 24-bit), `traktor` (a Traktor stem file per track: the track and its four stems in one `.stem.mp4`, AAC 320, lined up to Traktor's time of the track, to take to another computer or app; `--format stem`, its only format, and the track's own rate; the sync leaves it out, as it would be the track twice in Traktor: `stems --make` gives the track itself stems). `--format`: `wav16`, `wav24`, `wav32f`, `aiff16`, `aiff24`, `flac16`, `flac24`, `alac16`, `alac24`, or the lossy `aac`, `mp3`, `opus` (with `--bitrate`), which add up to the track only approximately. `--rate source` keeps each track's rate. Names: `--template` (default `{artist} - {title} - {bpm} - {camelot} - {stem}`; also `{key}`, `{profile}`; empty parts are left out). Each file is tagged with the track's artist, title, genre, BPM, key and cover. Into the exports folder (Setup tab; default `Music/Track Analyzer Stems`), a subfolder per profile, or `--to`. A file there already is replaced only if the app wrote it, else the track is skipped. Stems not in the cache are made first (as `stems-cache --make`). `--quality traktor`: the stem files Traktor already has (its own or NUO Stems'), found by the track's AUDIO_ID (else by artist, title and length) and lined up with the track by its sound; nothing is made, a track without one is skipped, and they add up to the track only approximately (AAC). `--undo` deletes the last export's files that haven't changed since, and the folders it made (Tracks tab: **Export stems…**) | files in the exports folder; `stems-exports.json` (the runs, for undo; the DJ tools, for the sync's `stems` step) |
| `install rubberband` / `install webgpu` | Windows: Rubber Band's own build; Linux and Windows: `webgpu`, the GPU plugin for stems | the data folder's `tools/` or `plugins/` |
| `stems [--fix \| --trash \| --undo [--force]] [--only IDS] [--dry-run]` | Check Traktor's generated stems; `--fix` relinks the ones Traktor lost (renames them, sets the stems flag), `--trash` sends left-over ones to the Trash (see [Stems Traktor lost track of](#stems-traktor-lost-track-of)) | check: nothing; `--fix`: **Traktor** and stem file names (undo: `stems --undo`); `--trash`: stem files |
| `stems --make [FILE…] [--playlist NAME] [--quality fast\|best\|best+] [--replace-traktors] [--replace-flagged] [--limit N] [--run-anyway] [--on-battery] [--dry-run]`, `stems --keep`, `stems --sound [FILE…]` | Stem files made here, where Traktor looks for each track's stems, for tracks without one (`--replace-traktors`: Traktor's own too; `--replace-flagged`: the ones `--sound` found off or not matching, NUO Stems' too; the originals kept in `Stems backup` until `--keep`); `--sound` lists the stem files off the track's time or not matching it (see [Stems made for Traktor](#stems-made-for-traktor), [How Traktor's stems sound](#how-traktors-stems-sound)) | `--make`: **Traktor** (the stems flags) and its stems folder (undo: `stems --undo`); `--keep`: deletes the originals kept; `--sound`: nothing (`traktor-stems.json`: the line-ups) |

## Settings

Environment variables, set in your shell:

| Variable | Default | Meaning |
|---|---|---|
| `TRACK_ANALYZER_HOME` | the [data folder](#where-your-data-is) (a clone: its `data/`) | Where models, caches, the database, your trained models and logs live |
| `TRACK_ANALYZER_TENSORFLOW` | the download in the data folder's `models/` | A TensorFlow 2.15 library of your own to run the models with (`libtensorflow.so.2`, `tensorflow.dll`, or the Mac package's `libtensorflow_cc.2.dylib`) |
| `TRACK_ANALYZER_BPM_MIN` / `_MAX` | `85` / `220` | Window detected BPMs are folded into. Raise `_MAX` for speedcore |
| `TRACK_ANALYZER_MIX_THRESHOLD` | `720` | Seconds above which a file counts as a DJ mix |
| `TRACK_ANALYZER_DEVICE` | the Setup tab's choice, else `auto` | Where stems are made: `auto`, `cpu`, `gpu`, `coreml` or `webgpu`; wins over **Stems on the GPU** while set |
| `TRACK_ANALYZER_MAEST` | `1` | `0` skips MAEST (faster, slightly less accurate genres) |
| `TRACK_ANALYZER_MAEST_BLOCKS` | `3` | How many of the loudest 30-second blocks MAEST hears |
| `TRACK_ANALYZER_MAIN_SECTION_DB` | `6` | How much quieter than the loud parts a stretch may be and still count toward genre |

## Project layout

```text
puppi3s-track-analyzer/
├── README.md               this reference
├── Start Puppi3's Track Analyzer.command / .bat   the launchers
├── bin/<system>/           the release zip's dj-track-analyzer program, with FFmpeg's libraries (not in git)
├── resources/              what the program reads: the page (web/), dj_genres.json (Discogs styles → DJ genre
│                           rules), the starter colour and cue models and the key model's weights (starter/)
├── crates/                 the code, in Rust (a Cargo workspace)
│   ├── app/                the `dj-track-analyzer` command and the web page's server
│   ├── library/            Traktor's collection.nml, Rekordbox, Lexicon, scans, sets, mixes
│   ├── audio/              decoding audio with FFmpeg
│   ├── nets/               the models on TensorFlow
│   ├── analysis/, features/  the analysis of one track: genres, key, energy, hype
│   ├── ml/                 colour, cue and genre models
│   ├── tags/               reading and writing tags
│   ├── store/              the analysis cache
│   └── demucs/             what plays in a loop idea
├── dsp/                    Essentia's signal processing ported to Rust (dsp/NOTICE.md)
├── docs/
│   ├── GUIDE.html          day-to-day guide, web page first (published on GitHub Pages)
│   ├── commands/           the command reference, a page per area
│   ├── IDEAS.md            features, ideas, what was tried
│   └── img/                the README's and the guide's screenshots
├── scripts/                app-build.sh (the build), readme_shots.py (the screenshots, names made up)
├── data/                   a clone's models, caches, database and trained models (not in git; elsewhere the data folder)
├── logs/                   a clone's saved command output (`… 2>&1 | tee logs/scan.txt`), not in git
└── .claude/                Claude Code skills for this project
```

`pyproject.toml` and `src/dj_track_analyzer/cli.py` are only there for 1.x's launcher after an update to 2.0: they start the program.

## Good to know

- **Accuracy.** BPM and key are measured from the audio, as whole BPMs and one key per track. The BPM is Essentia's, then moved by up to 2.6 to the tempo that fits the beat of the whole track best: on a test collection of 509 tracks, 506 got the BPM Traktor has, against 449 with Essentia's alone. A track where no tempo stands out keeps Essentia's, and a mix's segments always have it. The Setup tab's **BPM measured** (at **Your music, scanned**) switches to Essentia's at once; after switching back, scan again. Traktor's BPM wins where it has one. The key comes from a small neural network, [MusicalKeyCNN](https://github.com/a1ex90/MusicalKeyCNN). It agreed with Traktor's key on 75% of a test collection of about 470 tracks, against 58% for Essentia's key-finder (which mixed up major and minor of the same root on 19%). Neither is ground truth, and Traktor's key wins where it has one. Genres and colours are model predictions: read the scores as confidence.
- **Surround (5.1) files** are mixed down to stereo with FFmpeg's standard downmix.
- **Licences.** This project and Essentia are AGPL.
  - The models it downloads (EffNet, MAEST and the heads on top of them) are by the Music Technology Group of Universitat Pompeu Fabra, from [Essentia's models](https://essentia.upf.edu/models/) (Setup downloads an unchanged copy from [this repo's `models-essentia-1` release](https://github.com/puppi3-music/puppi3s-track-analyzer/releases/tag/models-essentia-1) first), under [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/): non-commercial use only (MTG licenses them for other uses). Personal use is fine.
  - `dsp/` re-implements parts of Essentia (AGPL), FFTW (GPL) and libsamplerate (BSD) so that it gives their results. Each is credited, with its licence, in [`dsp/NOTICE.md`](dsp/NOTICE.md).
  - The key model (`crates/features`' KeyNet and its weights `resources/starter/keynet.npz`) is from [MusicalKeyCNN](https://github.com/a1ex90/MusicalKeyCNN), Copyright (c) 2025 Alexander Sommer, MIT License (full text in [`resources/starter/keynet.LICENSE`](resources/starter/keynet.LICENSE)). It's taken via the fork [MusicalKeyCNN-CKA](https://github.com/a1ex90/MusicalKeyCNN); its design is KeyNet by Korzeniowski & Widmer (ISMIR 2018).
  - Demucs' code is MIT, © Meta Platforms, but its weights have no clear licence (see [THIRD-PARTY.md](THIRD-PARTY.md)); ONNX Runtime, which runs it, is MIT, © Microsoft. TensorFlow is Apache-2.0, © Google; FFmpeg is LGPL-3.0 or later, and the x264 and x265 it's built with are GPL-2.0 or later, used as GPL-3.0.

  Every third-party project, package and licence is listed in [`THIRD-PARTY.md`](THIRD-PARTY.md).
- **Uninstall.** Remove the app as its [Install](#1-install-one-time) section says (the zip: delete its folder). Your scans and training stay in the [data folder](#where-your-data-is): delete it too to remove everything.
