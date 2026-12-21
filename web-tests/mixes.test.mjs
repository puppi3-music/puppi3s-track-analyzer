// The Mixes page's dialogs, sub-mixes and redraws (resources/web/js/mixes.js), on a made-up page: node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const read = n => fs.readFileSync(new URL(`../resources/web/js/${n}.js`, import.meta.url), "utf8");
const tick = () => new Promise(ok => setTimeout(ok, 5));

// The page's scripts with what they use of the others made up; `more` replaces some of it
function page(more = {}) {
  const nothing = () => {}, calls = [];
  const box = vm.createContext({ document: { addEventListener: nothing, body: {}, querySelector: () => null, querySelectorAll: () => [] }, addEventListener: nothing,
    MutationObserver: class { observe() {} }, AbortController, setTimeout: () => 0, clearTimeout: nothing, console, location: { hash: "#mixes" },
    $: () => null, tip: { style: {} }, S: { page: "mixes", routeId: 1 }, SNAP: null, esc: x => String(x ?? ""), DJ: () => "Traktor", fmt: String, pct: String,
    loadLibs: async () => {}, rerenderSetup: nothing, toast: nothing, route: () => calls.push("route"), api: async () => ({}), postJSON: async () => ({}), ...more });
  const q = read("query");
  vm.runInContext(q.slice(q.indexOf("// ---------- key notation"), q.indexOf("function camelotNeighbours")), box);  // keysIn: keys as View → Keys names them
  for (const n of ["mixrun", "mixes"]) vm.runInContext(read(n), box, { filename: `${n}.js` });
  // of the jobs' script, the polling, starting and the dialogs' listener
  const jobs = read("jobs-update"), from = jobs.indexOf("const JOB ="), to = jobs.indexOf("// a job a button or the palette starts");
  vm.runInContext(`${jobs.slice(from, to)}\nfunction jobBar() {}\nasync function jobEnded() {}`, box, { filename: "jobs-update.js" });
  return { box, calls, run: code => vm.runInContext(code, box) };
}
function dialog() {
  const parts = {}, closed = [];
  return { parts, open: true, isConnected: true, querySelector: s => parts[s] ||= {}, addEventListener: (e, f) => e === "close" && closed.push(f),
    close() { if (!this.open) return; this.open = this.isConnected = false; closed.forEach(f => f()); } };
}
const job = (id, running) => ({ id, running, action: "mix_transcode", lines: [], line_to: 0 });

test("Transcode while another mix is being transcoded: the dialog stays and says so", async () => {
  const p = page({ postJSON: async () => { throw new Error("Busy with: Transcode. Wait for it or stop it first."); }, api: async () => ({ job: job(1, true) }) }), dlg = dialog();
  await p.run("jobPoll()");
  p.box.dlg = dlg;
  await p.run("tcRun(dlg, '0/a.json', {})");
  await p.run("jobPoll()");
  assert.ok(dlg.open);
  assert.match(dlg.parts["#tc-msg"].innerHTML, /Busy with/);
  assert.equal(dlg.parts["#tc-go"].disabled, false);
});
test("the dialog closes once its own job runs, and only then", async () => {
  let shown = job(1, true);
  const p = page({ postJSON: async () => ({ job: job(2, true) }), api: async () => ({ job: shown }) }), dlg = dialog();
  p.box.dlg = dlg;
  p.run("JOB.seenEnd = null; tcRun(dlg, '0/a.json', {})");
  await tick();
  assert.ok(dlg.open, "another one of the same kind");
  shown = job(2, true);
  await p.run("jobPoll()");
  assert.ok(!dlg.open);
  assert.equal(p.run("JOB.listeners.size"), 0);
});

test("a queued mix that ends: its list is drawn again in place, what's beside it only when it was that one", async () => {
  const files = [{ id: "0/b.json", kind: "mix", modified: 2 }, { id: "0/a.json", kind: "mix", modified: 1 }];
  const p = page({ api: async () => ({ files, folders: [] }) });
  p.box.drawn = [];
  const list = (ids, had = files.slice(1)) => p.run(`MIX_LIST = { files: ${JSON.stringify(had)}, ids: ${JSON.stringify(ids)}, update: (L, beside) => drawn.push(L.files.length + ' ' + beside) }`);
  list(["0/a.json"]); await p.run("refreshMixes()");
  assert.deepEqual([p.box.drawn, p.calls], [["2 false"], []]);
  list(["~all"]); await p.run("refreshMixes()");  // All mixes counts the new one: drawn again beside the list, the page stays
  assert.deepEqual([p.box.drawn, p.calls], [["2 false", "2 true"], []]);
  list(["0/a.json"], []); await p.run("refreshMixes()");  // the first mix: the page drawn anew
  assert.deepEqual([p.box.drawn.length, p.calls], [2, ["route"]]);
  p.box.S.page = "tracks"; list(["~all"]); await p.run("refreshMixes()");
  assert.equal(p.calls.length, 1);
  assert.match(read("jobs-update"), /j\.action === "analyze_mix" && !j\.error\) refreshMixes\(\)/);
});

test("an upload stops when its dialog closes", async () => {
  const sent = [];
  class XMLHttpRequest { upload = {}; open() {} setRequestHeader() {} send() { sent.push(this); } abort() { this.aborted = true; this.onabort(); } }
  const p = page({ XMLHttpRequest }), stop = new AbortController();
  p.box.stop = stop; p.box.file = { name: "a.wav" };
  const up = p.run("uploadMix(file, () => {}, stop.signal)");
  stop.abort();
  await assert.rejects(up, /stopped/);
  assert.ok(sent[0].aborted);
});

const mix = () => ({ type: "dj_mix", tracklist: { tracks: [{ n: 1, title: "A" }, { n: 2, title: "B" }] }, standalone: { names: ["Edit"], near_db: 12, min_bars: 16, picks: ["1:00"],
  changes: [{ at: "1:00", from: 1, to: 2, why: "", title: "A / B (Edit)", credits: "", status: "measured", run: { from: "0:10", to: "0:42", bars: 16 }, bars: Array.from({ length: 24 }, (_, i) => [10 + 2 * i, 0, 0]) }] } });
const LIVE = /data-sa-play|data-sa-export|data-sa-adj|data-sa-here|data-sa-strip/;
test("sub-mixes are heard and exported only for a saved analysis", () => {
  const panel = (id, more) => { const p = page(more); p.box.d = mix(); p.run(`MIX_ID = ${JSON.stringify(id)}`); return p.run("standalonePanel(d)"); };
  for (const s of ["data-sa-play", "data-sa-export", "data-sa-adj", "data-sa-strip"]) assert.ok(panel("0/a.json").includes(s), s);
  assert.doesNotMatch(panel(null), LIVE, "a file opened from disk");
  assert.doesNotMatch(panel("0/a.json", { SNAP: {} }), LIVE, "a snapshot");
  assert.match(panel(null), /class="sa-strip"/, "its levels still show");
});
test("the panel drawn again keeps the edges moved", () => {
  const p = page(); p.box.d = mix();
  p.run("MIX_ID = '0/a.json'; standalonePanel(d); SA_ADJ['1:00'] = { lead: 8, tail: 0 }");
  assert.match(p.run("standalonePanel(d)"), /24 bars/);
});

test("a sub-mix's keys are named as View → Keys has them", () => {
  const p = page(), d = mix();
  d.standalone.changes[0].why = "16 bars; keys clash (9B into 7A)";
  p.box.d = d;
  assert.match(p.run("standalonePanel(d)"), /Why: 16 bars; keys clash \(9B into 7A\)/);
  assert.match(p.run('KEYNOTE = "musical"; standalonePanel(d)'), /Why: 16 bars; keys clash \(G into Dm\)/);
});

test("drawn again in place, a mix keeps its buttons, its sub-mixes and its folds as they were", () => {
  const p = page(), btns = {}, sa = {}, put = [], folds = () => [{ open: true }, { open: false }, { open: true }], was = folds();
  was[0].open = false;  // closed by hand; it comes open
  let fresh = null;
  const box = { set innerHTML(v) { fresh = folds(); }, querySelectorAll: () => fresh || was,
    querySelector: s => s === ".head-btns" ? btns : s === "#sa" ? fresh ? { replaceWith: x => put.push(x) } : sa : s === ".page-head" ? { append: x => put.push(x) } : null };
  p.box.b = { closest: () => box, dataset: {} };
  p.run("renderMix = () => ''; redrawMix(b)");
  assert.ok(put.length === 2 && put[0] === btns && put[1] === sa);
  assert.deepEqual(fresh.map(x => x.open), [false, false, true]);
});
