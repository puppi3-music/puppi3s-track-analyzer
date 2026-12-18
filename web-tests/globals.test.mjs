// The page's scripts are one classic script (index.html's `// include: js/X.js` lines, put in by web.rs): a function
// declared twice at the top level isn't an error there, the later one silently wins, so a button calls the wrong
// dialog. Each top-level name is declared once: node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";

const at = p => new URL(`../resources/web/${p}`, import.meta.url);

test("no top-level name is declared twice across the page's scripts", () => {
  const files = [...fs.readFileSync(at("index.html"), "utf8").matchAll(/^\/\/ include: (js\/[\w.-]+\.js)$/gm)].map(m => m[1]);
  assert.ok(files.length > 10, "index.html's include lines");
  const seen = new Map(), twice = [];
  for (const f of files) {
    for (const m of fs.readFileSync(at(f), "utf8").matchAll(/^(?:async\s+)?(?:function\*?|class|const|let|var)\s+([A-Za-z_$][\w$]*)/gm)) {
      if (seen.has(m[1])) twice.push(`${m[1]}: ${seen.get(m[1])} and ${f}`);
      else seen.set(m[1], f);
    }
  }
  assert.deepEqual(twice, []);
});
