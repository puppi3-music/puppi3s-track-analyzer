// A track's tile (resources/web/js/art.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const file = new URL("../resources/web/js/art.js", import.meta.url);
const box = vm.createContext({});
vm.runInContext('"use strict";\n' + fs.readFileSync(file, "utf8"), box, { filename: "art.js" });
const A = vm.runInContext("ART", box);

test("the initials", () => {
  const of = title => A.initials({ title, filename: "x.mp3" });
  assert.deepEqual(["Night Drive", "night drive home", "Strobe (Extended Mix)", "Don't Stop", "(Intro) Two", "[ID]", "été à Paris", "99 Luft", "夜に駆ける", "🎵", "<b>x"].map(of),
    ["ND", "ND", "S", "DS", "IT", "I", "ÉÀ", "9L", "夜", "♪", "BX"]);
  assert.equal(A.initials({ filename: "Some Track.flac" }), "ST");
  assert.equal(A.initials({ file: "Track.mp3" }), "T");
  assert.equal(A.initials({ title: "", filename: "" }), "♪");
  assert.equal(A.initials({}), "♪");
});

test("the colour, yours first", () => {
  const C = ["Red", "Blue"];
  assert.equal(A.tint({ traktor_color: "Red", color: "Blue" }, C), "Red");
  assert.equal(A.tint({ color: "Blue" }, C), "Blue");
  assert.equal(A.tint({ colour: "Red" }, C), "Red");
  assert.equal(A.tint({ your_colour: "Red", sounds_like: "Blue" }, C), "Red");
  assert.equal(A.tint({ color: "url(x)" }, C), null);
  assert.equal(A.tint({}, C), null);
});
