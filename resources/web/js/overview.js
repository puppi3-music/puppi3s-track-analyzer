// ---------- what the Overview works out ----------
// Pure (no DOM, nothing of the page's state), so web-tests/overview.test.mjs runs it on its own with node.
const OVER = (() => {
  // a date's midnight here, in ms: "2026-12-07 12:06" (a scan) or Traktor's "2026/1/5"; Date.parse reads YYYY-MM-DD as UTC's
  const day = v => {
    const m = String(v ?? "").match(/^(\d{4})[-/](\d{1,2})[-/](\d{1,2})(?!\d)/);
    return m && +m[2] >= 1 && +m[2] <= 12 && +m[3] >= 1 && +m[3] <= 31 ? +new Date(+m[1], m[2] - 1, +m[3]) : null;
  };
  // long tails fold (docs/UX.md L7): of these counts (the highest first), the index from which they do, or null: under
  // 100 tracks nothing folds, nor when every one would
  const FOLD_AT = 6, FOLD_FROM = 100;
  const foldFrom = (counts, tracks) => {
    const i = tracks < FOLD_FROM ? -1 : counts.findIndex(n => n < FOLD_AT);
    return i > 0 ? i : null;
  };
  return { day, foldFrom };
})();
