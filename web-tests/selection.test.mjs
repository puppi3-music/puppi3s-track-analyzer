// The ticked tracks (resources/web/js/selection.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const file = new URL("../resources/web/js/selection.js", import.meta.url);
const box = vm.createContext({});
const q = fs.readFileSync(new URL("../resources/web/js/query.js", import.meta.url), "utf8");
vm.runInContext(q.slice(q.indexOf("// ---------- key notation"), q.indexOf("function camelotNeighbours")), box);  // keyName: keys as View → Keys names them
vm.runInContext('"use strict";\n' + fs.readFileSync(file, "utf8"), box, { filename: "selection.js" });
const PICKED = vm.runInContext("PICKED", box);
const plain = v => JSON.parse(JSON.stringify(v));

test("copy as text", () => {
  const t = { title: "Night Drive", artist: "Kalo Vane", mix_bpm: 126, mix_camelot: "8A" };
  assert.equal(PICKED.text([t, { filename: "x.wav" }, { title: "No key", mix_bpm: 130 }]), "Night Drive – Kalo Vane · 126 · 8A\nx.wav\nNo key · 130");
  assert.equal(PICKED.text([]), "");
});

test("CSV", () => {
  const rows = PICKED.csv([{ title: 'Say "Hi", now', artist: "É", mix_bpm: 126, traktor_color: "Red", color: "Blue", duration_sec: 359.6, lufs: -8.1, dj: { rating: 4 }, path: "/a/b.mp3" },
    { filename: "x.wav", color: "Blue", title: "", path: "C:\\x.wav" }]).split("\r\n");
  assert.equal(rows[0], "\ufeffTitle,Artist,Album,BPM,Key,Genre,Colour,Hype,Length,Loudness (LUFS),Stars,File");
  assert.equal(rows[1], '"Say ""Hi"", now",É,,126,,,Red,,6:00,-8.1,4,/a/b.mp3');
  assert.equal(rows[2], "x.wav,,,,,,Blue,,,,,C:\\x.wav");
  assert.equal(rows[3], "");
  assert.match(PICKED.csv([{ title: "A", genre: "Techno", my_genre: "Peak time" }]), /\r\nA,,,,,Peak time,/);  // yours, as the table shows it
});

test("the suggested cues to approve", () => {
  const q = (ms, score, more = {}) => ({ ms, score, name: `c${ms}`, ...more });
  const cues = [q(1, 0.5), q(2, 0.9, { matches: 0 }), q(3, 0.7, { moves: 1 }), q(4, 0.8, { at_your_loop: true }), q(5, 0.9), q(6, 0.6)];
  const at = c => plain(PICKED.cues(c)).map(a => a.ms);
  assert.deepEqual(at({ cues, free_slots: 8 }), [1, 5, 6]);
  assert.deepEqual(at({ cues, free_slots: 2 }), [5, 6]);  // the best two, in the track's order
  assert.deepEqual(at({ cues, free_slots: 0 }), []);
  assert.deepEqual(at({ cues, free_slots: -1 }), []);
  assert.deepEqual(at({ cues, free_slots: 8, approved: { add: [], move: [] } }), []);
  assert.deepEqual(at({ free_slots: 8, note: "not measured" }), []);
  assert.deepEqual(plain(PICKED.cues({ cues: [q(7, 1)], free_slots: 1 })), [{ ms: 7, name: "c7", type: "cue", len_ms: 0 }]);
});

test("which rows a click ticks", () => {
  const c = (keys, mac = false) => PICKED.click({ shiftKey: false, ctrlKey: false, metaKey: false, ...keys }, mac);
  assert.deepEqual([c({}), c({ ctrlKey: true }), c({ metaKey: true }, true), c({ shiftKey: true }), c({ ctrlKey: true }, true)], [null, "one", "one", "range", "menu"]);
  const r = (a, b) => plain(PICKED.range(["a", "b", "c", "d"], a, b));
  assert.deepEqual([r("b", "d"), r("d", "b"), r("c", "c"), r("gone", "c"), r(null, "c")], [["b", "c", "d"], ["b", "c", "d"], ["c"], ["c"], ["c"]]);
});
