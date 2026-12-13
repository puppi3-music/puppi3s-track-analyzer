// What a write changes, from its track_changes and list_changes (crates/library/src/changes.rs): which columns a preview's
// table has, and what each cell says. No page in here: web-tests/changes.test.mjs runs it on its own with node. The table
// itself is jobs-update.js' changesTable().
const CHANGES_SAID = (() => {
  // the order they're read in; `one`/`many`: the line above the table
  const FIELDS = {
    track: ["In or out", "track added", "tracks added"], out: ["", "track taken out", "tracks taken out"], file: ["File", "file moved", "files moved"],
    artist: ["Artist", "artist", "artists"], title: ["Title", "title", "titles"], colour: ["Colour", "colour", "colours"], genre: ["Genre", "genre", "genres"],
    hype: ["Hype", "hype score", "hype scores"], bpm: ["BPM", "BPM", "BPMs"], key: ["Key", "key", "keys"], rating: ["Rating", "rating", "ratings"],
    comment: ["Comment", "comment", "comments"], comment2: ["Comment 2", "second comment", "second comments"],
    grid: ["Beat grid", "beat grid", "beat grids"], cues: ["Cues and loops", "cue or loop", "cues and loops"],
    stems: ["Stems", "stem", "stems"],
  };
  const label = f => FIELDS[f]?.[0] || f[0].toUpperCase() + f.slice(1).replace(/_/g, " ");
  const order = f => { const i = Object.keys(FIELDS).indexOf(f); return i < 0 ? 99 : i; };
  // the fields that change on any of the rows, in order
  const columns = rows => [...new Set(rows.flatMap(r => r.changes.map(c => c.field)))].sort((a, b) => order(a) - order(b));
  // "7 tracks change: 5 colours, 2 genres"
  function counts(rows) {
    const n = {};
    for (const r of rows) for (const c of r.changes) { const f = c.field === "track" && !c.to ? "out" : c.field; n[f] = (n[f] || 0) + 1; }
    return Object.keys(n).sort((a, b) => order(a) - order(b)).map(f => `${n[f]} ${FIELDS[f] ? FIELDS[f][n[f] === 1 ? 1 : 2] : label(f).toLowerCase()}`);
  }
  // a cue's change in words: the mark (+ − →) and the rest
  function cue(c) {
    const who = c.name ? `${c.cue} “${c.name}”` : c.cue;
    return { add: ["+", `${who} at ${c.to}`], remove: ["−", `${who} at ${c.from}`], move: ["→", `${who}: ${c.from} → ${c.to}`],
      slot: ["→", `${who} goes to ${c.to ? `slot ${c.to}` : "no slot"}`],
      change: ["→", c.from !== c.to ? `${c.cue} renamed “${c.from}” → “${c.to}”` : `${who}: new length`] }[c.do] || ["", who];
  }
  // the folder a moved file was in and the one it's in now, or the two names where only the name changed
  function moved(from, to) {
    const split = p => { const i = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\")); return [p.slice(0, i), p.slice(i + 1)]; };
    const [a, x] = split(from), [b, y] = split(to);
    return a === b ? [x, y] : x === y ? [a, b] : [from, to];
  }
  return { label, columns, counts, cue, moved };
})();
