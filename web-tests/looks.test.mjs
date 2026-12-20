// View → Theme's rows of tiles (resources/web/js/core.js lookRows): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const src = fs.readFileSync(new URL("../resources/web/js/core.js", import.meta.url), "utf8");
const a = src.indexOf("function lookRows"), b = src.indexOf("\n}\n", a) + 3;
const lookRows = vm.runInNewContext(`${src.slice(a, b)}; lookRows`);

test("rows as even as they go, at most 4, the longer first", () => {
  const want = { 1: [1], 3: [3], 4: [4], 5: [3, 2], 7: [4, 3], 8: [4, 4], 9: [3, 3, 3], 10: [4, 3, 3], 13: [4, 3, 3, 3], 17: [4, 4, 3, 3, 3] };
  for (const [n, rows] of Object.entries(want)) assert.deepEqual([...lookRows(+n)], rows, `${n} looks`);
  for (let n = 1; n <= 40; n++) {
    const r = lookRows(n);
    assert.equal(r.reduce((x, y) => x + y, 0), n);
    assert.ok(Math.max(...r) <= 4 && Math.max(...r) - Math.min(...r) <= 1 && r.every((k, i) => !i || k <= r[i - 1]), `${n}: ${r}`);
  }
});
