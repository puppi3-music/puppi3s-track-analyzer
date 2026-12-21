// ---------- mixes in the palette's search (docs/UX.md A1) ----------
// Pure, no DOM (tests: web-tests/mixfind.test.mjs; it uses fuzzy.js). MIXFIND.find(query, mixes) → the mixes found, those
// that fit best first, else in the order given: by name and date, or by a track played in it. With a track, words of the mix's
// name narrow it down ("rain nov": the mixes in November with Rain). A recording analysed twice is found once.
// mixes: [{ label (what the row says), also (more words that find it), rec (the recording), tracks: [{ n, start, title, artist }] }]
// found: { m, score, at (places to mark in label) } and, by a track, { t, sub (its words), subAt, more (other tracks found) }
const MIXFIND = (() => {
  const text = t => [t.title, t.artist].filter(Boolean).join(" · ");
  function find(q, mixes) {
    const words = FUZZY.fold(q).split(/\s+/).filter(Boolean), seen = new Map(), out = [];
    const track = (query, sub) => {  // a track is in many mixes: matched once
      const k = `${query}\n${sub}`;
      if (!seen.has(k)) seen.set(k, FUZZY.match(query, sub));
      return seen.get(k);
    };
    for (const m of mixes) {
      const name = FUZZY.fold(`${m.label}\n${m.also || ""}`), inLabel = at => at.filter(i => i < m.label.length);
      const named = FUZZY.match(q, name, name);
      const own = words.filter(w => FUZZY.match(w, name, name)?.score >= 85);  // words at a word's start in the mix's name
      const rest = own.length && own.length < words.length ? words.filter(w => !own.includes(w)).join(" ") : "";
      let best = null, hits = 0;
      for (const t of m.tracks || []) {
        const sub = text(t), whole = track(q, sub), r = whole || (rest && track(rest, sub));
        if (!r) continue;
        hits++;
        const score = r.score - (whole ? 2 : 5);  // the track itself comes first
        if (!best || score > best.score) best = { m, score, t, sub, subAt: r.at, at: whole ? [] : inLabel(FUZZY.match(own.join(" "), name, name).at) };
      }
      if (named && (!best || named.score >= best.score)) out.push({ m, score: named.score, at: inLabel(named.at) });
      else if (best) out.push({ ...best, more: hits - 1 });
    }
    const fits = x => x.score >= 80 ? 2 : x.score >= 45 ? 1 : 0;  // at a word's start, inside words, scattered letters
    out.sort((a, b) => fits(b) - fits(a));
    const recs = new Set();
    return out.filter(({ m }) => !m.rec || !recs.has(m.rec) && recs.add(m.rec));
  }
  return { find };
})();
