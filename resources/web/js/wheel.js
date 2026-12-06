// ---------- the Camelot wheel (docs/UX.md A7) ----------
// 24 keys round a clock: B (major) outside, A (minor) inside, so a key's neighbours are the ones it mixes with.
// Overview: shaded by how many tracks a key has; a click (or Enter) shows the tracks that mix with it, ← → go round,
// ↑ ↓ change ring. The track panel: a small one with the track's key and the three it mixes with.
const WHEEL_R = { A: [56, 103], B: [106, 157] };  // each ring's inner and outer edge; the box is 320 wide
const wheelKey = k => { const m = String(k || "").trim().toUpperCase().match(/^(1[0-2]|[1-9])([AB])$/); return m ? m[1] + m[2] : null; };
const wheelAt = (r, deg) => { const a = deg * Math.PI / 180; return `${(160 + r * Math.sin(a)).toFixed(1)} ${(160 - r * Math.cos(a)).toFixed(1)}`; };
function wheelSector(key) {
  const n = parseInt(key), [r0, r1] = WHEEL_R[key.at(-1)], gap = r => 90 / r, a = r => n * 30 - 15 + gap(r), b = r => n * 30 + 15 - gap(r);  // the same gap all along
  return `M${wheelAt(r0, a(r0))}L${wheelAt(r1, a(r1))}A${r1} ${r1} 0 0 1 ${wheelAt(r1, b(r1))}L${wheelAt(r0, b(r0))}A${r0} ${r0} 0 0 0 ${wheelAt(r0, a(r0))}Z`;
}
const WHEEL_KEYS = ["B", "A"].flatMap(l => Array.from({ length: 12 }, (_, i) => `${i + 1}${l}`));
const wheelHref = k => `#tracks?q=${encodeURIComponent(`key:${k}~`)}`;
function keyWheel(counts) {  // { "8A": 12, … }
  const n = {}; let total = 0;
  for (const [k, v] of Object.entries(counts)) { const w = wheelKey(k); if (w) { n[w] = (n[w] || 0) + v; total += v; } }
  if (!total) return `<div class="dim">Nothing yet.</div>`;
  const max = Math.max(...Object.values(n)), first = WHEEL_KEYS.reduce((a, k) => (n[k] || 0) > (n[a] || 0) ? k : a);
  const mixes = k => camelotNeighbours(k).reduce((a, x) => a + (n[x] || 0), 0);
  return `<svg class="wheel" viewBox="0 0 320 320" role="group" aria-label="Keys on the Camelot wheel: ← → go round, ↑ ↓ change ring" data-total="${total}">${WHEEL_KEYS.map(k => {
    const c = n[k] || 0, step = c ? Math.max(1, Math.round(c / max * 10)) : 0, [x, y] = wheelAt((WHEEL_R[k.at(-1)][0] + WHEEL_R[k.at(-1)][1]) / 2, parseInt(k) * 30).split(" ");
    return `<a href="${wheelHref(k)}" data-wheel="${k}" data-mixes="${mixes(k)}" class="w${step}" tabindex="${k === first ? 0 : -1}" aria-label="${k}: ${plural(c, "track")}; ${mixes(k)} mix with it"><path d="${wheelSector(k)}"/><text x="${x}" y="${y}" dy="${c ? -1 : 5}" class="wl">${k}</text>${c ? `<text x="${x}" y="${y}" dy="13" class="wn">${c}</text>` : ""}</a>`;
  }).join("")}<g aria-hidden="true"><text x="160" y="160" dy="-2" class="wc">${total}</text><text x="160" y="160" dy="16" class="wn">with a key</text></g></svg>`;
}
// the key under the mouse or the focus: the ones it mixes with outlined, their tracks counted in the middle
function wheelShow(svg, a) {
  const near = a ? camelotNeighbours(a.dataset.wheel) : [];
  svg.querySelectorAll("a").forEach(x => x.classList.toggle("near", near.includes(x.dataset.wheel)));
  const [big, small] = svg.querySelectorAll("g text");
  big.textContent = a ? a.dataset.wheel : svg.dataset.total; small.textContent = a ? `${a.dataset.mixes} mix with it` : "with a key";
}
for (const on of ["mouseover", "focusin"]) document.addEventListener(on, e => { const a = e.target.closest?.(".wheel a"); if (a) wheelShow(a.closest("svg"), a); });
for (const off of ["mouseout", "focusout"]) document.addEventListener(off, e => {
  const svg = e.target.closest?.(".wheel"); if (!svg) return;
  const to = e.relatedTarget?.closest?.(".wheel a"); if (to) return;
  wheelShow(svg, svg.contains(document.activeElement) && off === "mouseout" ? document.activeElement.closest("a") : null);
});
document.addEventListener("keydown", e => {
  const a = e.target.closest?.(".wheel a"); if (!a || e.metaKey || e.ctrlKey || e.altKey) return;
  const n = parseInt(a.dataset.wheel), l = a.dataset.wheel.at(-1), w = x => (x + 11) % 12 + 1;
  const to = { ArrowRight: w(n + 1) + l, ArrowLeft: w(n - 1) + l, ArrowUp: n + "B", ArrowDown: n + "A" }[e.key];
  if (!to) return;
  e.preventDefault();
  const x = a.closest("svg").querySelector(`[data-wheel="${to}"]`); a.setAttribute("tabindex", -1); x.setAttribute("tabindex", 0); x.focus();
});
// Everything with the key or one it mixes with, so the count is the wheel's (a new tab gets the address instead)
document.addEventListener("click", e => {
  const a = e.target.closest?.("[data-wheel]"); if (!a || e.metaKey || e.ctrlKey || e.shiftKey) return;
  e.preventDefault(); if (PHONE.matches && panelOpen()) closeDrawer();
  showTracks({ key: a.dataset.wheel, harmonic: true });
});
function miniWheel(key) {  // the track panel's
  const k = wheelKey(key); if (!k) return "";
  const near = camelotNeighbours(k).slice(1), say = near.join(", ");
  return `<a class="miniwheel" href="${wheelHref(k)}" data-wheel="${k}" aria-label="${k} mixes with ${say}: show these tracks" data-tip="${k} mixes with ${say}. Click to show these tracks"><svg viewBox="0 0 320 320" aria-hidden="true">${WHEEL_KEYS.map(x =>
    `<path d="${wheelSector(x)}"${x === k ? ` class="me"` : near.includes(x) ? ` class="near"` : ""}/>`).join("")}<text x="160" y="160">${k}</text></svg><span>mixes with<br>${near.join(" · ")}</span></a>`;
}
