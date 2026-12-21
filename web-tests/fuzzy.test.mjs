// The palette's search (resources/web/js/fuzzy.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const file = new URL("../resources/web/js/fuzzy.js", import.meta.url);
const box = vm.createContext({});
vm.runInContext('"use strict";\n' + fs.readFileSync(file, "utf8"), box, { filename: "fuzzy.js" });
const FUZZY = vm.runInContext("FUZZY", box);
const hit = (q, t) => FUZZY.match(q, t);
const marked = (q, t) => { const m = hit(q, t); return m && m.at.map(i => t[i]).join(""); };

test("words anywhere, in any order, all of them", () => {
  assert.equal(marked("snap exp", "Export snapshot"), "Expsnap");
  assert.ok(hit("acid nova", "Acid Rain\nNova\nnova - acid rain.wav"));
  assert.equal(hit("acid moon", "Acid Rain\nNova"), null);
  assert.equal(hit("", "Acid Rain"), null);
  assert.equal(hit("   ", "Acid Rain"), null);
});

test("letters in order: next to each other, at word starts, or inside the same word", () => {
  assert.equal(marked("expsnap", "Export snapshot"), "Expsnap");
  assert.equal(marked("tmpo", "Tempo view"), "Tmpo");
  assert.equal(marked("svw", "Save view"), "Svw");
  assert.equal(hit("sew", "Save view"), null);             // the w neither starts a word nor follows in the e's
  assert.equal(hit("rain", "Remix by Ibiza crew now"), null);  // scattered over words, not at their starts
  assert.equal(hit("xt", "Export"), null);                 // two letters have to be together
  assert.equal(hit("x", "Export"), null);                  // one has to start a word
  assert.ok(hit("e", "Export"));
});

test("the better place scores higher", () => {
  const s = (q, t) => hit(q, t).score;
  assert.ok(s("scan", "Scan the collection") > s("scan", "Last scan"));
  assert.ok(s("scan", "Last scan") > s("scan", "Rescan"));
  assert.ok(s("can", "Scan") > s("tmpo", "Tempo view"));
  assert.ok(s("mix", "Mix") > s("mix", "Mixes"));
});

test("accents and case don't count, and every letter keeps its place", () => {
  assert.equal(marked("bjork", "Live: Björk"), "Björk");
  assert.equal(marked("rone", "Ağır Røne"), "Røne");
  for (const t of ["İstanbul", "ﬁre ß", "🎧 Set 1", "Ångström"]) assert.equal(FUZZY.fold(t).length, t.length);
  assert.equal(marked("set", "🎧 Set 1"), "Set");
});

test("odd text is only text", () => {
  for (const q of ["(", "[a-", "\\", "*", ".*", "a(b", "<b>"]) assert.doesNotThrow(() => hit(q, "Acid (Original Mix) [2024] *"));
  assert.ok(hit("(orig", "Acid (Original Mix)"));
  assert.equal(hit("scan", undefined), null);
});
