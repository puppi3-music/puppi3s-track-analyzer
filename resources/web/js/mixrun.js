// ---------- analysing mixes: what the Mixes page works out about it (pure: web-tests/mixrun.test.mjs) ----------
const MIXRUN = (() => {
  // What to draw again on the Mixes page when an analysis ends. was, now: the list's rows as drawn and as they are now;
  // ids: what's on screen beside it (null: a file opened from disk). "page", "list" (what's on screen stays) or "".
  function redraw(was, now, ids) {
    const dates = l => new Map(l.filter(f => f.kind === "mix").map(f => [f.id, f.modified])), a = dates(was), b = dates(now);
    if (a.size === b.size && [...b].every(([id, t]) => a.get(id) === t)) return "";
    if (!ids) return "list";
    return !a.size || ids.some(id => id === "~all" || a.get(id) !== b.get(id)) ? "page" : "list";
  }
  // What an analysis was made with, for Reanalyse's dialog. start: as a datetime-local box takes it; clean: "Clean changes"
  function was(d) {
    const sa = d?.standalone, at = d?.tracklist?.recording_start || d?.recording_start || "";
    return { separated: Object.values(sa?.measured_with || {}).includes("separated"), clean: sa?.near_db != null && sa.near_db <= 6,
      start: /^\d{4}-\d\d-\d\d[ T]\d\d:\d\d(:\d\d)?$/.test(at) ? at.replace(" ", "T") : "" };
  }
  // The possible sub-mixes of a mix: long blends, short edits and solo reworks
  function pieces(d) {
    const sa = d?.standalone; if (!sa) return [];
    const all = [...(sa.changes || []), ...(sa.solos || [])];
    return ["picks", "shorts", "solo_picks", "solo_shorts"].flatMap(k => sa[k] || []).map(at => all.find(c => c.at === at)).filter(Boolean);
  }
  return { redraw, was, pieces };
})();
