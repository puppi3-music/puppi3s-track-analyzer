// ---------- a track's tile (docs/UX.md L4) ----------
// What stands where a track has no cover: its initials on its colour. Pure (no DOM, nothing of the page's state), so
// web-tests/art.test.mjs runs it on its own with node. The tile itself is core.js' artTile().
const ART = (() => {
  const words = s => s.match(/[\p{L}\p{N}][\p{L}\p{N}\p{M}'’]*/gu) || [];
  // the first letters of the title's first two words, what's in brackets left out ("(Extended Mix)"); a file without a title: its name's
  const initials = t => {
    const s = t.title || (t.filename || t.file || "").replace(/\.(mp3|m4a|mp4|aac|flac|wav|aiff?|ogg|opus|wma)$/i, ""), bare = words(s.replace(/[([{].*$/, ""));
    return (bare.length ? bare : words(s)).slice(0, 2).map(w => [...w][0].toUpperCase()).join("") || "♪";
  };
  // its colour's name, as each list calls it: yours before the model's. Null: none, or not one of the seven
  const tint = (t, colours) => { const c = t.traktor_color || t.color || t.colour || t.your_colour; return colours.includes(c) ? c : null; };
  return { initials, tint };
})();
