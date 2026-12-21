// ---------- the palette's search (docs/UX.md A1) ----------
// Pure, no DOM (tests: web-tests/fuzzy.test.mjs). FUZZY.match(query, text) → { score, at } or null: every word of the
// query has to be in the text, in any order. A word counts most at the text's start, then at a word's start, then
// anywhere; else its letters in order, each next to the last, at the start of a later word, or later in the same word
// ("expsnap" finds Export snapshot, "tmpo" Tempo). `at`: the matched letters' places, to mark them. Accents don't count.
const FUZZY = (() => {
  const PLAIN = { ø: "o", æ: "a", œ: "o", ł: "l", đ: "d", ð: "d", ß: "s", ı: "i", þ: "t" };
  // lower case without accents, every letter keeping its place (one unit stays one unit)
  const fold = v => { const s = String(v ?? ""); return /^[\x00-\x7f]*$/.test(s) ? s.toLowerCase()
    : s.replace(/[\s\S]/g, c => { const d = c.normalize("NFD")[0].toLowerCase()[0]; return PLAIN[d] || d; }); };
  const letter = /[\p{L}\p{N}]/u;
  const starts = (t, i) => i === 0 || !letter.test(t[i - 1]);
  // one word's letters in order: the best places by how they connect, or null
  function letters(w, t) {
    for (let k = 0, i = -1; k < w.length; k++) if ((i = t.indexOf(w[k], i + 1)) < 0) return null;  // most texts stop here
    const seen = new Map();
    const from = (k, prev) => {  // the letters from the k-th on, after `prev` → [points, places]
      if (k === w.length) return [0, []];
      const id = k * 4096 + prev; if (seen.has(id)) return seen.get(id);
      let best = null, inWord = true;
      for (let i = prev + 1; i < t.length; i++) {
        if (!letter.test(t[i])) inWord = false;
        if (t[i] !== w[k]) continue;
        const pts = i === prev + 1 ? 5 : starts(t, i) ? 4 : inWord ? 1 : 0;
        if (!pts) continue;
        const r = from(k + 1, i);
        if (r && (!best || pts + r[0] > best[0])) best = [pts + r[0], [i, ...r[1]]];
      }
      seen.set(id, best); return best;
    };
    let best = null;
    for (let i = t.indexOf(w[0]); i >= 0; i = t.indexOf(w[0], i + 1)) {
      if (!starts(t, i)) continue;
      const r = from(1, i);
      if (r && (!best || 4 + r[0] > best[0])) best = [4 + r[0], [i, ...r[1]]];
    }
    return best && best[0] / w.length >= 3 ? { score: 15 + 6 * best[0] / w.length, at: best[1] } : null;
  }
  function word(w, t) {
    let best = null;
    for (let i = t.indexOf(w); i >= 0; i = t.indexOf(w, i + 1)) {
      const start = starts(t, i);
      if (!start && w.length < 2) continue;  // one letter inside a word says nothing
      const whole = start && (i + w.length === t.length || !letter.test(t[i + w.length]));
      const score = (start ? 90 : 55) + (i === 0 ? 6 : 0) + (whole ? 4 : 0) - Math.min(5, i / 20);
      if (!best || score > best.score) best = { score, at: Array.from(w, (_, k) => i + k) };
    }
    return best || (w.length > 2 && /^[\p{L}\p{N}]+$/u.test(w) ? letters(w, t.slice(0, 400)) : null);
  }
  // `folded`: the text folded before (the palette keeps each track's)
  function match(query, text, folded = fold(text)) {
    const ws = fold(query).split(/\s+/).filter(Boolean); if (!ws.length) return null;
    let score = 0; const at = new Set();
    for (const w of ws) { const m = word(w, folded); if (!m) return null; score += m.score; m.at.forEach(i => at.add(i)); }
    return { score: score / ws.length, at: [...at].sort((a, b) => a - b) };
  }
  return { fold, match };
})();
