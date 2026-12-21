// ---------- menus the page draws itself ----------
// The Tracks filters' menus, and the colour when a track is edited: a button and a list that look the same in every browser, each choice's count on the right
// (a browser's own <select> can't align one). The <select> stays, hidden, and is still what the page reads and writes:
// the list is made from its options when it opens (data-n: the count; data-sw: a colour's swatch), and picking one sets it
// and fires its input and change. pickSync() after anything else sets it.
function pickMenu(sel) {
  const b = document.createElement("button"); b.type = "button"; b.className = "pickbtn"; b.id = sel.id + "-b"; b.innerHTML = `<span></span>`;
  b.setAttribute("aria-haspopup", "listbox"); b.setAttribute("aria-expanded", "false");
  sel.hidden = true; sel.after(b); b._sel = sel; pickSync(b);
  b.addEventListener("click", () => b.getAttribute("aria-expanded") === "true" ? b._close() : pickOpen(b));
  // Space too: an open track panel would play instead
  b.addEventListener("keydown", e => { if (["Enter", " ", "ArrowDown", "ArrowUp"].includes(e.key) && !e.metaKey && !e.ctrlKey && !e.altKey) { e.preventDefault(); e.stopPropagation(); pickOpen(b); } });
}
function pickSync(only) {
  for (const b of only ? [only] : document.querySelectorAll(".pickbtn")) {
    const s = b._sel, t = s.selectedOptions[0]?.textContent ?? "";
    b.firstChild.innerHTML = sw(s.selectedOptions[0]?.dataset.sw) + esc(t); b.setAttribute("aria-label", `${s.getAttribute("aria-label")}: ${t}`); b.classList.toggle("set", s.value !== s.options[0]?.value);
  }
}
function pickOpen(b) {
  closeMenus();
  const s = b._sel, opts = [...s.options], menu = document.createElement("div"), off = new AbortController(), on = { signal: off.signal };
  menu.className = "usemenu pickmenu"; menu.popover = "manual"; menu.setAttribute("role", "listbox"); menu.setAttribute("aria-label", s.getAttribute("aria-label"));
  const row = o => `<div role="option" tabindex="-1" data-i="${opts.indexOf(o)}" aria-selected="${o.selected}">${o.dataset.sw ? sw(o.dataset.sw) : ""}<span>${esc(o.textContent)}</span>${o.dataset.n ? `<span class="n" aria-label="${plural(+o.dataset.n, "track")}">(${o.dataset.n})</span>` : ""}</div>`;
  menu.innerHTML = [...s.children].map(c => c.tagName === "OPTGROUP" ? `<div class="h" role="presentation">${esc(c.label)}</div>${[...c.children].map(row).join("")}` : row(c)).join("");
  (b.closest("dialog") || document.body).append(menu); menu.showPopover?.(); hideTip();  // in the phone's sheet: everything outside it is inert
  const r = b.getBoundingClientRect(), under = innerHeight - r.bottom - 12, over = r.top - 12, up = under < Math.min(menu.scrollHeight, 260) && over > under;
  menu.style.minWidth = `${r.width}px`; menu.style.maxHeight = `${Math.min(560, up ? over : under)}px`;
  const bar = menu.offsetWidth - menu.clientWidth - 2; if (bar > 0) menu.style.minWidth = `${Math.max(r.width, menu.offsetWidth + bar)}px`;  // room for the scrollbar: Firefox takes it from the names
  menu.style.left = `${Math.max(8, Math.min(r.left, innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.top = `${up ? r.top - menu.offsetHeight - 4 : r.bottom + 4}px`;
  b.setAttribute("aria-expanded", "true");
  const its = [...menu.querySelectorAll("[role=option]")], go = i => { const x = its[Math.max(0, Math.min(its.length - 1, i))]; x.focus({ preventScroll: true }); x.scrollIntoView({ block: "nearest" }); };
  const close = back => { off.abort(); menu.remove(); b.setAttribute("aria-expanded", "false"); if (back && b.isConnected) b.focus({ preventScroll: true }); };
  b._close = () => close(true); menu._close = () => close();
  const pick = x => { const v = opts[+x.dataset.i].value; close(true); if (s.value !== v) { s.value = v; pickSync(b); for (const e of ["input", "change"]) s.dispatchEvent(new Event(e, { bubbles: true })); } };
  menu.addEventListener("click", e => { const x = e.target.closest("[role=option]"); if (x) pick(x); });
  menu.addEventListener("mousemove", e => { const x = e.target.closest("[role=option]"); if (x && x !== document.activeElement) x.focus({ preventScroll: true }); });  // one highlight, the mouse's or the keys'
  let typed = "", last = 0;
  addEventListener("keydown", e => {
    if (!menu.isConnected) return off.abort();
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const at = its.indexOf(document.activeElement), page = Math.max(1, Math.floor(menu.clientHeight / its[0].offsetHeight) - 1);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: its.length - 1, PageDown: at + page, PageUp: at - page }[e.key];
    const word = typed && e.timeStamp - last < 700;  // a space inside a name being typed ("tech h")
    if (to !== undefined) go(to);
    else if (e.key === "Escape" || e.key === "Tab") close(true);
    else if (e.key === "Enter" || e.key === " " && !word) { if (at >= 0) pick(its[at]); }
    else if (e.key.length === 1) {  // typing goes to the choice that starts with it; the same letter again, the next one
      const c = e.key.toLowerCase(); typed = word ? typed + c : c; last = e.timeStamp;
      const one = [...typed].every(x => x === typed[0]) ? typed[0] : typed, from = one.length === 1 ? at + 1 : Math.max(at, 0);
      const x = [...its.slice(from), ...its.slice(0, from)].find(i => opts[+i.dataset.i].textContent.toLowerCase().startsWith(one)); if (x) go(its.indexOf(x));
    } else return;
    e.preventDefault(); e.stopPropagation();
  }, { capture: true, ...on });
  document.addEventListener("pointerdown", e => { if (!menu.contains(e.target) && !b.contains(e.target)) close(); }, { capture: true, ...on });
  addEventListener("scroll", e => { if (e.target !== menu) close(); }, { capture: true, ...on });
  addEventListener("resize", () => close(), on);
  go(Math.max(0, its.findIndex(x => x.getAttribute("aria-selected") === "true")));
}
