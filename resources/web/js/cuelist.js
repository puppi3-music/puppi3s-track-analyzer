// ---------- the order and the wording of the track panel's cue and loop lists ----------
// CUELIST is pure (tests: web-tests/cuelist.test.mjs). The server ranks loop ideas best first; on
// screen they're numbered as they come in the track, the best one marked.
const CUELIST = (() => {
  const loops = ideas => (ideas || []).map((l, k) => ({ l, best: k === 0 })).sort((a, b) => a.l.ms - b.l.ms).map((x, k) => ({ ...x, id: `L${k + 1}` }));
  const short = l => l.kind.split(" · ")[0].replace(/:.*| groove$/, "") + (l.parts?.label ? ` · ${l.parts.label.replaceAll(" · ", ", ")}` : "");  // "Peak · vocals", for a pad
  const and = a => a.length > 1 ? `${a.slice(0, -1).join(", ")} and ${a[a.length - 1]}` : `${a[0]}`;
  // suggestions on a cue you have: one line. at: each one's cue number, or "loop"; more: others are listed above it
  function folded(at, more) {
    if (!at.length) return "";
    const n = at.length, cues = [...new Set(at.filter(x => x !== "loop"))].sort((a, b) => a - b), loop = at.includes("loop"), many = cues.length + loop > 1;
    const where = cues.length ? `your cue${cues.length > 1 ? "s" : ""} ${and(loop ? [...cues, "your loop"] : cues)}` : "your loop";
    return `${n}${more ? " more" : ""} suggestion${n > 1 ? "s are" : " is"} where ${where} already ${many ? "are" : "is"}`;
  }
  return { loops, short, folded };
})();
