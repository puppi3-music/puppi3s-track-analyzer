// ---------- the key by ear: a soft chord in the DJ app's key or ours over a loop of the track ----------
// KEYCHECK is pure (tests: web-tests/keycheck.test.mjs; keyParts, keyName and camelotNeighbours are query.js's):
// notes(key) → the key's seven notes; chord(key, root) → the notes to play, in Hz; hint(a, b) → what to listen for
// between two keys; spots(c) → where to listen (c: /api/cues), breakdowns first.
const KEYCHECK = (() => {
  const LETTERS = "CDEFGAB", NATURAL = [0, 2, 4, 5, 7, 9, 11], STEPS = { A: [0, 2, 3, 5, 7, 8, 10], B: [0, 2, 4, 5, 7, 9, 11] };
  const PLAIN = { Cb: "B", Fb: "E", "E#": "F", "B#": "C" };  // as a keyboard names them
  function notes(key) {  // [{ pc, name }], from the root up, each its own letter (E major: G#, not Ab)
    const [, mode] = keyParts(key), name = keyName(key, "musical").replace(/m$/, ""), l = LETTERS.indexOf(name[0]);
    const root = NATURAL[l] + (name[1] === "#" ? 1 : name[1] === "b" ? -1 : 0) + 12;
    return STEPS[mode].map((s, i) => {
      const pc = (root + s) % 12, at = (l + i) % 7, off = (pc - NATURAL[at] + 18) % 12 - 6, n = LETTERS[at] + (off > 0 ? "#".repeat(off) : "b".repeat(-off));
      return { pc, name: PLAIN[n] || n };
    });
  }
  const hz = (pc, octave) => 440 * 2 ** ((pc - 9) / 12 + octave - 4);
  // every key's chord in the same octaves, so switching keys changes the notes and not the height
  const chord = (key, root = false) => { const n = notes(key); return root ? [hz(n[0].pc, 3), hz(n[0].pc, 4)] : [hz(n[0].pc, 3), ...[0, 2, 4].map(i => hz(n[i].pc, 4))]; };
  function hint(a, b) {
    const x = notes(a), y = notes(b), only = (p, q) => p.filter(n => !q.some(m => m.pc === n.pc)), dx = only(x, y), dy = only(y, x);
    const mix = camelotNeighbours(a).includes(keyParts(b).join("")) ? " They mix either way." : "", gap = (x[0].pc - y[0].pc + 12) % 12;
    if (a === b) return "";
    if (!dx.length) return `The same notes with a different home: listen for the note the bass settles on, ${x[0].name} or ${y[0].name}.${mix}`;
    if (!gap) return `The same root, ${x[0].name}, so listen with the chord: ${x[2].name} in it makes ${keyName(a)}, ${y[2].name} makes ${keyName(b)}.`;
    if (dx.length === 1) return `Only one note differs: ${dx[0].name} in ${keyName(a)}, ${dy[0].name} in ${keyName(b)}.${mix}`;
    if (gap === 1 || gap === 11) return "A semitone apart: the wrong one should clash clearly. If both sound off, the track may be tuned between two notes.";
    return `They share ${7 - dx.length} of 7 notes: the wrong one should ${dx.length > 3 ? "clash clearly" : "rub on some notes"}.`;
  }
  const BARS = 8, KICK = 3, KICK_ANY = 6, QUIET = -16, MOST = 3;  // kick: dB per bar (cues.rs); loudness: dB under the loudest bars
  const mean = l => l.reduce((s, v) => s + v, 0) / l.length;
  const spot = (c, bar, kind) => { const n = Math.min(BARS, c.bars), i = Math.max(0, Math.min(bar, c.bars - n)), a = c.first_bar_s + i * c.bar_seconds; return { a, b: a + n * c.bar_seconds, bar: i, kind }; };
  function spots(c) {  // up to three stretches without a kick, loudest (fullest) first; then the fullest groove, for its bassline
    const k = c?.kick || [], l = c?.loudness || [], n = Math.min(k.length, l.length, c?.bars || 0), all = [];
    for (let i = ((c?.grid_bar || 0) % 4 + 4) % 4; i + BARS <= n; i += 4) {
      const ks = k.slice(i, i + BARS), ls = l.slice(i, i + BARS);
      all.push({ i, kick: mean(ks), top: Math.max(...ks), loud: mean(ls), low: Math.min(...ls) });
    }
    const calm = [], away = w => calm.every(x => Math.abs(x.i - w.i) >= 2 * BARS);
    for (const w of all.filter(w => w.kick < KICK && w.top < KICK_ANY && w.loud > QUIET && w.low > QUIET - 8).sort((x, y) => y.loud - x.loud || x.i - y.i)) if (calm.length < MOST && away(w)) calm.push(w);
    const full = all.filter(w => w.kick >= KICK).sort((x, y) => y.loud - x.loud || x.i - y.i)[0];
    return [...calm.map(w => spot(c, w.i, "No kick")), ...(full ? [spot(c, full.i, "Full groove")] : [])];
  }
  const here = (c, t) => spot(c, Math.floor((t - c.first_bar_s) / c.bar_seconds + 1e-6), "Your spot");
  return { notes, chord, hint, spots, here };
})();

// The chord: sounds only over the loop it was asked for, so whatever else plays or stops (a pad, a jump, another
// track) ends it. Keys switch with a short crossfade while the music runs on: that's the comparison.
const TONE = { key: null, root: false, path: null, loop: null, now: null, out: null };
const toneOn = () => !!(TONE.key && DECK.src && DECK.loop && DECK.path === TONE.path && Math.abs(DECK.loop[0] - TONE.loop[0]) < 0.01 && Math.abs(DECK.loop[1] - TONE.loop[1]) < 0.01);
function toneVolume() {  // 0–1, remembered between visits
  if (TONE.vol === undefined) { let v = NaN; try { v = parseFloat(localStorage.getItem("ta-tone")); } catch (e) {} TONE.vol = v >= 0 && v <= 1 ? v : 0.5; }
  return TONE.vol;
}
const toneGain = () => 0.5 * toneVolume();
function toneSync() {  // what should sound now, from deckClick (the music started or stopped) and the row's buttons
  const want = toneOn() ? `${TONE.key}|${TONE.root}` : null; if (want === TONE.now) return;
  TONE.now = want; const at = DECK.ctx.currentTime, old = TONE.out; TONE.out = null;
  if (old) { old.g.gain.cancelScheduledValues(at); old.g.gain.setTargetAtTime(0, at, 0.03); old.os.forEach(o => o.stop(at + 0.25)); }
  if (!want) return;
  const g = DECK.ctx.createGain(), f = DECK.ctx.createBiquadFilter(), hz = KEYCHECK.chord(TONE.key, TONE.root);
  f.type = "lowpass"; f.frequency.value = 1400; f.connect(g); g.connect(DECK.gain);
  g.gain.setValueAtTime(0, at); g.gain.setTargetAtTime(toneGain(), at, 0.04);
  TONE.out = { g, os: hz.map(h => { const o = DECK.ctx.createOscillator(), v = DECK.ctx.createGain(); o.type = "sawtooth"; o.frequency.value = h; v.gain.value = 1 / Math.sqrt(hz.length); o.connect(v); v.connect(f); o.start(at); return o; }) };
}

// The Key line of the panel's Corrections (corrections.js): the two keys, opened the chords to judge them by and the choice.
// Open, it stays open from track to track (J / K through the "Key unsure" list). Decided, it's a line with Take back (`again`:
// the track whose decided line was opened to listen once more). A choice waits in the changes tray like any other.
const KEYROW = { open: false, again: null, path: null, spots: [], at: 0, other: "" };
const keysDiffer = t => !SNAP && t.type === "track" && !!keyParts(t.traktor_camelot) && !!keyParts(t.camelot) && t.traktor_camelot !== t.camelot;
const keyRowOpen = (t, state) => state === "todo" || state === "quiet" ? KEYROW.open : KEYROW.again === t.path;
function keySay(t, state) {  // the line itself
  const a = esc(keyName(t.traktor_camelot)), b = esc(keyName(t.camelot)), k = esc(keyName(t.key_pick));
  if (state === "todo" || state === "quiet") return `<span class="say">${DJ()} says <b>${a}</b>, ours is <b>${b}</b></span>`;
  if (state === "waits") return `<span class="chip good">✓ ${k} chosen, not in ${DJ()} yet</span> <span class="muted say">${DJ()} has ${a}${t.key_pick === t.camelot ? "" : `, ours is ${b}`}</span>`;
  return t.key_pick === t.traktor_camelot ? `<span class="chip good">✓ ${k} is right</span> <span class="muted say">${t.camelot === t.key_pick ? "" : `ours is ${b}`}</span>`
    : `<span class="chip good">✓ ${k} used here</span> <span class="muted say">${DJ()} keeps ${a}</span>`;
}
function renderKeyRow(t, c, state) {
  const a = t.traktor_camelot, b = t.camelot, long = k => KEYNOTE === "musical" ? "" : ` <span class="dim">${esc(keyName(k, "musical", true))}</span>`;
  const open = keyRowOpen(t, state), differ = keysDiffer(t), decided = state === "waits" || state === "done";
  const head = `<div class="gridpart small"><b>Key</b> ${keySay(t, state)}${decided ? `<button type="button" class="mini" id="kr-back" data-tip="Not sure after all: the track has its key to decide again">Take back</button>` : ""}${differ ?
    `<button type="button" class="mini" id="kr-open" aria-expanded="${open}" aria-controls="kr-body" data-tip="Hear each key as a chord over a loop of the track, and judge by ear">${open ? "Close" : decided ? "Listen again" : "Check by ear"}</button>` : ""}<span id="kr-msg" class="small" style="color:var(--bad)" role="status"></span></div>`;
  if (!open || !differ) return head;
  const btn = (k, who) => `<button type="button" class="tonebtn" data-tone="${k}" aria-pressed="false"><span class="tone-i" aria-hidden="true">▶</span> ${who}<b>${esc(keyName(k))}</b>${long(k)}</button>`;
  const play = !c?.wave || !c.bars ? `<div class="gridpart small dim">The chords can play once this track has been listened to for its cues.</div>` : `
    <div class="small muted">${esc(KEYCHECK.hint(a, b))}</div>
    <div class="gridpart small">${btn(a, `${DJ()} `)}${btn(b, "Ours ")}${otherKeys(a, b)}${KEYROW.other ? btn(KEYROW.other, "") : ""}</div>
    <div class="gridpart small"><span class="seg-toggle" role="group" aria-label="What plays"><button type="button" data-toneroot="" class="${TONE.root ? "" : "on"}" aria-pressed="${!TONE.root}" data-tip="The key's chord: tells major from minor">Chord</button><button type="button" data-toneroot="1" class="${TONE.root ? "on" : ""}" aria-pressed="${TONE.root}" data-tip="Only the key's home note: the track should sound settled on it">Root note</button></span>
      <label class="inline">over <select id="kr-at" data-tip="Eight bars, looped. Chords are easiest to judge where there's no kick; the full groove has the bassline">${KEYROW.spots.map((s, i) => `<option value="${i}"${i === KEYROW.at ? " selected" : ""}>${s.kind} · ${mmss(s.a)}</option>`).join("")}</select></label>
      <button type="button" class="mini" id="kr-here" data-tip="Loops the eight bars from the playhead: click the waveform first to choose the place">Loop from the playhead</button>
      <label class="vol" data-tip="How loud the chord is against the track">Chord volume <input type="range" id="kr-vol" min="0" max="100" step="1" value="${Math.round(toneVolume() * 100)}"></label></div>`;
  return `${head}<div id="kr-body" class="keybody">${play}${canEdit(t) ? renderKeyPicks(t, !!c?.wave && !!c.bars) : ""}</div>`;
}
const otherKeys = (a, b) => `<select id="kr-other" aria-label="Another key" data-tip="Neither sounds right: try any other key"><option value="">Another key…</option>${
  keysInOrder().filter(k => k !== a && k !== b).map(k => `<option value="${k}"${k === KEYROW.other ? " selected" : ""}>${esc(keyName(k))}${KEYNOTE === "musical" ? "" : ` · ${esc(keyName(k, "musical", true))}`}</option>`).join("")}</select>`;
function renderKeyPicks(t, plays) {  // without chords to play, the list of keys is here
  const a = t.traktor_camelot, b = t.camelot, o = KEYROW.other, where = DJ() === "Rekordbox" ? "used here; Rekordbox keeps its own" : `goes into ${DJ()} with your next write`;
  const pick = (k, text, tip) => `<button type="button" data-keypick="${k}" aria-pressed="${t.key_pick === k}" data-tip="${esc(tip)}">${t.key_pick === k ? "✓ " : ""}${text}</button>`;
  return `<div class="gridpart small keypicks" role="group" aria-label="Which key is right">${pick(a, `${DJ()}'s is right`, `Keep ${keyName(a)}: the track leaves the Key unsure list, unless its key changes in ${DJ()}`)}${pick(b, `Use ours, ${esc(keyName(b))}`, `${keyName(b)} ${where}`)}${
    plays ? "" : otherKeys(a, b)}${o ? pick(o, `Neither: use ${esc(keyName(o))}`, `${keyName(o)} ${where}`) : plays ? `<button type="button" id="kr-neither" data-tip="Pick another key above and hear it first">Neither: pick a key…</button>` : ""}</div>`;
}
function toneKey(key) {  // the key's button: start it over the loop, switch to it, or pause
  const s = KEYROW.spots[KEYROW.at], path = DECK.path, loop = [s.a, s.b];
  const same = TONE.path === path && TONE.loop && TONE.loop[0] === s.a && TONE.loop[1] === s.b;
  if (same && TONE.key === key && (toneOn() || DECK.waiting)) return deckToggle();
  const running = same && (toneOn() || (DECK.waiting && DECK.loop));
  Object.assign(TONE, { key, path, loop });
  if (CLICK.on) { CLICK.on = false; const tick = DECK.box?.querySelector("#dk-click"); if (tick) tick.checked = false; }  // the click would get in the way
  if (running) { deckClick(); deckUi(); } else deckSeek(s.a, true, loop);
}
async function keyDecide(box, t, key) {  // the choice (null: taken back); the panel, the list and the tray follow
  if (toneOn()) deckToggle();
  try { await postJSON("/api/key/decide", { path: t.path, key }); }
  catch (e) { const m = box.querySelector("#kr-msg"); if (m) m.textContent = forPage(e.message); return; }
  KEYROW.again = null; S.tracks = {}; trayDraw();
  await reopen(t.path); reloadList();
  if (panelPath() === t.path) $("#cuebox")?.querySelector(key ? "#kr-back" : "#kr-open")?.focus({ preventScroll: true });
}
// "Mixes well with" goes by the DJ app's key: said there while it's in doubt and the two keys don't mix
const keyDoubt = t => !canEdit(t) || !keysDiffer(t) || !CHECKS.key(t) ? "" : `<div class="gridpart small keydoubt"><span class="say">The key is unsure: ${DJ()} says <b>${esc(keyName(t.traktor_camelot))}</b> (used here), ours is <b>${esc(keyName(t.camelot))}</b></span><button type="button" class="mini" id="sg-key">Check the key</button></div>`;
function keyRowShow(box) {  // the Key line opened and in view
  KEYROW.open = true; if (box._corr) drawCorr(box);
  const row = box._corrRows?.key; if (!row?.isConnected) return;
  row.scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth", block: "center" });
  (row.querySelector("[data-tone]") || row.querySelector("#kr-open"))?.focus({ preventScroll: true });
}
function drawKeyRow(box, row, state) {  // from drawCorr, and its own buttons
  const t = box._keyT, c = box._c; box._keyState = state;
  if (KEYROW.path !== t.path) Object.assign(KEYROW, { path: t.path, spots: [], at: 0, other: t.key_pick && t.key_pick !== t.traktor_camelot && t.key_pick !== t.camelot ? t.key_pick : "" });
  if (c?.wave && c.bars && !KEYROW.spots.length) { KEYROW.spots = KEYCHECK.spots(c); if (!KEYROW.spots.length) KEYROW.spots = [KEYCHECK.here(c, c.first_bar_s + c.bars / 2 * c.bar_seconds)]; }
  if (!corrFill(row, renderKeyRow(t, c, state))) return;
  const q = s => row.querySelector(s), again = sel => { drawKeyRow(box, row, state); if (sel) q(sel)?.focus(); };
  q("#kr-open")?.addEventListener("click", () => {
    const on = !keyRowOpen(t, state); if (!on && toneOn()) deckToggle();
    if (state === "todo" || state === "quiet") KEYROW.open = on; else KEYROW.again = on ? t.path : null;
    again("#kr-open");
    if (on) row.scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth", block: "nearest" });
  });
  q("#kr-back")?.addEventListener("click", () => keyDecide(box, t, null));
  row.querySelectorAll("[data-keypick]").forEach(b => b.onclick = () => keyDecide(box, t, b.dataset.keypick));
  q("#kr-neither")?.addEventListener("click", () => { const s = q("#kr-other"); s.focus(); try { s.showPicker(); } catch (e) {} });
  row.querySelectorAll("[data-tone]").forEach(b => b.onclick = () => toneKey(b.dataset.tone));
  row.querySelectorAll("[data-toneroot]").forEach(b => b.onclick = () => { TONE.root = !!b.dataset.toneroot; if (DECK.ctx) toneSync(); again(`[data-toneroot="${b.dataset.toneroot}"]`); });
  q("#kr-other")?.addEventListener("change", e => { KEYROW.other = e.target.value; again("#kr-other"); if (KEYROW.other && c?.wave && c.bars && !(toneOn() && TONE.key === KEYROW.other)) toneKey(KEYROW.other); });
  const move = i => { KEYROW.at = i; if (toneOn()) toneKey(TONE.key); };
  q("#kr-at")?.addEventListener("change", e => move(+e.target.value));
  q("#kr-here")?.addEventListener("click", () => {
    const s = KEYCHECK.here(c, deckTime()), i = KEYROW.spots.findIndex(x => x.kind === "Your spot"); if (i >= 0) KEYROW.spots[i] = s; else KEYROW.spots.push(s);
    KEYROW.at = i >= 0 ? i : KEYROW.spots.length - 1; again("#kr-here"); toneKey(TONE.path === t.path && TONE.key || t.traktor_camelot);
  });
  q("#kr-vol")?.addEventListener("input", e => {
    TONE.vol = +e.target.value / 100; if (TONE.out) TONE.out.g.gain.setTargetAtTime(toneGain(), DECK.ctx.currentTime, 0.03);
    try { localStorage.setItem("ta-tone", String(TONE.vol)); } catch (err) {}
  });
  toneUi(box);
}
function toneUi(box) {  // from deckUi, every frame while playing: write only what changed
  box.querySelectorAll("[data-tone]").forEach(b => {
    const on = toneOn() && TONE.key === b.dataset.tone; if ((b.getAttribute("aria-pressed") === "true") === on) return;
    b.setAttribute("aria-pressed", String(on)); b.classList.toggle("on", on); b.querySelector(".tone-i").textContent = on ? "⏸" : "▶";
  });
}
