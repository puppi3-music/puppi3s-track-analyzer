// ---------- two mixes side by side: what they measure, and what differs ----------
// Pure, no DOM (tests: web-tests/mixpair.test.mjs). MIXPAIR.sums(d, hype) → a mix's numbers (d: its analysis; hype: its
// mean), null where it has none; differs(a, b) → what's over its bar in BARS, furthest over first (often nothing: no
// picks are forced); words(diffs, names) → that as a sentence per mix; shared(ta, tb) → the tracks played in both.
const MIXPAIR = (() => {
  const sec = s => String(s ?? "").split(":").reduce((a, x) => a * 60 + (+x || 0), 0);
  const median = l => { if (!l.length) return null; const s = [...l].sort((a, b) => a - b), m = s.length >> 1; return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2; };
  const MOODS = { aggressive: "more aggressive", happy: "happier", party: "more of a party", relaxed: "more relaxed", sad: "sadder" };
  // How far apart two mixes must be to say so: about half the pairs of a test collection's 18 mixes are, for each
  const BARS = { hype: 1, inKey: 0.2, pace: 20, vocals: 0.05, lufs: 2, bpm: 3, mood: 0.1, limit: 0.2 };
  const FEW = 5;  // fewer changes of track than this say nothing about a set's keys or pace
  function sums(d, hype = null) {
    const tracks = d.tracklist?.tracks || [], at = tracks.map(t => sec(t.start));
    const gaps = at.slice(1).map((b, i) => b - at[i]).filter(x => x > 0);  // 0: a track still on at the recording's start
    const n = k => tracks.filter(t => t.transition === k).length, close = n("same key") + n("one step"), two = n("two steps"), clash = n("clash"), all = close + two + clash;
    return { hype, lufs: d.loudness?.integrated_lufs ?? null, limit: d.peak?.at_limit ?? null, clips: d.peak?.clipping ? d.peak.clipping.length : null, vocals: d.vocal_share ?? null, mood: d.mood || {}, genre: d.dj_genre?.[0]?.genre || null,
      bpm: median(tracks.map(t => +t.played_bpm).filter(x => x > 0)) ?? median((d.timeline || []).map(s => +s.bpm).filter(x => x > 0)),
      keys: all ? { close, two, clash, all } : null,
      pace: gaps.length ? { usual: median(gaps), min: Math.min(...gaps), max: Math.max(...gaps), n: gaps.length } : null };
  }
  // Its transcoded files (/api/saved-file's `copies`), the finest format first, each with a `label`: its format, or its name when two have that
  const FORMATS = ["WAV", "AIFF", "AIF", "FLAC", "MP3"];
  function copies(d) {
    const l = d.copies?.files || [], rank = f => { const i = FORMATS.indexOf(f.kind); return i < 0 ? FORMATS.length : i; };
    return [...l].sort((x, y) => rank(x) - rank(y)).map(f => ({ ...f, label: l.filter(x => x.kind === f.kind).length > 1 ? f.file.split(/[\\/]/).pop() : f.kind }));
  }
  // Which of them can be uploaded: those whose true peak is `bar` dB or less, those over it, and those not measured yet
  function upload(d, bar) {
    const l = copies(d);
    return { ready: l.filter(f => f.true_db != null && f.true_db <= bar), over: l.filter(f => f.true_db != null && f.true_db > bar), unknown: l.filter(f => f.true_db == null && !f.gone) };
  }
  // What to make an MP3 again with whose peak is over `bar`, as the transcode job's options: what its transcoding said (`again`), else (it was made
  // before that, or elsewhere) Transcode…'s usual ones. null: it isn't an MP3 that Transcode… would replace.
  function again(d, f, bar) {
    const stem = p => p.split(/[\\/]/).pop().replace(/\.[^.]*$/, ""), own = /\.mp3$/i.test(d.file || "") ? " transcoded" : "", r1 = v => Math.round(v * 10) / 10;
    if (f.kind !== "MP3" || f.gone || f.true_db == null || !d.copies?.there || stem(f.file) !== stem(d.file || "") + own) return null;
    if (f.again) return f.again;
    if (f.true_db <= bar) return null;
    return { formats: "mp3", to: f.file.replace(/[\\/][^\\/]*$/, "") || "/", lufs: -14, ceiling: bar, mp3_lufs: f.lufs == null ? -14 : Math.max(-70, Math.min(-5, f.lufs)), mp3_ceiling: Math.max(-8, r1(bar - (f.true_db - bar) - 0.1)), replace: true };
  }
  // [{ key, side: 0 or 1 (the mix that has more of it; a genre is said of both), size: 1 = just at its bar }]
  function differs(a, b) {
    const out = [], add = (key, x, y, bar) => {
      if (x == null || y == null) return;
      const size = Math.abs(x - y) / bar;
      if (size >= 1 - 1e-9) out.push({ key, side: x > y ? 0 : 1, size });
    };
    const inKey = s => s.keys?.all >= FEW ? s.keys.close / s.keys.all : null, pace = s => s.pace?.n >= FEW ? -s.pace.usual : null;
    add("hype", a.hype, b.hype, BARS.hype); add("inKey", inKey(a), inKey(b), BARS.inKey); add("pace", pace(a), pace(b), BARS.pace);
    add("vocals", a.vocals, b.vocals, BARS.vocals); add("lufs", a.lufs, b.lufs, BARS.lufs); add("bpm", a.bpm, b.bpm, BARS.bpm); add("limit", a.limit, b.limit, BARS.limit);
    for (const m of Object.keys(MOODS)) add(m, a.mood[m], b.mood[m], BARS.mood);
    if (a.clips != null && b.clips != null && !a.clips !== !b.clips) out.push({ key: "clips", side: a.clips ? 0 : 1, size: 1 });
    out.sort((x, y) => y.size - x.size);
    if (a.genre && b.genre && a.genre !== b.genre) out.unshift({ key: "genre", genres: [a.genre, b.genre] });
    return out;
  }
  const list = l => l.length < 2 ? l.join("") : `${l.slice(0, -1).join(", ")} and ${l.at(-1)}`;
  const IS = { hype: "more hype", lufs: "louder", bpm: "faster", ...MOODS }, DOES = { inKey: "stays in key more", pace: "changes track more often", vocals: "has more vocals", clips: "clips (distorts) in places", limit: "hits the limiter more" };
  // [{ name, text }], a sentence each without the name it starts with; none when they're much alike
  function words(diffs, names) {
    return names.flatMap((name, side) => {
      const mine = diffs.filter(x => x.side === side), g = diffs.find(x => x.genres), is = mine.filter(x => IS[x.key]).map(x => IS[x.key]);
      const parts = [...(g ? [`sounds most like ${g.genres[side]}`] : []), ...(is.length ? [`is ${list(is)}`] : []), ...mine.filter(x => DOES[x.key]).map(x => DOES[x.key])];
      if (!parts.length) return [];
      return [{ name, text: `${is.length > 1 && parts.length > 1 ? `${parts.slice(0, -1).join(", ")}, and ${parts.at(-1)}` : list(parts)}.` }];
    });
  }
  // The moods both have, for the table: those over the bar, furthest apart first, else the two strongest
  function moods(a, b) {
    const both = Object.keys(a.mood).filter(m => a.mood[m] != null && b.mood[m] != null), far = m => Math.abs(a.mood[m] - b.mood[m]), sum = m => a.mood[m] + b.mood[m];
    const apart = both.filter(m => far(m) >= BARS.mood - 1e-9).sort((x, y) => far(y) - far(x));
    return apart.length ? apart : both.sort((x, y) => sum(y) - sum(x)).slice(0, 2);
  }
  // [[i, j]]: track i of the one is track j of the other, by its file, else by its artist and title (a file that moved since)
  function shared(ta = [], tb = []) {
    const name = t => t.title ? `${t.artist || ""}\n${t.title}`.toLowerCase() : null, used = new Set(), out = [];
    const same = [(x, y) => x.path && x.path === y.path, (x, y) => name(x) && name(x) === name(y)];
    ta.forEach((x, i) => {
      for (const is of same) {
        const j = tb.findIndex((y, k) => !used.has(k) && is(x, y));
        if (j >= 0) { used.add(j); out.push([i, j]); return; }
      }
    });
    return out;
  }
  // Where a mix's recording clips: its worst `n` places (those cut off longest) in the order they come, each "12:03" or "12:03–12:41"
  function places(peak, n = 8) {
    const l = peak?.clipping || [], worst = new Set([...l].sort((x, y) => y.ms - x.ms).slice(0, n));
    return l.filter(c => worst.has(c)).map(c => c.start === c.end ? c.start : `${c.start}–${c.end}`);
  }
  return { sums, copies, upload, again, differs, words, moods, shared, places };
})();
