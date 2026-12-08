// ---------- the ticked tracks (docs/UX.md A5) ----------
// What the selection bar makes of them: text to paste, a CSV, and which suggested cues to approve. Pure (no DOM, nothing
// of the page's state), so web-tests/selection.test.mjs runs it on its own with node.
const PICKED = (() => {
  const name = t => t.title || t.filename || "";
  // Title – Artist · BPM · key, what's missing left out
  const line = t => [[name(t), t.artist].filter(Boolean).join(" – "), t.mix_bpm, t.mix_camelot].filter(Boolean).join(" · ");
  const length = s => { if (s == null) return ""; const n = Math.round(s); return `${Math.floor(n / 60)}:${String(n % 60).padStart(2, "0")}`; };
  const COLUMNS = [["Title", name], ["Artist", t => t.artist], ["Album", t => t.album], ["BPM", t => t.mix_bpm], ["Key", t => t.mix_camelot],
    ["Genre", t => t.my_genre || t.genre], ["Colour", t => t.traktor_color || t.color], ["Hype", t => t.hype], ["Length", t => length(t.duration_sec)],
    ["Loudness (LUFS)", t => t.lufs], ["Stars", t => t.dj?.rating], ["File", t => t.path]];
  const cell = v => { const s = String(v ?? ""); return /[",\r\n]|^\s|\s$/.test(s) ? `"${s.replace(/"/g, '""')}"` : s; };
  return {
    text: list => list.map(line).join("\n"),
    // starts with a byte-order mark, or Excel reads é as Ã©
    csv: list => "\ufeff" + [COLUMNS.map(c => c[0]), ...list.map(t => COLUMNS.map(c => c[1](t)))].map(r => r.map(cell).join(",")).join("\r\n") + "\r\n",
    // The suggested cues to approve on a track (`c`: /api/cues): the new ones, as many as it has free slots, the best
    // first. Never one that is one of your cues (or a correction of it), or on your loop: those stay a choice in the
    // track's panel. Nothing where you approved something already
    cues: c => c.approved ? [] : (c.cues || []).filter(q => q.matches == null && q.moves == null && !q.at_your_loop)
      .sort((a, b) => (b.score ?? 0) - (a.score ?? 0)).slice(0, Math.max(0, c.free_slots || 0)).sort((a, b) => a.ms - b.ms)
      .map(q => ({ ms: q.ms, name: q.name, type: "cue", len_ms: 0 })),
  };
})();
