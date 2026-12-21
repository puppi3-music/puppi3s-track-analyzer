// What the Overview works out (resources/web/js/overview.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const file = new URL("../resources/web/js/overview.js", import.meta.url);
const load = () => { const box = vm.createContext({}); vm.runInContext('"use strict";\n' + fs.readFileSync(file, "utf8"), box, { filename: "overview.js" }); return vm.runInContext("OVER", box); };
const OVER = load();

test("a date is that day here, whatever the time zone", () => {
  const was = process.env.TZ;
  try {
    for (const tz of ["America/New_York", "UTC", "Asia/Tokyo"]) {
      process.env.TZ = tz;
      const { day } = load(), at = +new Date(2026, 11, 7);
      for (const v of ["2026-12-07", "2026-12-07 23:59", "2026/12/7", "2026/12/07"]) assert.equal(day(v), at, `${v} in ${tz}`);
    }
  } finally { if (was === undefined) delete process.env.TZ; else process.env.TZ = was; }
});

test("what isn't a date is none", () => {
  for (const v of [null, undefined, "", "soon", "0000/0/0", "2026-13-01", "2026/1", "2026-12-071"]) assert.equal(OVER.day(v), null, String(v));
});

test("genres with under 6 tracks fold", () => {
  assert.equal(OVER.foldFrom([80, 30, 6, 5, 1], 122), 3);
  assert.equal(OVER.foldFrom([80, 30, 6], 116), null);  // none so small
  assert.equal(OVER.foldFrom([40, 5, 1], 46), null);  // a small collection
});

test("every genre under 6 tracks: none folds, or the card would be empty", () => {
  assert.equal(OVER.foldFrom([5, 5, 4, 1], 120), null);
  assert.equal(OVER.foldFrom([], 120), null);
});
