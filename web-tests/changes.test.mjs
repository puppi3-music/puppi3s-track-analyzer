// What a preview's table says (resources/web/js/changes.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const file = new URL("../resources/web/js/changes.js", import.meta.url);
const box = vm.createContext({});
vm.runInContext('"use strict";\n' + fs.readFileSync(file, "utf8"), box, { filename: "changes.js" });
const C = vm.runInContext("CHANGES_SAID", box);
const plain = v => JSON.parse(JSON.stringify(v));
const rows = [{ changes: [{ field: "cues" }, { field: "genre" }, { field: "odd_one" }] }, { changes: [{ field: "colour" }, { field: "cues" }, { field: "cues" }] }];

test("the columns, in reading order, one per field; a field it doesn't know comes last", () => {
  assert.deepEqual(plain(C.columns(rows)), ["colour", "genre", "cues", "odd_one"]);
  assert.equal(C.label("odd_one"), "Odd one");
  assert.equal(C.label("bpm"), "BPM");
});
test("the counts", () => {
  assert.deepEqual(plain(C.counts(rows)), ["1 colour", "1 genre", "3 cues and loops", "1 odd one"]);
  assert.deepEqual(plain(C.counts([])), []);
  assert.deepEqual(plain(C.counts([{ changes: [{ field: "track", to: "added" }] }, { changes: [{ field: "track", to: "" }] }])), ["1 track added", "1 track taken out"]);
});
test("a cue's change in words", () => {
  const cue = (what, o) => plain(C.cue({ field: "cues", do: what, cue: "Cue 3", name: "", from: "", to: "", ...o })).join(" ");
  assert.equal(cue("add", { to: "1:02.0", name: "Drop" }), "+ Cue 3 “Drop” at 1:02.0");
  assert.equal(cue("remove", { from: "1:02.0" }), "− Cue 3 at 1:02.0");
  assert.equal(cue("move", { from: "1:02.0", to: "1:03.0" }), "→ Cue 3: 1:02.0 → 1:03.0");
  assert.equal(cue("slot", { from: "3", to: "5" }), "→ Cue 3 goes to slot 5");
});
test("a moved file says only what differs", () => {
  assert.deepEqual(plain(C.moved("/a/x.mp3", "/b/x.mp3")), ["/a", "/b"]);
  assert.deepEqual(plain(C.moved("/a/x.mp3", "/a/y.mp3")), ["x.mp3", "y.mp3"]);
  assert.deepEqual(plain(C.moved("C:\\a\\x.mp3", "C:\\b\\y.mp3")), ["C:\\a\\x.mp3", "C:\\b\\y.mp3"]);
});
