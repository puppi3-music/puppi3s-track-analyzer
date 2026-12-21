// The Hype page (resources/web/js/hype-colours-tempo.js) and what it shares with the other lists, on a made-up page:
// node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const read = n => fs.readFileSync(new URL(`../resources/web/js/${n}.js`, import.meta.url), "utf8");
const part = (n, from, to) => { const t = read(n), a = t.indexOf(from), b = t.indexOf(to, a); assert.ok(a >= 0 && b > a, `${n}: ${from}`); return t.slice(a, b); };
const plain = x => JSON.parse(JSON.stringify(x));  // a vm object, as one of this realm
const tick = () => new Promise(ok => setTimeout(ok, 5));

function page(more = {}) {
  const nothing = () => {}, els = {}, asked = [], focused = [];
  const el = () => ({ html: "", on: {}, dataset: {}, isConnected: true, checked: false, value: "", validity: { badInput: false }, attrs: {}, textContent: "",
    get innerHTML() { return this.html; }, set innerHTML(h) { this.html = h; }, contains: () => false, querySelector: () => null, querySelectorAll: () => [],
    addEventListener(e, f) { (this.on[e] ||= []).push(f); }, fire(...es) { for (const e of es) for (const f of this.on[e] || []) f({ target: this }); },
    setAttribute(k, v) { this.attrs[k] = v; }, removeAttribute(k) { delete this.attrs[k]; } });
  const $ = s => els[s] ||= el();
  const main = Object.assign(el(), { querySelectorAll: () => ["#h-colour", "#h-bpm", "#h-tol", "#h-key", "#h-gems", "#h-least"].map($) });
  const box = vm.createContext({ console, $, document: { activeElement: null, addEventListener: nothing, querySelector: () => null, querySelectorAll: () => [] }, localStorage: { getItem: () => null },
    S: { page: "hype", lib: "native", routeId: 1, tracks: {} }, SNAP: null, SIMPLE: () => false, FOLDS: new Set(), CARD_COLS: [], COLOURS: ["Red", "Orange", "Yellow", "Green", "Blue", "Violet", "Magenta"],
    SORTS: { track: t => t.title, key: t => t.mix_camelot }, TRACKS_GROUPS: [], trackCols: () => ({ lufs: { h: "Loudness", sort: r => r.tr?.lufs } }), colHead: c => c.h, trackName: t => t.title,
    esc: x => String(x ?? ""), fmt: String, DJ: () => "Traktor", hypeBadge: String, colour: c => `[${c}]`, guessMark: () => "GUESSED", skeleton: () => "", errBox: e => `ERR ${e.message}`,
    empty: t => t, toSetup: () => "", panelOpen: () => false, wireColHead: nothing, joinTracks: nothing, getTracks: async () => [], viewBehind: () => "", openTrack: nothing,
    colSort: (spec, rows) => rows, colTable: (spec, rows) => rows.map(r => `<${r.path}>`).join(""),
    api: async (path, q) => { asked.push(q); return answer(); }, ...more });
  let list = [{ path: "a", hype: 9 }], answer = () => ({ scored: 2, matches: list.length, filters: ["none"], order: "most hype first", tracks: list.map(t => ({ ...t })) });
  const run = code => vm.runInContext(code, box);
  run(part("query", "// ---------- key notation", "function camelotNeighbours"));  // keys as View → Keys names them
  run(part("query", "function camelotNeighbours", "// the keys a step further"));
  run(part("core", "function snapHype", "function snapApi"));
  run(part("core", "function stepRow", "const KEY_LIST"));
  run(part("jobs-update", "function reloadList", "// Reanalyse (the track panel"));
  run(part("hype-colours-tempo", "// ---------- hype", "// ---------- colours"));
  box.main = main;
  return { box, run, $, asked, focused, set list(l) { list = l; }, set answer(f) { answer = f; } };
}
const html = p => p.$("#hres").html;

test("an edit, an undo or a job: the list is read again and drawn in place", async () => {
  const p = page();
  await p.run("pageHype(main)"); await tick();
  assert.match(html(p), /<a>/);
  p.list = [{ path: "b", hype: 3 }, { path: "a", hype: 2 }];
  p.run("reloadList()"); await tick();
  assert.match(html(p), /<b><a>/);
  // one that fails leaves the list as it is, and the next one works
  p.answer = () => { throw new Error("gone"); };
  p.run("reloadList()"); await tick();
  assert.match(html(p), /<b><a>/);
  // a filter change that fails says so
  p.$("#h-least").fire("input", "change"); await tick();
  assert.equal(html(p), "ERR gone");
  // another tab: nothing is asked
  const n = p.asked.length;
  p.$("#hres").isConnected = false; p.run("reloadList()"); await tick();
  assert.equal(p.asked.length, n);
});
test("every place that reloads the Tracks list after a change reloads Hype too", () => {
  for (const f of ["gridcheck", "jobs-update", "setup"])
    for (const l of read(f).split("\n").filter(l => /if \(S\.page === "tracks"\).*S\.(reload|redraw)Tracks/.test(l)))
      assert.match(l, /^(function reloadList|const redrawList)/, `${f}.js: use reloadList() or redrawList()`);
  assert.match(part("jobs-update", "async function jobEnded", "\n}\n"), /S\.reloadHype/);
  for (const [from, to] of [["async function reanalyse", "\n}\n"], ["function trayAfter", "\n"], ["const after = () => { S.tracks = {}; SETUP", "\n"]])
    assert.match(part("jobs-update", from, to), /reloadList\(\)/, from);
});
test("least hype first takes over from a clicked header, and the line names the order the list is in", async () => {
  const p = page(), order = () => /; ([^<]*)<\/div>/.exec(html(p))[1];
  await p.run("pageHype(main)"); await tick();
  assert.equal(order(), "most hype first");
  for (const [key, dir, say] of [["bpm", 1, "slowest first"], ["bpm", -1, "fastest first"], ["hype", -1, "least hype first"], ["lufs", 1, "sorted by Loudness"], ["lufs", -1, "sorted by Loudness, the other way round"]]) {
    p.box.S.hypeSort = { key, dir }; p.run("S.redrawHype()");
    assert.equal(order(), say);
  }
  p.$("#h-gems").fire("input", "change"); await tick();
  assert.ok(p.box.S.hypeSort, "another filter keeps the header's sort");
  p.$("#h-least").checked = true; p.$("#h-least").fire("input", "change"); await tick();
  assert.equal(p.box.S.hypeSort, null);
  assert.equal(p.asked.at(-1).least, 1);
  assert.equal(order(), "most hype first");  // the (made-up) server's word
});
test("the whole list is asked for", async () => {
  const p = page();
  await p.run("pageHype(main)"); await tick();
  assert.ok(!("limit" in p.asked[0]));
});
test("a snapshot: gems with least hype first, and no cut-off", () => {
  const p = page(), t = (path, hype) => ({ path, hype, bpm: 125, camelot: "8A" });
  const src = { scored: 900, most: { scored: 900, tracks: Array.from({ length: 900 }, (_, i) => t(`m${i}`, 5)) }, least: { scored: 900, tracks: [] },
    gems: { scored: 900, tracks: [t("a", 10), t("b", 9), t("c", 9), t("d", 8)] } };
  const ask = q => { p.box.src = src; p.box.q = q; return plain(p.run("snapHype(src, q)")); };
  const d = ask({ gems: 1, least: 1 });
  assert.equal(d.tracks.map(x => x.path).join(""), "dbca");
  assert.equal(d.order, "least hype first");
  assert.equal(ask({ gems: 1, least: 0 }).tracks.map(x => x.path).join(""), "abcd", "the snapshot's own list isn't turned round");
  assert.equal(ask({ gems: 0, least: 0 }).tracks.length, 900);
});
test("a colour the app guessed is marked", () => {
  const p = page(), cell = t => { p.box.t = t; return p.run("HSPEC.cols.colour.cell(t)"); };
  assert.equal(cell({ colour: "Red", colour_is_yours: true, tr: { colour_guess: true } }), "[Red]GUESSED");
  assert.equal(cell({ colour: "Red", colour_is_yours: true, tr: {} }), "[Red]");
  assert.equal(cell({ colour: "Red", colour_is_yours: true }), "[Red]");
});
test("a filter that can't be right gets a hint and isn't asked for", async () => {
  const p = page(), ask = F => { p.box.F = { colour: "", bpm: "", tolerance: 4, key: "", ...F }; return plain(p.run("hypeAsk(F)")); };
  for (const key of ["abc", "8", "13A", "0A", "8C", "8AB", "-1A"]) { const a = ask({ key }); assert.match(a.bad.key, /Open Key 1m and Musical Am all work/, key); assert.equal(a.q.key, ""); }
  for (const [key, as] of [["8a", "8A"], [" 12 B ", "12B"], ["08A", "8A"], ["1A", "1A"], ["", ""], ["1m", "8A"], ["12d", "7B"], ["Am", "8A"], ["f#m", "11A"], ["Db", "3B"]]) { const a = ask({ key }); assert.deepEqual([a.bad, a.q.key], [{}, as], key); }
  for (const bpm of ["-5", "0", "?"]) { const a = ask({ bpm }); assert.ok(a.bad.bpm, bpm); assert.equal(a.q.bpm, ""); }
  for (const tolerance of ["-1", "?"]) { const a = ask({ bpm: "128", tolerance }); assert.ok(a.bad.tolerance, tolerance); assert.deepEqual([a.q.bpm, a.q.tolerance], ["128", ""]); }
  assert.deepEqual(ask({ bpm: "127.5", tolerance: "0" }).bad, {});
  await p.run("pageHype(main)"); await tick();
  p.$("#h-key").value = "abc"; p.$("#h-key").fire("input", "change"); await tick();
  assert.match(p.$("#h-hint").textContent, /Camelot/);
  assert.equal(p.$("#h-key").attrs["aria-invalid"], "true");
  assert.equal(p.asked.at(-1).key, "");
  p.$("#h-key").value = "8A"; p.$("#h-key").fire("input", "change"); await tick();
  assert.deepEqual([p.$("#h-hint").textContent, p.$("#h-key").attrs["aria-invalid"], p.asked.at(-1).key], ["", undefined, "8A"]);
});
test("stepping to a row in a closed fold opens the fold", () => {
  const p = page(), fold = { open: false, matches: s => s === "details.rest" }, more = { open: false };
  const row = (path, past, inside) => ({ dataset: { path }, classList: { contains: c => c === "past" && past }, hasAttribute: () => true, focus: () => p.focused.push(path), scrollIntoView() {},
    closest: s => s === ".card" ? { nextElementSibling: fold } : s === "details:not([open])" && inside && !inside.open ? inside : null });
  p.box.document.querySelectorAll = () => [row("a"), row("b"), row("c", true), row("d", false, more)];
  p.run('stepRow(1, "a")');
  assert.deepEqual([p.focused.at(-1), fold.open], ["b", false]);
  p.run('stepRow(1, "b")');
  assert.deepEqual([p.focused.at(-1), fold.open, more.open], ["c", true, false]);
  p.run('stepRow(1, "c")');
  assert.deepEqual([p.focused.at(-1), more.open], ["d", true]);
});

test("the header's tempo button: load, switch straight from one view to another (Traktor), or back to normal", () => {
  const ctx = vm.createContext({});
  vm.runInContext(part("hype-colours-tempo", "function tempoMatch", "const tempoMatchBtn") + "this.tempoMatch = tempoMatch;", ctx);
  const m = (want, loaded, app = "Traktor") => plain(ctx.tempoMatch(want, { loaded_view: loaded }, "Traktor", app));
  assert.deepEqual(m(145, null), { act: "load", text: "Load 145 BPM into Traktor…" });
  assert.deepEqual(m(165, 145), { act: "switch", text: "Switch Traktor to 165 BPM…" });
  assert.deepEqual(m(null, 145), { act: "native", text: "Switch Traktor back to normal…" });
  assert.deepEqual(m(165, 145, "Rekordbox"), { act: "switch", text: "Switch Rekordbox to 165 BPM…" });  // straight, as Traktor
  assert.deepEqual(m(165, 145, "Lexicon"), { act: "native", text: "Switch Lexicon back to normal…" });
});
