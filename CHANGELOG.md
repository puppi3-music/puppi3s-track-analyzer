# Changelog

Each release on GitHub (tags `v…`) takes its notes from its section here. The `dsp-v…` releases are the Rust
module's builds, which installs download by themselves.

## Unreleased

**Stems.** Split your tracks into stems once, keep them, hear them in a track's player, and export them for Ableton
or any DJ app. Everything new is optional, and nothing is downloaded until you ask.

- **Stems models, on the GPU where it gives the same stems.** On the Setup tab, **Stems on the GPU** downloads
  SC-Former (Fast, 50 MB) and SubRoformer (Best, 234 MB), each checked against its SHA-256. **Download SW…** fetches
  BS-RoFormer SW (699 MB, from its uploader's page; it comes with no licence) and makes Best+ (6 stems: guitar and
  piano too) from it; **Have the file already? Add it instead** does the same from a copy you have. Stems are made on
  CoreML on a Mac and WebGPU on Linux and Windows, and on the CPU wherever the GPU's stems don't match the CPU's; the
  step says which and why (`dj-track-analyzer gpu`). **Check now** says in plain words whether each model runs on the
  GPU (and why not), and how long it takes here; the step then
  shows that speed next to each model, and a GPU that isn't used ends the check with a warning.
- **Loop ideas:** once downloaded, SC-Former separates each loop idea instead of Demucs, or the track's cached stems are
  used when it has them.
- **A stems cache.** **Make stems…** (Tracks tab) or **Make for all scanned tracks…** (Setup tab, **Stems cache**) splits
  each track once and keeps the stems losslessly: they add up to the track exactly. The dialog says the time and disk
  first. A batch waits while your DJ app is open, asks first on battery, and can be stopped and resumed. The cache keeps
  up to 50 GB, in a folder you can move (`stems-cache`). **Traktor's** in the dialog uses the stems Traktor already
  has (its own, or NUO Stems') instead: lined up with each track and read where they are, nothing copied; opening a
  track in its panel lines up its own the first time, by itself (a second or two). A track
  with several kinds of stems uses Best+, then Best, then Traktor's, then Fast.
- **Stems in the track's player:** the four stems your DJ app plays (in Traktor, the track's stem file, or the stems
  Make stems for Traktor is about to write): mute a stem or hear it alone, in loops too, at the track's own tempo or a
  tempo view's (stretched with key lock as they play, a few seconds to start). A line says who made them and when
  (this app's quality and model; for Traktor's, NUO Stems with its version, or Traktor). **Make stems for Traktor…**
  when Traktor has none, **Better stems…** in place of Traktor's own; the player says why a track has none, or when
  Traktor has lost its link to the stem file. With Rekordbox (it makes its stems live on the deck), none.
- **Export stems…** writes each track's stems as files: four stems, every stem, a folder per track for Ableton Live, or
  DJ tools (an instrumental, an acapella, drums + bass and a drumless version). FLAC, WAV or AIFF add up to the track
  exactly; ALAC, AAC, MP3 and Opus are there on the Full page. The files are named and tagged with the track's BPM and
  key, and go in `Music/Track Analyzer Stems`. **Undo last export** deletes them again, and a file the app didn't write
  is never replaced (`stems-export`). Stems Traktor already has (its own, or NUO Stems') can be exported too:
  **Traktor's** in the dialog, lined up with each track, no stems model needed (`--quality traktor`).
- With no stems model downloaded yet, **Make stems…** and **Export stems…** say so and take you to the Download
  buttons on the Setup tab.
- **DJ tools into your DJ app:** Sync everything has a new **Stems** step. It adds the DJ tools to Traktor or Rekordbox
  in a "Track Analyzer stems" playlist, with their track's BPM and key, and in Traktor its beat grid, locked. As with
  every sync, there's a preview, a backup and one undo.
- **Stems Traktor lost track of:** on the Upkeep tab, **Stem links in Traktor → Check and repair…** links Traktor 4's
  generated stems back to their tracks after it lost them, with a preview, a backup and an undo (`stems --fix`).
- **Better stems for Traktor:** the same dialog's **Make stems for Traktor** writes stems made here where Traktor 4
  looks for each track's own, so a stem deck plays them as if Traktor had made them: for tracks with none, and when you
  tick it, in place of Traktor's own (in a blind test on a test collection, BS-RoFormer SW's scored 4.1 of 5,
  Traktor's own 1.9, NUO Stems' the same as ours). NUO Stems' files are never replaced, and tracks in Traktor's samples and recordings folders get none. Traktor can stay open while the
  stems are made; the files go in once it's closed. A replaced original waits in `Stems backup` until **Keep the new
  stems**, and one undo takes a run back (`stems --make`, `--undo`, `--keep`). Not tried on Windows yet 🧪.
- **Traktor stem files:** Export stems has a **Traktor stem file** profile: the track and its four stems in one
  `.stem.mp4` (AAC 320), lined up to Traktor's time of the track, to take to another computer or app. The sync leaves it out (the
  track would be in Traktor twice): **Make stems for Traktor** gives the track itself stems.
- **How Traktor's stems sound:** **How they sound** in the Stem links dialog plays each track's stem file against the
  track and lists the ones off its time or made from another version of it, judged by the sound, not file dates
  (`stems --sound`).
- **Stem files checked by themselves:** each new or changed stem file is measured against its track in the background
  (when the page opens, and after a scan, a sync or a stems job; only while Traktor is closed and no job runs). One that
  doesn't line up shows in a notice under the tabs, in the track's player and in Upkeep's **Stems** section, with
  **Fix…**: remake NUO Stems' in NUO Stems, or put ours in its place (Traktor's own and ours too), the file there kept
  in "Stems backup" with one undo (`stems --make --replace-flagged`). Upkeep's **check new stem files by themselves**
  turns it off.
- Fixed: the beat grid check called a stem file Traktor made itself 48 ms off its track when it lines up.
- A scan leaves out the folders exported stems go in.
- Downloads on the Setup tab show a moving bar with the time left (the bar stood still and showed curl's raw output).
- `mixes --transcode` takes a recording that isn't analysed yet: `--recording` and its name in Traktor's Recordings folder,
  or its path. Once it's analysed, the files show with the mix.
- Fixed: a loop at the very start of an MP3 (within its first 50 ms) was cut up to 51 ms late, in the player and in a
  saved loop. It starts where your DJ app starts it now.
- On the Upkeep tab, **Fix and tidy** has a **Stems** section: **Stem links in Traktor**, with its undo and **Keep the
  new stems** in its heading. **Sync everything** covers the DJ tools too.
- Fixed: with a tempo view loaded, **Colour new and uncoloured tracks** (`colors apply`) refused only after scanning for
  new and changed files, which can take minutes. It says so at once.

## 2.0.1 (2026-12-21)

- Fixed: a mix Traktor recorded somewhere other than its Recordings folder (it does that when the folder's drive isn't
  connected) was scanned as a track. A scan now also leaves out every file Traktor lists under its Recordings and Loops,
  wherever it is, and removes the results it saved for them before. Upkeep's counts and the Lexicon check leave them
  out too. `scan --include-recordings` still scans them.
- Fixed: Rekordbox's own files were left out only in its Sampler folder, and only from Rekordbox's list. Now both apps'
  recordings and samples are left out whichever app you chose: Rekordbox's recordings folder, sampler and drum-capture
  folders as its Preferences set them (else `~/Music/rekordbox/Recording` and `Sampler`) and its demo tracks, from the
  scan, Upkeep's counts, colours apply and the Lexicon check. Copying between the apps leaves out both apps' recordings
  (Traktor's Recordings list too) and sends Traktor's Loops list and Rekordbox's drum captures to the samples step;
  demo tracks aren't copied.
- Fixed: in the look menu, choosing "High contrast" made its name wrap and its row grow taller.

## 2.0.0 (2026-12-20)

**2.0 is the analyzer rewritten as one program, with a new page.** The same results, commands and writes to Traktor
and Rekordbox, in half the time, with nothing else to install. Copies on 1.x are offered it on the Setup tab's update card.

- **On an Intel Mac, stay on 1.5: don't press Update now…** 2.0 needs a Mac with Apple silicon (M1 or later).
- **On Linux, 2.0 needs glibc 2.38 or newer**: Ubuntu 24.04, Debian 13, Fedora 39 and later (1.5 ran from Ubuntu 20.04
  and Debian 10). On an older system, stay on 1.5 too: 2.0 won't start there.
- **Updating from 1.x:** the update card installs 2.0 like any release. Your scans and settings stay, your library isn't
  analysed again, and colour, cue and genre models trained in 1.x are converted (the old files are kept for going back).
  The card then offers **Download the new analysis models** (with TensorFlow) and, if you use tempo views, **Scan your
  tempo views again** (about half an hour each per 500 tracks). Your next scan also fits the BPMs of the tracks you have
  (below), in about a minute per 500. The update also deletes the files of 1.x that 2.0 doesn't use (its Python tests and
  lock files); `data/` and `logs/` stay.
- **Going back to 1.x** is by hand: README's "Back to 1.x" says how. Anything 2.0 wrote to Traktor, Rekordbox or your
  files stays; undo it on the Upkeep tab first if you don't want it.

**A new page**
- **Simple or Full.** Simple shows the everyday path and folds the rest away; Full shows everything, as before. New
  installs start on Simple, a library from 1.x on Full, and **View** (top right) switches. Nothing is removed.
- **An Upkeep tab** (before Setup) holds everything that writes into your DJ app or your files. **Sync everything**
  shows when it last wrote and what's waiting; each part also runs on its own (Genres, Colours, Hype, from the other app).
  **Fix and tidy** has the backups, every undo and what takes a write back, and **Recent changes** what was written. A dot
  and a count on the tab show when scanned tracks aren't in your DJ app yet, or old backups wait for your choice. Setup is
  for getting started.
- **Themes:** **View → Theme** picks one of 8 looks (Midnight, Graphite, Puppi3, Studio, Goth Girl, Goth Baddie,
  Bubblegum, High contrast), each light and dark.
- **Previews that say exactly what changes**: a table with a row per track, its cover, and each field's old and new value
  (colour, genre, hype, cues, beat grid, tags), then the playlists. Every change is listed, not the first few.
- **Changes waiting to be written** are counted in a bar at the bottom of every tab, with **Review & write…** for a
  preview first. It writes colours, cues, grid fixes, keys and accepted genres together, with one undo. Undo is on the
  message that follows, and later under **Recent changes** on the Upkeep tab.
- **Find anything: ⌘K** (Ctrl+K on Windows and Linux). Tracks, tabs, saved views, actions and your mixes: a mix by its
  date, its name or a track you played in it.
- **Filters you can type** in the Tracks search: `bpm:124-128 key:8A~ colour:red`. Each one becomes a chip. **Save view**
  keeps the filters and sort under a name. The menus list only choices that have tracks with your other filters,
  and how many.
- **A Camelot wheel** on Overview in place of the key list: point at a key to see its name and what mixes with it. A solid
  outline mixes smoothly, a dashed one is a bigger change. Click it to keep it there, then click an outlined key for its
  tracks, or **Show all**. A track's **Mixes well with** has one too: click an outlined key to list just that key. It says
  when the key it goes by is unsure.
- **Keys your way**: **View → Keys** shows them as Camelot (8A), Open Key (1m) or musical notation (Am) on the whole page.
  Where you type a key, any of the three works.
- **Overview** says what stands out in your library, each line linking to those tracks, and its number tiles have small
  charts. Picking a tempo on the Tempo view tab shows it on Overview, Tracks and Hype too, as **View → This page shows**
  does; when that tempo view has been deleted, the page goes back to **Own BPM**.
- **Cover art** on the track lists and the track panel (**View** hides it).
- **What to do next**: until your first sync, a strip under the header names the next step and about how long it takes.
- **New tracks**: when your DJ app has tracks that aren't scanned yet, a notice names them, with **Scan now**. Then
  **Review them** lists the ones with no colour in your DJ app yet, to accept the suggested colours of all or some. The
  notice about tracks missing from Lexicon waits until they're scanned.
- **Several tracks at once**: tick them to set their colour, accept each one's suggested colour and cues, hold them or
  analyse them again. ⌘-click (Ctrl-click on Windows and Linux) ticks a row, Shift-click every row from the last one clicked.
- **The track panel docks** beside the list on a wide window (**Dock**), and ‹ › go to the track before or after.
  **Reanalyse** in it, beside when it was last analysed, says what changed.
- **Corrections** in a track's panel, under the waveform: everything the track needs you to decide (key, beat grid, colour,
  cues) in one box, shown only when there is something. The line over the Tracks list counts them all and links to each
  kind, and ⌘K finds them (type `todo`).
- **Beat grid check** is part of the track's player, under its waveform: **Check it closely** zooms in on the grid lines, and
  **click on the beat** plays a click along with any track.
- **A tab's yellow dot** is always explained on that tab, beside the same dot. When it's only something new to learn from your colours or cues,
  **Not now** clears it.
- **Jobs** say how much time is left.
- **On a phone**: a tab bar at the bottom, tracks as cards and a full-screen track panel.
- **Keyboard**: `?` lists the keys, and much more of the page works without a mouse. Small text has more contrast.
- **Bigger libraries**: with 5,000 tracks, the Tracks tab opens in half a second (on an M1 Pro), and the search keeps up as
  you type.
- **A new guide**: it opens on what you want to do ("I bought new tracks", "Fix my beat grids", "Plan a set") and goes
  step by step, with pictures. **What's on each tab** explains every tab, and the command line has its own page. It
  comes with the app, offline too: **Guide** at the foot of the page or under **View**.

**Better BPMs**
- A track's BPM is now fitted to the beat of the whole track. On a test collection of 509 tracks, 506 get the BPM
  Traktor has, against 449 before. The rest were often 1 or 2 off.
- Tracks scanned before are fitted once, by your next scan. Where Traktor or Rekordbox has a BPM, that one is still used.
  Otherwise a track whose BPM changes gets its genres worked out again, and your tempo views redo it on their next scan.
- **BPM measured** on the Setup tab switches back to the old way.

**New**
- **Check a key by ear**: where Traktor or Rekordbox and the analyzer heard different keys, a track's panel plays a soft chord
  in each over eight looped bars. Press **Traktor's is right**, **Use ours** or **Neither: use …**; a key you change goes into
  Traktor with the next **Review & write…** (`sync --only keys`). Rekordbox keeps its own, and yours is used here.
- **Accept suggestions → Genres** on the Tracks tab: the ticked tracks' genres, as the table shows them, go into
  Traktor or Rekordbox with the next **Review & write…** (your files' tags stay as they are).
- **Tracks dropping out of a tempo view's genre Smartlists**: Traktor reads a file's tags again when a deck loads it if
  the file's modified time changed since, and a sync tool such as Syncthing can touch files that way without changing them.
  A line under the header then says how many tracks that affects and names them, with **Fix…** (Traktor closed, a preview
  first): it notes the files' current times again and, with a tempo view loaded, gives back the view's values Traktor had
  read away. A file whose title, artist, album or comment changed is left alone (`traktor --restamp`, undo `traktor --undo`).
- **Straight from one tempo view to another** in Traktor: **Switch Traktor to 165 BPM…** on the Tempo view tab, with a
  preview and an undo back to the view before (`tempo load --switch`, `tempo load --previous`). When the page shows another tempo than your DJ app has, the line under
  the header offers the button that matches them.
- **Lexicon and tempo views**: the Tempo view step has **Load into Traktor and Lexicon…**, or **Load into Lexicon too…**
  when Traktor already has the view, and **Switch Traktor and Lexicon back…** (or **Switch Lexicon back…**).
- **Sets and crates with a tempo view loaded**: both apps take them now. A sync then writes the view's own crates and
  skips the rest, saying why.
- **A scan checks beat grids too**: once you've checked your grids before, the tracks a scan analysed get theirs checked
  and are listened to for cue points. Fixes still wait for your approval. Untick **Check beat grids too** beside Setup's
  scan, or use `scan --no-grid-check`, to skip it.
- **Old Traktor backups**: every write to Traktor leaves a backup in Traktor's folder, and they piled up (124 of them,
  306 MB, on a test collection). Once there are more than 10 of a kind, the Upkeep tab offers **Tidy up…**: choose how
  many to keep and see what goes. From then on every write keeps that many. Nothing is deleted before you choose, and undo keeps working.
- **Mixes** in the list show their hype and colours as a strip; tick two to compare them: what differs, their numbers and
  both tracklists, with the tracks in both marked. On Simple, a mix's genres and styles are described in words. A mix
  analysed without a tracklist says why under its strip. Picking, sorting or comparing keeps the list where it is.
- **Peak level of a mix**: its true peak, how much to turn it down before uploading, how much of it is at the limit, and
  where the recording clips (distorts). **Fill in what's missing** measures the mixes you've already analysed, the one
  you're on or all of them (`mixes --peaks`). **In numbers** on a mix sums it up.
- **Transcode a mix**: makes a WAV, FLAC or MP3 to upload, at -14 LUFS and without the silence at its ends (or as you set it;
  `mixes --transcode`). A mix shows the file's loudness and peak beside the recording's and says when it's ready to upload.
  A FLAC or MP3 you made elsewhere counts too.
- **Write hype scores** into your DJ app's Comment from the Upkeep tab too, once your tracks have them.
- **Damaged files**: when part of a file can't be read, the scan, the track's panel and the spreadsheet say how much is missing.
  Tracks you already have get the note when they're analysed again.
- **Scan folder** names the scanned files your DJ app doesn't have yet: they're left out of writes until you add them there.

**In a terminal**
- On Simple, `dj-track-analyzer` lists the six everyday commands. `help --all` lists them all, and they all still run.
- `analyze --chapters`: the JSON also gets `soundcloud`, the same chapter lines counted from the audio's start (no
  `--offset`), for an audio upload of the mix.
- The zip's launchers (`.command` and `.bat`) take `web`'s options: `--no-open` keeps the browser closed, `--port 8800`
  picks another port.

**One program, nothing to install**
- The analyzer is rewritten in Rust: one program, `dj-track-analyzer`, with the same results, commands and web page.
  No Python, uv or `.venv` any more: the zip holds the program for your system (in `bin/`) with the audio decoder
  (FFmpeg 8.1) beside it, and the launcher just starts it. Commands are `dj-track-analyzer …` instead of
  `uv run dj-track-analyzer …` (README's "Running a command" shows how to put it on your PATH).
- The Setup tab's **Download** fetches TensorFlow 2.15 along with the models (79–209 MB depending on the system),
  from Google's own builds. Demucs, which tells vocals and synths in loop ideas, is built in: no `stems` extra, its
  model (174 MB) comes the first time a track's loop ideas open.
- A clone needs Rust to build the program (`sh scripts/app-build.sh`; README's "Build from source").

**Installers**
- Each release now has an installer for each system next to the zip: a Mac app in a `.dmg`, a Windows
  `…-setup.exe` (for your user only, no admin prompt, with a Start-menu entry) and a Linux `.deb` for apt. They run
  with no window: the page opens in your browser, and **Quit the analyzer** at the bottom of the Setup tab stops it.
  The zip stays as the portable download that runs from any folder.
- They aren't signed with a paid certificate, so the first start asks once. Mac: press **Done**, then
  **System Settings → Privacy & Security → Open Anyway**. Windows: **More info → Run anyway**.
- Updates: the Mac app and the Windows setup update from the Setup tab's card as the zip does, with **Go back to …**.
  The `.deb` card links the new `.deb` with its `sudo apt install ./….deb` line to type. On Windows, `update` run in a
  terminal installs the next time the app starts.
- Your scans, models, training, settings and logs now live in one data folder for your user, outside the app
  (`~/Library/Application Support/Puppi3's Track Analyzer`, `%LOCALAPPDATA%\Puppi3's Track Analyzer`,
  `~/.local/share/puppi3s-track-analyzer`), shown at the bottom of the Setup tab. A zip's `data/` and `logs/` move
  there on the first start. Uninstalling leaves it.

**Faster** (docs/SPEED.md, measured on a test collection of about 490 tracks against 1.5.0, same results on every
track)
- Everything from the first scan to a mix's tracklist in half the time: 1 h 29 min → 44 min.
- Cue suggestions 17× faster (26 min → 1.5 min), keys 5×, a recorded mix with its tracklist 4.7×, the colour scale
  2.5×, the beat-grid check 1.6×, the first scan 1.2×.

**Easier to use**
- Track panel: with several tempo views, the player in the normal library offers 145 BPM rather than the slowest view.
- Track panel: new cues and loops are one list, a line each, in the order they play. Loop ideas are numbered that way too
  (L1 is the first in the track), with the one most like your own loops marked. Suggestions on cues you already have take
  one line, and your loops' numbers are orange on the pads and the waveform.
- Track panel: the playing needle moves smoothly, and the view follows it in the beat grid's close look too. A grid you
  marked as right says so, with **Take back**.
- With the track panel docked, the list keeps its place in a wide window and doesn't run under the panel.
- The Tempo view step on Setup names the BPM it scans, and notes about missing tracks lead to its button.
- The footer stays at the bottom of the window, and Tracks and the Overview don't scroll by a stray bit.
- Error messages on the page name the button to press, not a terminal command.

**Fixed: undo**
- Undo only takes back the write it names, never a later one or a tempo view's. With many writes in one second it could
  pick the wrong one, and `sync --undo` after writing crates put back the wrong backup and stopped.
- Undoing a write brings back the cues and grid fixes you had approved for it, ready to write again.
- Rekordbox: after a write that failed, undo refused to work. Undoing cues on the page restored Traktor's collection with
  Rekordbox chosen.

**Fixed: writing to Traktor and Rekordbox**
- Rekordbox: with a tempo view loaded, a sync, cues or colours could be written over it, and the view's colours were read
  back as yours. Those now wait until you switch back.
- Rekordbox: replacing the genre playlists failed on some Rekordbox 7 libraries, a cue with no time stopped the whole cue
  write, two entries for one file lost the first one's cues, and cues, genres and playlist entries you had deleted were
  still read. Two samples with the same file name now both reach the sampler.
- Windows: copying between Traktor and Rekordbox (`sync --copy`) left out every genre and colour, made Rekordbox's
  playlists empty and skipped its cues, and a set from a Rekordbox playlist found no tracks.
- Copying between them: playlists deleted or renamed in one app now go from the other's copy too, and your own playlists
  called "From …" are copied. With Rekordbox chosen, `--nml` is the Traktor collection again.
- A sync with nothing new writes nothing and makes no backup, and playlists keep their place in their folder. A sync said
  "already in" when it couldn't find the library.
- Genre Smartlists still in use stay, and the preview names the ones that go.
- Traktor: a playlist with ">" in its name was added a second time, and lost a track you had moved.
- `set` and `crates --playlist` read Traktor's playlists with Rekordbox chosen.

**Fixed: scanning and analysis**
- A file with a new date or new tags was analysed again when scanned, though it sounded the same. A scan now compares the
  sound, in a fraction of a second, and analyses only a file whose sound changed. The first scan on 2.0 saves each track's
  audio fingerprint for this.
- A track whose BPM changed in your DJ app keeps its genres in step, and a scan fills in keys that were missing.
- A file you replaced with another recording kept some of the old one's scores.
- A track whose MAEST scores were saved couldn't be analysed again while the MAEST model was missing or failed to load:
  its genre now uses EffNet alone until MAEST is back.
- Colours and your own genres were cleared for files on a drive that wasn't plugged in.
- Tempo views: stretched tracks were analysed quieter than they are, and colours were pulled to the middle of the scale
  (**Scan your tempo views again**, above, fixes it). Until then a view keeps its old colours, or shows none once you
  retrain your colour scale. If a view is loaded, switch back and load it again after its scan, and make any "@145" crate
  playlists again: both keep the old results until you do. A tempo view's scan could bring back the old tempo's analysis.
- Colours, **Where in a set**: plays were placed in the order Traktor lists tracks, not the order you played them.
- Loop ideas could name different instruments for the same loop each time.
- A tracklist failed when only one track was heard, or on one odd entry in Traktor's History.
- A data folder with `#` or `?` in its path read as an empty library.
- A model download that stalled hung the models step for good, and one cut short was kept as if complete. A stalled one
  now tries again, and every file is checked. The models come from a copy on GitHub first, a site that can't be reached
  is tried once, and Setup says when curl is missing.
- On a computer with less memory, a scan starts only as many analysis workers as fit (one per 4 GB), where too many
  could run out of memory and lose a track.
- A scan that failed part-way analysed every track left before saying so. A job cut off when the analyzer restarted
  showed as running for good.
- Transcoding a mix: a 16-bit recording gives 16-bit WAV and FLAC files. The FLAC used to come out bigger than the recording.

**Removed**
- Intel Macs: 2.0 needs a Mac with Apple silicon (M1 or later). On an Intel Mac, stay on 1.5: don't press **Update now…**.
- Linux older than glibc 2.38 (Ubuntu 22.04, Debian 12 and older): stay on 1.5 there too.
- The MCP server for local LLMs (`serve`). Running the app with no command now prints the help.
- The Docker image for running the app (compose's `app` service and `data-docker/`): use the launcher or the `.deb` on
  Linux. An old `data-docker/` folder is left alone; its database and models can be moved to the data folder. The Docker
  test environment (`docker compose run --rm test`) stays.
- `python -m dj_track_analyzer` and the `stems`, `check` and `test` extras: there's no Python package any more.

**Licences**
- Demucs' code is MIT, but its weights have no clear licence: its author says he can't grant one because of the music
  they were trained on. `THIRD-PARTY.md` says so.

## 1.5.0 (2026-12-01)

**Added**
- Tracks tab: a file without artist or title tags (say, imported while Traktor's tag writing is off) shows your DJ
  app's name for it, marked as such, instead of its file name. **Write Traktor's names into N files…** (and the new
  `names` command) copies them into the files' empty tags, with a preview and an undo; Traktor's entries are marked up
  to date afterwards, so it doesn't read those files' tags again.
- `clips describe` and the mix's **Your editor's clips** card: clips someone else cut from the finished video are
  found in the recording by their sound. Each gets its video time, the track playing, LUFS, rise and energy, plus its
  own genre, moods and BPM; **Copy for posts** copies them as text. A clip that isn't found can be placed by hand.
- Tracks tab: right-click the column headers to show, hide and (by dragging a header) reorder columns. The new optional columns are the DJ app's own fields (Traktor: release, label, remixer, producer, mix, catalog no., comment, comment 2, rating, plays, last played, date added, release date, bitrate, size; Rekordbox: the same core fields plus composer, original artist, lyricist and sample rate) and the file name, folder, file type and loudness range. Every column sorts.
- Tracks tab: a tempo view scanned before you added tracks says how many of your normal library's tracks it's
  missing, with buttons to show the normal library or scan the new tracks on Setup.
- Web page: a notice when Traktor has tracks Lexicon doesn't, saying to use Import → Traktor in Lexicon (its Sync to Traktor only goes the other way).

**Changed**
- Tempo views: tracks are stretched with Rubber Band's R2 engine for analysis instead of R3. R3 changed the sound for
  the style models far more than the tempo change itself (it could flip a track's genre at +0.6 %). The page's
  player still plays with R3. The 135/145/165 views need a rescan.
- Track panel: a colour the app guessed has its **It's right** button right next to the colour, instead of below it
  and again under the colour scale.
- Mixes tab: only the big sections fold (small cards and cards side by side stay open), **Mood by fifth of the set**
  starts folded until you open it, and every fold uses the same arrow.
- Tracks tab: the key filter is now called **Key unsure: ours and Traktor's don't agree**.

**Fixed**
- Tracks you took out of Traktor or Rekordbox stayed in the analyzer as long as their files were still on disk. A
  scan with your DJ apps (`scan --traktor`, the Setup tab's scan) now treats them as the source of truth: a track in
  none of them goes, unless it's in a folder you scan. Tracks on a drive that isn't plugged in are kept, and if an app
  that's set up can't be read, nothing is removed for this reason that time.
- Writing Hype to Traktor skipped tracks whose file tags differ from Traktor's entry even when Traktor wrote the
  entry after the file last changed (a title renamed in Traktor, a key tagger's comment Traktor never took in).
  Those tags aren't waiting for Traktor to read them, so the entry is now marked up to date and gets its Hype.

## 1.4.3 (2026-11-12)

**Changed**
- Setup tab: the beat grid check on startup takes well under a second instead of ~30 s. Each MP3/m4a's audio offset
  is kept until the file changes, rather than read again with ffprobe on every start.
- The Setup tab's "Loading…" line named in 1.4.2 actually ships now, with each part labelled as it runs.

## 1.4.2 (2026-11-12)

**Changed**
- Every "Loading…" line now names what the server is working on (reading cues, grids and colours from the DJ app,
  counting cue corrections, with progress).

**Fixed**
- Cues: the kick check no longer crashes on tracks shorter than 3 bars.

## 1.4.1 (2026-11-12)

**Changed**
- Genres: the model's top style now leads, and tempo only picks its form (fast breakbeat is Drum & Bass, fast
  techno is Hard Techno; wider Tech Trance and House ranges). Updating re-genres your collection once by itself.
- Track panel: colour review marks.
- Bar measuring shows progress for every track.

**Fixed**
- m4a files: timing now allows for the AAC priming offset, so beats and cues line up.

## 1.4.0 (2026-11-12)

**New**
- Setup: an **Updates: Stable / Dev** switch on the update card. Stable (the default) installs only finished
  releases. Dev installs the newest work in progress, rebuilt after every change: new things arrive first, but may
  have bugs. Switching back to Stable never goes back a version: you keep the dev build until the next release.
  Only for installs from a release zip; a git clone already follows main.

**Changed**
- Colours guessed or predicted by the app show a dashed swatch with a faint fill, so they're easy to tell from
  your own; the ? beside them sits centred on the colour name.

## 1.3.1 (2026-11-12)

**Changed**
- Mixes: **Standalone pieces** also finds solo reworks: one track alone, played changed in half its bars or more
  (EQ, stems, re-arranged), which can work as its own piece too.
- Mixes: standalone pieces measure each track's level by its loudness across the stems you hear, and a track
  counts as near its own level within 6 dB (was the closest stem, within 12 dB). A track that is lower but steady
  (down to -16 dB) counts too, so more real blends are found without false ones. The tracks before and after
  each change are unmixed first, and a bar counts when 2 or more tracks are near their own level.
- Mixes: a piece's level strip shows the 16 bars before each change and the whole piece, so a piece widened to
  whole phrases no longer reaches past the strip.

**Fixed**
- Mixes: a mix's genre holds juke/footwork back the way it already did psytrance: house sped up to about 160 no
  longer comes out as footwork.

Analyse a mix again to get these results.

## 1.3.0 (2026-11-11)

**New**
- Mixes: **Standalone pieces** finds long blends in a recorded set that work as their own track, to post on
  SoundCloud. A change counts when both tracks stay near their own level for 32 bars or more. Tracks with a stem
  file are measured per stem, so a live stem cut or bass swap isn't read as a fade. Each piece gets a name, a
  title and credits with a link to the full set, ready to copy, and a level strip with a preview player that plays
  your recording there; pieces are marked on the mix's timeline. When no change qualifies, it says so and shows the
  closest one. On by default in **Analyse a mix…**; **Separate tracks without a stem file** (off, slow) measures
  the other tracks by stem too.
- DJ genres: **Darkpsy** (150-165 BPM) and **Hi-Tech** (165-200 BPM) are split from Psytrance by tempo, and
  **Ambient** is its own genre at any tempo. Neo Trance now counts as Melodic House & Techno. After updating, press
  **Work out the genres again** on the Setup tab (takes seconds).

**Fixed**
- Mixes: a set's tracklist check finds Traktor's history when Traktor was closed on a later day (after midnight,
  or days later). Traktor names the file by when it closed, and only the set's own day and the day before were
  looked at, so such a set showed "No tracklist check". Analyse it again to get the full result.

## 1.2.4 (2026-11-11)

**Changed**
- Getting ready for the project's new name on GitHub (puppi3s-track-analyzer): the update check asks the old name
  first, then the new one. Install this version before the rename, so updates keep coming.
- A copy made with git now follows the app when a later version moves it from `track-analyzer/` to the top of the
  folder: your data, logs and own notes go with it, and the page says to start it again from there.

## 1.2.3 (2026-11-11)

**Fixed**
- With Rekordbox chosen, the whole page now reads Rekordbox's master.db: Hype's stars, plays and colours, the
  Overview's colours, the Tracks tab's colour guesses and cue corrections, and the Setup tab's scan count. These
  were read from Traktor's collection, so they were empty without Traktor and out of date with it. Changes
  Rekordbox hasn't saved into master.db yet are picked up too.
- Beat grids: Sync writes approved grid fixes into Rekordbox too. The grid check reads tracks over 200 BPM right,
  no longer hides a big BPM drift as unclear, and leaves out stretches with no kick. An approved fix stays visible
  and can be taken back.
- In Rekordbox mode, Save sample and Open folder on the Grid check tab use Rekordbox's sampler folder.
- Copying from the other DJ app with nothing ticked no longer writes every step: Write it stays off until you tick
  one.
- A tab no longer draws over the one you clicked next when its data comes back late (Setup, Overview, Tracks,
  Colours, Tempo, Files, Mixes, the track panel).
- Mixes on Windows: a finished analysis opens its mix, and folder and file names show right.
- The deck no longer sticks on "Starting…" when you switch tracks quickly, and Space after Play toggles once.
- The track panel: a genre can be emptied, the BPM is checked, and Escape only closes an open panel.
- Times show as 1:00, not 0:60. Tooltips stay on screen in narrow windows.
- Messages and dialogs point to buttons on the page instead of terminal commands, and name the DJ app you chose.
  On Windows they name the .bat launcher.
- Library warnings go to logs/warnings.log instead of filling the terminal.

## 1.2.2 (2026-11-04)

**Fixed**
- Beat-grid check on Windows: tracks longer than about 49 seconds no longer fail (a number overflowed with older
  numpy).

## 1.2.1 (2026-11-03)

**Fixed**
- With Rekordbox chosen, editing a track's colour or genre in its panel now writes Rekordbox (one backup, one undo),
  not Traktor. The key stays in the analyzer.
- The Setup tab with Rekordbox: colour and cue counts, the "new to learn" numbers, and changes Rekordbox hasn't
  saved into master.db yet are picked up; a damaged database no longer breaks the tab. Choosing another database
  reads it again.
- Labels across the page (track panel, deck, cue approval, beat grids, mixes) name the DJ app you chose.
- Library overview: BPM chart in whole BPMs with no gaps in its axis.
- Beat-grid and cue buttons no longer stick on "Writing…"; a slow suggestion reply no longer lands on another track.

## 1.2.0 (2026-11-03)

**New**
- **Rekordbox support.** On the Setup tab, pick your DJ app: Traktor or Rekordbox (its library is found for you).
  With Rekordbox, everything that worked with Traktor works there too: scanning and the BPM/key comparison, writing
  genres, colours, Hype (in Comments) and genre smart playlists, cue suggestions, beat-grid fixes, set and crate
  playlists, the tempo view, and learning from your History and playlists. Every write is backed up first, has an
  undo, and waits until Rekordbox is closed. Not included: exporting to a USB stick (OneLibrary).
- **Sync everything** on the Setup tab: one preview of every change for your DJ app (moved files found again,
  analysed tracks added, genres and colours, Hype, cues, beat grids, crates, loops), one button to write it and one
  undo for all of it. Using both apps? **Copy Rekordbox into Traktor** (or the other way) brings over what the other
  one has.
- Your loops and samples go into your DJ app too: a "Track Analyzer loops" playlist in Traktor, or Rekordbox's
  Sampler folder.
- **Learn your genres from the genre tags of a folder's files** (Setup tab: Learn from › **Genre tags in a folder**;
  in a terminal `train --by-tag`). Subfolders are searched too.

**Better**
- The Setup tab opens faster with Rekordbox (beat grids are remembered until the library changes).
- Cue approvals survive a sync, and approved cues you deleted in the DJ app are put back.
- A list of every third-party project, model and package the app uses (`THIRD-PARTY.md`).

## 1.1.0 (2026-11-02)

**New**
- **Update from the Setup tab.** A card at the top of the Setup tab says when a new release is out, with its notes.
  **Update now…** previews what changes, installs it and starts the page again with the new version. Your `data`
  folder isn't touched; the app's own files are backed up first, and **Go back to …** returns to the version you had.
  Steps a release needs afterwards (genres again, a rescan, new models) show up there as buttons. The page asks GitHub
  at most every 6 hours; untick **check when the page opens** to turn that off. In a terminal: `update` (`--check`,
  `--dry-run`, `--undo`). A clone is updated with `git pull`.
- The launchers start the page again after an update, installing its new packages first.
- **Learn your own genres on the Setup tab**, for genres the built-in ones don't have (like Hyperpop) or your own
  split. Learn from a folder with one subfolder or playlist per genre, playlists you tick in Traktor (each a genre
  named after it) or genres you tick from Traktor's Genre field. It now also learns what the rest of your scanned
  music sounds like, so a track only gets one of your genres when it clearly sounds like it; every other track keeps
  its built-in genre. It shows how well it did on your own tracks.
- **Genres used: Starter / Both / Mine only**: trained genres are no longer used everywhere the moment they're
  trained. Starter = the built-in genres; Both = yours where one clearly fits, built-in elsewhere; Mine only = the
  closest of yours on every track. Picking Both or Mine only first lists the tracks that would change; then your
  genres go on the page, in mix suggestions, sets and the LLM, and in your files and Traktor the next time you write
  genres. Both and Mine only wait for 30 example tracks with at least 10 per genre.
- A note in the README and guide: the built-in genres don't know hyperpop, and how to teach it.

**Trained your own genres before?** They're kept but not used until you learn them again (so they get "everything
else") and set **Genres used** to Both or Mine only. Genres you set by hand aren't affected.

**Updating from 1.0.1:** use **Update now…** on the Setup tab once this release is out. On Windows, close the
launcher's window afterwards and double-click `Start Puppi3's Track Analyzer.bat` again (the 1.0.1 launcher can't
restart by itself); after that, updates restart on their own.

## 1.0.1 (2026-11-02)

**Fixes**
- **Windows: Traktor's collection not found** when Documents isn't `C:\Users\<you>\Documents`, for example when
  OneDrive backs it up or it was moved to another drive. The analyzer now looks in Windows' real Documents folder and
  OneDrive's, for the collection, Traktor's History and its recordings.
- **Choose the collection yourself**: if it still isn't found, or you want another one, the Setup tab's Traktor step
  has **Browse…** (your computer's own file dialog) and a field to paste its path. **Find automatically** goes back.
- After a Traktor update, the Setup tab offers the new version's collection. A copied folder such as
  "Traktor 4.5.0 copy" is no longer picked over the real one.
- A Traktor version newer than the analyzer has been tested with (4.5.0) is marked "not verified yet" on the Setup
  tab and in every write's preview. It should still work; every write is backed up and can be undone.

## 1.0.0 (2026-11-02)

The first release. Puppi3's Track Analyzer analyses a DJ library on your own computer and puts the results into
your files, Traktor and Lexicon.

**What it does**
- BPM, key (Camelot), loudness, genres, moods, instruments and hype for every track, cached and resumable.
- Learns your Traktor colour scale and your cue points, and suggests them for new tracks.
- Writes genres into file tags, Traktor (with a genre Smartlist folder) and Lexicon; every write is previewed, backed
  up and undoable.
- A tempo view: your library as heard stretched to the tempo you play at.
- Mix analysis (tracklists, BPM and key over time), set planning, crates, beat-grid checks, clips.
- A local web page with a Setup tab that takes a new install from nothing to everything in Traktor, and an MCP
  server so a local LLM (LM Studio, Open WebUI) can search and plan with your library.

**New in this release**
- **Windows**: runs natively on Windows 10/11 x64, Traktor and Lexicon included, with the same results as on a Mac.
  Double-click `Start Puppi3's Track Analyzer.bat`; the Setup tab installs ffmpeg (winget) and Rubber Band.
- **No Essentia**: decoding is current FFmpeg (PyAV), the signal processing is a Rust module, and the models run on
  TensorFlow 2.15, each checked against Essentia track by track. Scans are about 28% faster.
- **Genres only in Traktor**: `traktor --genres-from-analysis` (on the page: "only in Traktor") leaves your files'
  tags as they are.
- **Edit a track by hand**: BPM, key, colour, genre and hype in the track's panel or with `edit`.
- **Undo anyway**: when Traktor saved its collection after a write, the undo dialog can still put the backup back,
  after a confirm.
- Writes to Traktor refuse whenever the analyzer can't tell whether Traktor is closed, instead of assuming it is.
- Tests on Windows and Linux on every change.

**Install**: download `puppi3s-track-analyzer-1.0.0.zip` below, unzip it, and double-click
`Start Puppi3's Track Analyzer.command` (Mac) or `Start Puppi3's Track Analyzer.bat` (Windows). See the README for
Linux and Docker.
