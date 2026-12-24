// The Setup page's job panel, redraws and DJ app switch (resources/web/js/setup.js, jobs-update.js), on a made-up page:
// node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const read = n => fs.readFileSync(new URL(`../resources/web/js/${n}.js`, import.meta.url), "utf8");
const part = (n, from, to) => { const t = read(n), a = t.indexOf(from), b = t.indexOf(to, a); assert.ok(a >= 0 && b > a, `${n}: ${from}`); return t.slice(a, b); };
const plain = x => JSON.parse(JSON.stringify(x));  // a vm object, as one of this realm

// An element: its data-jp parts, buttons and log are made from the HTML it's given
function element() {
  const el = { dataset: {}, style: {}, parts: {}, writes: 0, isConnected: true, html: "", focused: 0,
    get innerHTML() { return this.html; },
    set innerHTML(h) {
      this.html = h; this.writes++; this.parts = {};
      for (const [, name] of h.matchAll(/data-jp="(\w+)"/g)) this.parts[`[data-jp="${name}"]`] = element();
      if (h.includes(`<pre class="log"`)) this.parts["pre.log"] = log();
      const b = /<button[^>]*?id="([\w-]+)"/.exec(h); if (b) this.parts.button = Object.assign(element(), { id: b[1] });
    },
    querySelector(s) { return this.parts[s] || null; }, querySelectorAll: () => [], focus() { this.focused++; } };
  return el;
}
function log() {
  return { scrollTop: 0, clientHeight: 100, scrollHeight: 100, firstChild: null, replaced: 0,
    set textContent(v) { this.replaced++; this.firstChild = { data: v, appendData(x) { this.data += x; }, deleteData(a, n) { this.data = this.data.slice(0, a) + this.data.slice(a + n); } }; } };
}
function page(more = {}) {
  const nothing = () => {}, calls = [], panel = element(), bar = element(), main = element();
  const at = { "#jobpanel": panel, "#jobbar": bar, "#main": main, "#jb-stop": element(), "#jb-x": element(), "#up-auto": element(), "#updatecard": more.card };
  const box = vm.createContext({ document: { addEventListener: nothing, querySelector: () => null, querySelectorAll: () => [], getElementById: () => null }, localStorage: { getItem: () => null },
    performance, setInterval: () => 0, setTimeout: () => 0, clearTimeout: nothing, console, location: { hash: "#setup" }, $: s => at[s] || null, tip: { style: {} },
    S: { page: "setup", routeId: 1, tracks: { native: [1] } }, SNAP: null, esc: x => String(x ?? ""), DJ: () => "Traktor", mmss: String, tree: String,
    loadLibs: async () => { calls.push("loadLibs"); }, route: () => calls.push("route"), toast: m => calls.push(m), trayDraw: () => calls.push("trayDraw"), errBox: e => `ERR ${e.message}`,
    api: async () => ({}), postJSON: async () => ({}), ...more });
  const run = code => vm.runInContext(code, box);
  run(part("core", "const forPage =", "const LOCK ="));
  run(part("jobs-update", "const JOB =", "// What a writer reported"));
  run(read("setup"));
  run("nextStep = () => {}; refreshSetupNote = async () => {};");
  return { box, run, calls, panel, bar, main };
}
const job = (more = {}) => ({ id: 1, running: true, action: "scan", label: "Scan", command: "scan", elapsed: 5, lines: [], ...more });
const poll = (p, j, lines) => { p.box.j = j; p.box.l = lines; p.run("JOB.job = j; JOB.lines = l; jobPanel()"); };
const jp = (p, name) => p.panel.parts[`[data-jp="${name}"]`];

test("a message that names a command names the page's control instead", () => {
  const forPage = page().run("forPage");
  assert.equal(forPage("Need at least 30 coloured tracks that are also scanned. Scan the folders your Traktor tracks live in first: dj-track-analyzer scan <folder>"),
    "Need at least 30 coloured tracks that are also scanned. Scan the folders your Traktor tracks live in first, on the Setup tab.");
  // the message as the app says it
  const rs = fs.readFileSync(new URL("../crates/app/src/colortrain.rs", import.meta.url), "utf8");
  assert.match(rs, /Traktor tracks live in first: dj-track-analyzer scan <folder>"/);
  for (const m of ["Style models missing. Run `dj-track-analyzer setup` first.", "No scanned tracks with colour and hype fit. Run `dj-track-analyzer scan --traktor`.",
    "This colour model is from before confidence was measured properly. Retrain it: dj-track-analyzer colors train", "isn't downloaded yet: run “Download the models” in the page's Setup tab (or `dj-track-analyzer setup`)"])
    assert.doesNotMatch(forPage(m), /dj-track-analyzer/, m);
});
test("the panel and the bar word a failed job for the page", () => {
  const p = page(), error = "Style models missing. Run `dj-track-analyzer setup` first.";
  poll(p, job({ running: false, error }), []);
  p.run("JOB.flash = JOB.job; jobBar()");
  for (const h of [jp(p, "status").html, p.bar.html]) { assert.match(h, /download them on the Setup tab/); assert.doesNotMatch(h, /dj-track-analyzer/); }
});
test("a stopped transcode doesn't say it carries on", () => {
  const p = page();
  for (const [action, yes] of [["scan", true], ["mix_transcode", false]]) {
    poll(p, job({ id: action, action }), []);
    assert.equal(/carries on/.test(jp(p, "note").html), yes, action);
    poll(p, job({ id: action, action, running: false, error: "Stopped." }), []);
    assert.equal(/carries on/.test(jp(p, "status").html), yes, action);
  }
});
test("a poll leaves Stop and the log's text as they are", () => {
  const p = page();
  poll(p, job(), ["a", "b"]);
  const stop = jp(p, "button").parts.button, pre = p.panel.parts["pre.log"], text = pre.firstChild;
  poll(p, job({ elapsed: 6 }), ["a", "b", "c"]);
  assert.equal(jp(p, "button").parts.button, stop);
  assert.equal(pre.firstChild, text);  // the same text node: what's selected in it stays
  assert.equal(text.data, "a\nb\nc");
  assert.equal(p.panel.writes, 1);
  poll(p, job({ stopping: true }), ["a", "b", "c"]);
  assert.match(jp(p, "button").html, /Stopping/);
  poll(p, job({ id: 2 }), ["x"]);  // another job: drawn anew
  assert.equal(p.panel.parts["pre.log"].firstChild.data, "x");
});
test("a Stop that failed can be pressed again, and says why", async () => {
  const p = page({ postJSON: async () => { throw new Error("no answer"); } });
  poll(p, job(), []);
  const stop = jp(p, "button").parts.button;
  stop.onclick();
  assert.equal(stop.disabled, true);
  await new Promise(ok => setTimeout(ok, 5));
  assert.deepEqual([stop.disabled, stop.focused, jp(p, "button").parts.button === stop], [false, 1, true]);
  assert.match(jp(p, "stoperr").html, /no answer/);
});
test("the log's edits: added at the end, cut at the start, or another log", () => {
  const logEdit = page().run("logEdit"), edit = (a, b) => plain(logEdit(a, b));
  assert.deepEqual(edit("a\nb", "a\nb\nc"), [0, "\nc"]);
  assert.deepEqual(edit("a\nb\nc", "b\nc\nd"), [2, "\nd"]);
  assert.deepEqual(edit("a\na\na", "a\na\nb"), [2, "\nb"]);
  assert.equal(edit("…", "a"), null);
  assert.equal(edit("a\nb", "x\ny"), null);
});
test("why a job couldn't start stays until hidden, or until one starts", async () => {
  let busy = true;
  const p = page({ postJSON: async () => { if (busy) throw new Error("Busy with: Scan."); return { job: job({ id: 2 }) }; }, api: async () => ({ job: job({ id: 2, line_to: 0, ended: [{ id: 1 }] }) }) });
  p.run("pageSetup = async () => {}");
  poll(p, job(), []);
  await p.run("runJob('hype')");
  assert.match(jp(p, "start").html, /Busy with/);
  poll(p, job({ elapsed: 6 }), ["a"]);
  assert.match(jp(p, "start").html, /Busy with/);
  jp(p, "start").parts.button.onclick();
  assert.equal(jp(p, "start").html, "");
  await p.run("runJob('hype')");
  busy = false;
  p.run("JOB.seenEnd = null; runJob('hype')");
  await new Promise(ok => setTimeout(ok, 5));
  assert.equal(p.run("JOB.startErr"), "");
});
test("a Setup redraw that fails doesn't cover the tab opened meanwhile", async () => {
  const p = page();
  p.run("pageSetup = async () => { await null; throw new Error('gone'); }; rerenderSetup()");
  p.box.S.routeId = 2; p.box.S.page = "tracks"; p.main.innerHTML = "the Tracks tab";
  await new Promise(ok => setTimeout(ok, 5));
  assert.equal(p.main.html, "the Tracks tab");
  p.box.S.page = "setup"; p.run("rerenderSetup()");
  await new Promise(ok => setTimeout(ok, 5));
  assert.equal(p.main.html, "ERR gone");
});
test("another DJ app: nothing of the one before stays", async () => {
  const p = page();
  p.run("SETUP = {}; G_TRAKTOR = {}; SF.gpl = ['a']; SF.ggenres = ['b']; SF.gsrc = 'traktor_playlists'; SF.nmlPath = '/x'");
  await p.run("djChanged(true)");
  assert.deepEqual(plain(p.box.S.tracks), {});
  assert.deepEqual(plain(p.run("[SETUP, G_TRAKTOR, SF.gpl, SF.ggenres, SF.gsrc, SF.nmlPath]")), [null, null, null, null, "", ""]);
  assert.deepEqual(p.calls, ["loadLibs", "route"]);
});
test("another collection of the same app keeps the ticks, and doesn't leave the tab you're on", async () => {
  const p = page();
  p.box.S.page = "hype";
  p.run("SETUP = {}; SF.gpl = ['a']");
  await p.run("djChanged()");
  assert.deepEqual(plain([p.box.S.tracks, p.run("SETUP"), p.run("SF.gpl")]), [{}, null, ["a"]]);
  assert.deepEqual(p.calls, ["loadLibs", "trayDraw"]);
});
test("only the playlists and genres still listed are learned from", () => {
  const p = page();
  p.run("G_TRAKTOR = { playlists: [{ path: 'A' }, { path: 'B' }], genres: [{ genre: 'House' }] }; SF.gpl = ['B', 'gone', 'A']; SF.ggenres = ['House', 'Rock']");
  assert.deepEqual(plain(p.run("[gPicked('gpl'), gPicked('ggenres')]")), [["B", "A"], ["House"]]);
});
test("a channel that couldn't be saved can be picked again", async () => {
  const card = element(), chan = [["stable", true], ["dev", false]].map(([c, on]) => ({ dataset: { chan: c }, classList: { contains: () => on }, closest: () => ({ insertAdjacentHTML() {} }) }));
  for (const b of chan) b.parentElement = { querySelectorAll: () => chan };
  card.querySelectorAll = s => s === "[data-chan]" ? chan : [];
  const p = page({ card, postJSON: async () => { throw new Error("disk full"); }, WHYDOT: "", FOLDS: new Set(), SIMPLE: () => true, notesHtml: String, getUpdate: async () => ({ kind: "zip", installed: "2.0.0" }) });
  p.run(part("jobs-update", "async function updateCard", "// The Setup link's dot"));
  await p.run("updateCard()");
  chan[1].onclick();
  assert.deepEqual(chan.map(b => b.disabled), [true, true]);
  await new Promise(ok => setTimeout(ok, 5));
  assert.deepEqual(chan.map(b => b.disabled), [false, false]);
});
test("retraining redraws the Tracks list in place", async () => {
  const p = page({ panelOpen: () => false });
  p.box.S.page = "tracks"; p.box.S.reloadTracks = async () => { p.calls.push("reloadTracks"); };
  await p.run("retrained()");
  p.box.S.page = "setup";
  await p.run("retrained()");
  assert.deepEqual(p.calls, ["reloadTracks"]);
});
test("one Setup check at a time: whoever asks meanwhile shares it, a change is read after it", async () => {
  const sent = [], box = vm.createContext({ api: () => new Promise((ok, no) => sent.push({ ok, no })) });
  vm.runInContext(part("setup", "let SETUP;", "const setupReady"), box);
  const run = code => vm.runInContext(code, box), tick = () => new Promise(ok => setTimeout(ok, 5));
  const start = [run("getSetup()"), run("getSetup()"), run("getSetup()")];  // the page's start: three places ask
  assert.equal(sent.length, 1);
  sent[0].ok("a"); assert.deepEqual(await Promise.all(start), ["a", "a", "a"]);
  assert.equal(await run("getSetup()"), "a"); assert.equal(sent.length, 1);
  const visits = [run("getSetup(true)"), run("getSetup(true)"), run("getSetup(true)")];  // tabs switched back and forth
  assert.equal(sent.length, 2);
  sent[1].ok("b"); await tick(); assert.equal(sent.length, 3);  // the later two share one that began after they asked
  sent[2].ok("c"); assert.deepEqual(await Promise.all(visits), ["b", "c", "c"]);
  const old = run("getSetup(true)"); run("SETUP = null");  // a write while one is read: its answer is from before
  const after = run("getSetup()"); sent[3].ok("old"); assert.equal(await old, "old"); await tick();
  assert.equal(run("SETUP"), undefined); sent[4].ok("new"); assert.equal(await after, "new"); assert.equal(run("SETUP"), "new");
  const fails = run("getSetup(true)"), next = run("getSetup(true)"); sent[5].no(new Error("off")); await assert.rejects(fails, /off/);
  await tick(); sent[6].ok("again"); assert.equal(await next, "again"); assert.equal(sent.length, 7);
});
