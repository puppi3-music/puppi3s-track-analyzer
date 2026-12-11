// The track panel's cue and loop lists (resources/web/js/cuelist.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const box = vm.createContext({});
vm.runInContext(fs.readFileSync(new URL("../resources/web/js/cuelist.js", import.meta.url), "utf8"), box, { filename: "cuelist.js" });
const C = vm.runInContext("CUELIST", box);

test("loops are numbered as they come in the track, the best one keeps its mark", () => {
  const ideas = [{ ms: 500 }, { ms: 900 }, { ms: 100 }], say = C.loops(ideas).map(x => `${x.id}:${x.l.ms}${x.best ? "*" : ""}`).join(" ");
  assert.equal(say, "L1:100 L2:500* L3:900");
  assert.equal(ideas.map(l => l.ms).join(), "500,900,100");  // the server's order is what's approved: not sorted in place
  assert.equal(C.loops(undefined).length, 0);
});
test("a pad's short name: the groove, and what plays in it", () => {
  assert.equal(C.short({ kind: "No kick: pads / melody" }), "No kick");
  assert.equal(C.short({ kind: "Peak groove · very steady" }), "Peak");
  assert.equal(C.short({ kind: "Lighter groove · vocals · no bass", parts: { label: "vocals · no bass" } }), "Lighter · vocals, no bass");
});
test("suggestions on cues you have are one line", () => {
  assert.equal(C.folded([], true), "");
  assert.equal(C.folded([6, 2, 3], true), "3 more suggestions are where your cues 2, 3 and 6 already are");
  assert.equal(C.folded([2], false), "1 suggestion is where your cue 2 already is");
  assert.equal(C.folded(["loop"], true), "1 more suggestion is where your loop already is");
  assert.equal(C.folded([4, "loop"], true), "2 more suggestions are where your cue 4 and your loop already are");
  assert.equal(C.folded([2, 1, "loop"], true), "3 more suggestions are where your cues 1, 2 and your loop already are");
  assert.equal(C.folded([4, 4], true), "2 more suggestions are where your cue 4 already is");
});
