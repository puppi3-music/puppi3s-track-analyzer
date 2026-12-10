// ---------- the Camelot wheel (docs/UX.md A7) ----------
// 24 keys round a clock: B (major) outside, A (minor) inside, so a key's neighbours are the ones it mixes with.
// Overview (docs/UX.md A7): shaded by how many tracks a key has. A click (or Enter) locks a key: the ones it mixes with
// stay, the rest fade; then an outlined one opens Tracks on just that key, "Show all" on everything that mixes, a faded
// one moves the lock, and the middle ("clear") or Esc lets go (the page never says "lock").
// ← → go round, ↑ ↓ change ring.
// The track panel: a small one by the facts, which jumps to a full one in "Mixes well with" (mixWheel, locked to the
// track's key; gridcheck.js fills it).
// Every notation (View → Keys) is the same wheel: data-wheel stays the Camelot code, the labels are the notation's,
// and it turns so its own 1 sits at one o'clock (Musical: C major at the top, as a circle of fifths is drawn).
const WHEEL_R = { A: [56, 103], B: [106, 157] };  // each ring's inner and outer edge; the box is 320 wide
const wheelKey = k => { const m = String(k || "").trim().toUpperCase().match(/^(1[0-2]|[1-9])([AB])$/); return m ? m[1] + m[2] : null; };
const wheelDeg = key => (parseInt(key) + ({ camelot: 0, open: 5, musical: 4 }[KEYNOTE] ?? 0)) * 30;  // where a key sits, round from the top
const wheelAt = (r, deg) => { const a = deg * Math.PI / 180; return `${(160 + r * Math.sin(a)).toFixed(1)} ${(160 - r * Math.cos(a)).toFixed(1)}`; };
function wheelSector(key) {
  const d = wheelDeg(key), [r0, r1] = WHEEL_R[key.at(-1)], gap = r => 90 / r, a = r => d - 15 + gap(r), b = r => d + 15 - gap(r);  // the same gap all along
  return `M${wheelAt(r0, a(r0))}L${wheelAt(r1, a(r1))}A${r1} ${r1} 0 0 1 ${wheelAt(r1, b(r1))}L${wheelAt(r0, b(r0))}A${r0} ${r0} 0 0 0 ${wheelAt(r0, a(r0))}Z`;
}
const WHEEL_KEYS = ["B", "A"].flatMap(l => Array.from({ length: 12 }, (_, i) => `${i + 1}${l}`));
const wheelHref = (k, mixes = true) => `#tracks?q=${encodeURIComponent(`key:${keyName(k)}${mixes ? "~" : ""}`)}`;
// the keys' names, spelled as the analysis spells them; in Musical the wheel's labels already are, so the Camelot
// code goes under them instead
const WHEEL_NAMES = Object.fromEntries(WHEEL_KEYS.map(k => [k, keyName(k, "musical", true)]));
const wheelName = k => KEYNOTE === "musical" ? `Camelot ${k}` : WHEEL_NAMES[k];
// the rings, as the notation names them
const wheelRings = () => ({ camelot: "B (major) outside, A (minor) inside", open: "d (major) outside, m (minor) inside", musical: "Major keys outside, minor inside" })[KEYNOTE];
const keyList = ks => ks.map(k => keyName(k)).join(", ");
// under a wheel: what the blue means (not "brighter": more is darker in the light theme), and what the outlines mean
const wheelScale = what => `<div class="wscale small muted">fewer<i aria-hidden="true">${[1, 3, 5, 7, 8, 10].map(h => `<b style="background:var(--h${h})"></b>`).join("")}</i>more ${what}</div>`;
const wheelLegend = () => `<span class="wkey">${[["near", "mixes smoothly"], ["also", "bigger change"]].map(([c, say]) => `<span><svg aria-hidden="true"><rect class="${c}" x="2" y="2" width="18" height="10" rx="2"/></svg>${say}</span>`).join("")}</span>`;
function keyWheel(counts) {  // { "8A": 12, … }
  const n = {}; let total = 0;
  for (const [k, v] of Object.entries(counts)) { const w = wheelKey(k); if (w) { n[w] = (n[w] || 0) + v; total += v; } }
  if (!total) return `<div class="dim">Nothing yet.</div>`;
  return wheelSvg(n, `Keys on the ${KEYNOTE === "musical" ? "circle of fifths" : `${KEYNOTES[KEYNOTE]} wheel`}: ← → go round, ↑ ↓ change ring`, S.wheelLock || WHEEL_KEYS.reduce((a, k) => (n[k] || 0) > (n[a] || 0) ? k : a))
    + wheelScale("of your tracks") + `<div class="lockline" aria-live="polite"></div>`;
}
const wheelSum = (n, keys) => keys.reduce((a, k) => a + (n[k] || 0), 0);
function wheelSvg(n, label, first) {  // n: { "8A": 12 }; first: the key Tab lands on
  const max = Math.max(1, ...Object.values(n)), total = wheelSum(n, WHEEL_KEYS);
  return `<svg class="wheel" viewBox="0 0 320 320" role="group" aria-label="${label}" data-total="${total}">${WHEEL_KEYS.map(k => {
    const c = n[k] || 0, step = c ? Math.max(1, Math.round(c / max * 10)) : 0, mixes = wheelSum(n, camelotNeighbours(k)), [x, y] = wheelAt((WHEEL_R[k.at(-1)][0] + WHEEL_R[k.at(-1)][1]) / 2, wheelDeg(k)).split(" ");
    return `<a href="${wheelHref(k)}" data-wheel="${k}" data-mixes="${mixes}" class="w${step}" tabindex="${k === first ? 0 : -1}" aria-label="${keyName(k)}, ${wheelName(k)}: ${plural(c, "track")}; ${mixes} mix with it; a bigger change: ${keyList(camelotAlso(k))}"><path d="${wheelSector(k)}"/><text x="${x}" y="${y}" dy="${c ? -1 : 5}" class="wl">${keyName(k)}</text>${c ? `<text x="${x}" y="${y}" dy="13" class="wn">${c}</text>` : ""}</a>`;
  }).join("")}<g class="rings" aria-hidden="true"></g><g class="mid" aria-hidden="true"><circle cx="160" cy="160" r="52"/><text x="160" y="160" dy="-2" class="wc">${total}</text><text x="160" y="160" dy="16" class="wn">with a key</text><text x="160" y="160" dy="36" class="wx"></text><text x="160" y="160" class="wk"></text></g></svg>`;
}
function wheelMid(svg, big, small) {  // the middle's words (big: a key's Camelot code or a count); a key's name goes under it
  const g = svg.querySelector(".mid"), name = WHEEL_NAMES[big] ? wheelName(big) : "";
  for (const [c, v] of [["wc", WHEEL_NAMES[big] ? keyName(big) : big], ["wn", small], ["wk", name]]) g.querySelector(`.${c}`).textContent = v;
  g.classList.toggle("named", !!name);
}
const wheelWorks = k => [...camelotNeighbours(k), ...camelotAlso(k)];
// key: what the wheel is locked to (null: nothing); sel: the key picked out of its outlined ones; mid: what a click on
// the middle does (none: it can't be clicked). The rings go over every key, so no neighbour covers them
function wheelLock(svg, key, { sel = null, big, small, mid = "" }) {
  const near = key ? camelotNeighbours(key) : [], also = key ? camelotAlso(key) : [];
  svg.classList.toggle("locked", !!key);
  svg.querySelectorAll("a").forEach(a => {
    const k = a.dataset.wheel, on = near.includes(k) || also.includes(k);
    a.classList.toggle("near", near.includes(k)); a.classList.toggle("also", also.includes(k)); a.classList.toggle("off", !!key && !on);
    a.setAttribute("href", wheelHref(k, !(key && on)));  // in a new tab: what a click would show
    if (k === (sel || key)) a.setAttribute("aria-current", "true"); else a.removeAttribute("aria-current");
  });
  svg.querySelector(".rings").innerHTML = (key ? `<path class="rm" d="${wheelSector(key)}"/>` : "") + (sel ? `<path class="r0" d="${wheelSector(sel)}"/><path class="r1" d="${wheelSector(sel)}"/>` : "");
  const g = svg.querySelector(".mid"), had = g === document.activeElement && g.matches(":focus-visible");
  wheelMid(svg, big, small); g.querySelector(".wx").textContent = mid.toLowerCase(); g.classList.toggle("can", !!mid);
  for (const [k, v] of [["role", "button"], ["tabindex", "0"], ["aria-label", mid]]) if (mid) g.setAttribute(k, v); else g.removeAttribute(k);
  if (mid) g.removeAttribute("aria-hidden"); else { g.setAttribute("aria-hidden", "true"); if (g === document.activeElement) g.blur(); if (had) svg.querySelector('a[tabindex="0"]')?.focus(); }
}
// Overview's lock, kept while the page is open (so Tracks and back finds it): draws S.wheelLock
function wheelOverview() {
  const svg = document.querySelector("#main .wheel"), line = document.querySelector("#main .lockline"); if (!svg || !line) return;
  const k = S.wheelLock, n = k && +svg.querySelector(`[data-wheel="${k}"]`).dataset.mixes;
  wheelLock(svg, k, { big: k || svg.dataset.total, small: k ? `${n} mix with it` : "with a key", mid: k ? "Clear" : "" });
  line.innerHTML = k ? `<div class="small muted">${wheelLegend()}<br>Click one to see just that key${n ? ` or <button class="linkish" data-lockall>show all ${n}</button>` : ""}.</div>`
    : `<div class="small muted">${wheelRings()}.<br>Click a key to see what mixes with it.</div>`;
}
function wheelUnlock() { S.wheelLock = null; wheelOverview(); }
// the key under the mouse or the focus: the ones it mixes with outlined, their tracks counted in the middle; a dashed
// outline on the ones that are a bigger change, not counted
function wheelShow(svg, a) {
  const near = a ? camelotNeighbours(a.dataset.wheel) : [], also = a ? camelotAlso(a.dataset.wheel) : [];
  svg.querySelectorAll("a").forEach(x => { x.classList.toggle("near", near.includes(x.dataset.wheel)); x.classList.toggle("also", also.includes(x.dataset.wheel)); });
  wheelMid(svg, a ? a.dataset.wheel : svg.dataset.total, a ? `${a.dataset.mixes} mix with it` : "with a key");
}
for (const on of ["mouseover", "focusin"]) document.addEventListener(on, e => { const a = e.target.closest?.(".wheel:not(.locked) a"); if (a) wheelShow(a.closest("svg"), a); });
for (const off of ["mouseout", "focusout"]) document.addEventListener(off, e => {
  const svg = e.target.closest?.(".wheel:not(.locked)"); if (!svg) return;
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
}, true);  // before the panel's own ← → (a bar back or forward)
document.addEventListener("keydown", e => {  // the middle is a button: before Space plays the open track
  const g = e.target.closest?.(".wheel .mid.can"); if (!g || (e.key !== "Enter" && e.key !== " ")) return;
  e.preventDefault(); if (!e.repeat) g.dispatchEvent(new MouseEvent("click", { bubbles: true }));
}, true);
document.addEventListener("keydown", e => {  // on document: the panel's own Esc (on the window) comes after, and closes it first
  if (e.key !== "Escape" || e.defaultPrevented || !S.wheelLock || S.page !== "overview" || overlayOpen() || panelOpen() || e.target.closest?.("input, textarea, select")) return;
  wheelUnlock();
});
document.addEventListener("click", e => {
  if (e.metaKey || e.ctrlKey || e.shiftKey) return;  // a new tab gets the address
  const x = q => e.target.closest?.(q), a = x("[data-wheel]");
  if (x("[data-lockall]")) return showTracks({ key: S.wheelLock, harmonic: true });  // the key and the ones it mixes with: the count on the button
  if (x("#mixwheel")) return;  // the panel's full wheel: gridcheck.js
  if (x(".wheel .mid.can")) return wheelUnlock();
  if (!a) return;
  e.preventDefault();
  if (a.matches(".miniwheel")) return wheelJump(e.detail === 0);
  if (e.detail > 1) return;  // a double click only locks
  const k = a.dataset.wheel, lock = S.wheelLock;
  if (lock && wheelWorks(lock).includes(k)) return showTracks({ key: k });
  S.wheelLock = k; a.closest("svg").querySelectorAll("a").forEach(x => x.setAttribute("tabindex", x === a ? 0 : -1)); wheelOverview();
});
// the small wheel: to the full one, its section opened. From the keyboard, the focus goes there too
function wheelJump(byKey) {
  const f = document.querySelector('#drawer [data-fold="mixes"]'), w = document.querySelector("#mixwheel"); if (!f) return;
  f.open = true; f.style.scrollMarginTop = `${document.querySelector("#drawer .drawer-head").offsetHeight}px`;  // clear of the panel's head, taller with a long name
  f.scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth", block: "start" });
  if (w) { w.classList.remove("jump"); void w.offsetWidth; w.classList.add("jump"); }
  if (byKey) w?.querySelector('a[tabindex="0"]')?.focus({ preventScroll: true });
}
function miniWheel(key) {  // the track panel's
  const k = wheelKey(key); if (!k) return "";
  const near = camelotNeighbours(k).slice(1), also = camelotAlso(k), rest = WHEEL_KEYS.filter(x => x !== k && !near.includes(x) && !also.includes(x)), say = keyList(near), me = keyName(k);
  return `<a class="miniwheel" href="${wheelHref(k)}" data-wheel="${k}" aria-label="${me} mixes smoothly with ${say}; a bigger change: ${keyList(also)}. Go to the full wheel" data-tip="${me} mixes smoothly with ${say}. ${keyList(also)} are a bigger change (the dashed outline). Click for the full wheel"><svg viewBox="0 0 320 320" aria-hidden="true">${[[rest, ""], [also, "also"], [near, "near"], [[k], "me"]].map(([ks, c]) =>  // the strongest outline drawn last
    ks.map(x => `<path d="${wheelSector(x)}" class="${c}"/>`).join("")).join("")}<text x="160" y="160">${me}</text></svg><span>mixes with<br>${near.map(x => keyName(x)).join(" · ")}</span></a>`;
}
