// ---------- the panel's Corrections: what this track has to decide, one line each, under the waveform ----------
// CORRECT is pure (tests: web-tests/corrections.test.mjs). items(x) → [{ id, state }] in the order shown: "todo" (to decide),
// "waits" (decided, not in the DJ app yet), "done" (decided, nothing to write) or "quiet" (a reading, nothing to decide).
// Any todo or waits makes the Corrections box; the others are plain lines under it, so a track with nothing to decide has no box.
const CORRECT = (() => {
  const key = (t, unsure) => t.key_pick ? (t.key_set ? "waits" : "done") : unsure ? "todo" : "quiet";
  const grid = g => !g ? "quiet" : g.approved != null ? "waits" : g.state === "off" && !g.ignored ? "todo" : "quiet";
  function items({ t, g, differs, unsure, colour, fixes }) {  // g: /api/grid; differs: the two keys do; unsure: and they don't mix (TODO.key); colour: "todo" | "waits" | null; fixes: cue corrections not settled
    const out = [];
    if (differs || t.key_pick) out.push({ id: "key", state: key(t, unsure) });
    out.push({ id: "grid", state: grid(g) });
    if (colour) out.push({ id: "colour", state: colour });
    if (fixes) out.push({ id: "cues", state: "todo" });
    return out;
  }
  const boxed = l => l.filter(i => i.state === "todo" || i.state === "waits"), todo = l => l.filter(i => i.state === "todo").length;
  const title = l => [todo(l) && `${todo(l)} to decide`, boxed(l).length > todo(l) && `${boxed(l).length - todo(l)} ready to write`].filter(Boolean).join(" · ");
  return { items, boxed, title };
})();

// The colour review's mark on this track, when it's over the recolour threshold or marked already; the others stay beside the colour
const colourToDecide = t => SNAP || S.lib !== "native" || !t.colour_review || t.colour_set || t.colour_guess ? null : t.colour_review.marked ? "waits" : TODO.colour(t) ? "todo" : null;
const cueFixes = c => (c?.corrections || []).filter(f => !fixSettled(c, f)).length;
function corrRow(box, id) {  // each line is kept as an element (the beat grid's is box._gridRow), so a redraw leaves the focus where it is
  if (id === "grid") return box._gridRow;
  const rows = box._corrRows ??= {};
  if (!rows[id]) { const r = rows[id] = document.createElement("div"); r.className = "gridrow"; r.dataset.corr = id; }
  return rows[id];
}
const corrFill = (row, html) => row._html !== html && (row.innerHTML = row._html = html, true);  // true: drawn again, so bind it again
function drawCorr(box) {  // placed by drawCues under the waveform (box = #cuebox); again after a decision or once the grid is read
  const t = box._keyT, c = box._c; if (SNAP || !t) return;
  const wrap = box._corr ??= Object.assign(document.createElement("div"), { className: "corr", id: "corr", innerHTML: `<section class="corrbox" aria-label="Corrections" hidden><h4>Corrections <span class="small muted"></span></h4></section>` });
  const list = CORRECT.items({ t, g: box._grid, differs: keysDiffer(t), unsure: canEdit(t) && TODO.key(t), colour: colourToDecide(t), fixes: cueFixes(c) }).filter(i => i.id !== "grid" || box._gridRow);
  const inBox = CORRECT.boxed(list), card = wrap.firstElementChild;
  card.hidden = !inBox.length; setText(card.querySelector("h4 span"), CORRECT.title(list));
  const put = (parent, after, items) => {  // moved only when its place changed: moving a row takes the focus off it
    let at = after;
    for (const i of items) { const r = corrRow(box, i.id), next = at ? at.nextElementSibling : parent.firstElementChild; if (next !== r) at ? at.after(r) : parent.prepend(r); at = r; }
    while (at?.nextElementSibling) at.nextElementSibling.remove();
  };
  put(card, card.firstElementChild, inBox);
  put(wrap, card, list.filter(i => !inBox.includes(i)));
  for (const { id, state } of list) {
    const row = corrRow(box, id);
    if (id === "key") drawKeyRow(box, row, state);
    if (id === "colour" && corrFill(row, `<div class="gridpart small"><b>Colour</b> ${colour(t.traktor_color)} ${colourReview(t)}</div>`)) bindColourMarks(row, t);
    if (id === "cues") {
      const n = cueFixes(c);
      if (corrFill(row, `<div class="gridpart small"><b>Cues</b> <span class="muted say">${n} of your cues look${n === 1 ? "s" : ""} off the phrase</span><button type="button" class="mini" data-showfixes>Show ${n === 1 ? "it" : "them"}</button></div>`))
        row.querySelector("[data-showfixes]").onclick = () => { const f = box.querySelector("#fixes"); f?.scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth", block: "center" }); f?.querySelector("input")?.focus({ preventScroll: true }); };
    }
  }
  if (!list.some(i => i.id === "key")) KEYROW.again = null;
}
// The tray counted the list again (a write, an undo, a scan): the open track's key may be decided, written or back
function corrSync(list) {
  const box = $("#cuebox"), path = panelPath(), t = box?._keyT; if (!path || t?.path !== path || S.editing === path) return;
  const now = list.find(x => x.path === path), sig = x => JSON.stringify([x.traktor_camelot, x.camelot, x.key_pick, x.key_set]);
  if (now && sig(now) !== sig(t)) reopen(path);
}
function bindColourMarks(root, t) {  // the review's Approve, Keep and ✕, beside the colour or in Corrections
  root.querySelectorAll("[data-cmark]").forEach(b => b.onclick = async () => {
    const action = b.dataset.cmark || null;
    try {
      await postJSON("/api/colours/mark", { paths: [t.path], action });
      colourMarked([t.path], action);
      await reopen(t.path); redrawList();
    } catch (e) { b.parentElement.querySelector(".err")?.remove(); b.parentElement.insertAdjacentHTML("beforeend", ` <span class="small err" style="color:var(--bad)">${esc(e.message)}</span>`); }
  });
}
