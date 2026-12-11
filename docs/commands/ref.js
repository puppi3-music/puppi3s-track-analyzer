// The guide and the command reference: menu, copy buttons, table filters, current-section highlight, light/dark.
// Shared by docs/GUIDE.html and every page in docs/commands/ (loaded at the end of <body>). It loads the search too.
(function () {
  var here = document.currentScript.src.replace(/[^/]*$/, '');  // docs/commands/, from whichever page this is

  function fallback(text) {
    var ta = document.createElement('textarea');
    ta.value = text; ta.style.position = 'fixed'; ta.style.opacity = '0';
    document.body.appendChild(ta); ta.select();
    try { document.execCommand('copy'); } catch (e) {}
    ta.remove();
  }
  document.querySelectorAll('.cmd').forEach(function (box) {
    var btn = document.createElement('button');
    btn.type = 'button';
    btn.textContent = 'Copy';
    btn.addEventListener('click', function () {
      var text = box.querySelector('pre').innerText;
      var done = function () { btn.textContent = 'Copied'; btn.classList.add('done');
        setTimeout(function () { btn.textContent = 'Copy'; btn.classList.remove('done'); }, 1400); };
      if (navigator.clipboard && window.isSecureContext) {
        navigator.clipboard.writeText(text).then(done, function () { fallback(text); done(); });
      } else { fallback(text); done(); }
    });
    box.appendChild(btn);
  });

  // A short option or command stays on one line: "--dry-run" would break at its hyphens
  document.querySelectorAll('code').forEach(function (c) { if (c.textContent.length <= 24) c.classList.add('short'); });

  // <input class="filter" data-table="id">: hide rows that don't contain the typed text
  document.querySelectorAll('input.filter[data-table]').forEach(function (input) {
    var rows = document.querySelectorAll('#' + input.dataset.table + ' tbody tr');
    input.addEventListener('input', function () {
      var q = input.value.toLowerCase().trim();
      rows.forEach(function (r) { r.hidden = !!q && r.textContent.toLowerCase().indexOf(q) < 0; });
    });
  });

  // The menu: folded behind a button in a narrow window
  var toc = document.querySelector('nav.toc'), menuBtn = document.querySelector('.menu-btn');
  function menu(open) { if (menuBtn) menuBtn.setAttribute('aria-expanded', String(open)); }
  if (menuBtn) {
    menuBtn.addEventListener('click', function () { menu(menuBtn.getAttribute('aria-expanded') !== 'true'); });
    toc.addEventListener('click', function (ev) { if (ev.target.closest('a')) menu(false); });
  }

  // Highlight the section in view among this page's own links (#…): the last one that has reached the top
  var links = Array.prototype.slice.call(document.querySelectorAll('nav.toc a[href^="#"]'));
  var targets = links.map(function (a) { return document.querySelector(a.getAttribute('href')); });
  var shown = -1;
  function onScroll() {
    var current = -1, best = -Infinity;
    targets.forEach(function (t, i) {
      var y = t ? t.getBoundingClientRect().top : Infinity;
      if (y < 130 && y >= best) { best = y; current = i; }
    });
    if (current === shown) return;
    shown = current;
    links.forEach(function (a, i) { a.classList.toggle('active', i === current); });
    var a = links[current];  // keep it in sight in a menu taller than the window
    if (!a || toc.scrollHeight <= toc.clientHeight) return;
    var r = a.getBoundingClientRect(), box = toc.getBoundingClientRect();
    if (r.top < box.top + 12) toc.scrollTop -= box.top + 12 - r.top;
    else if (r.bottom > box.bottom - 12) toc.scrollTop += r.bottom - box.bottom + 12;
  }
  if (links.length) { document.addEventListener('scroll', onScroll, { passive: true }); onScroll(); }

  // Options table pre-filtered from a search result (page.html?opt=--flag#all-options)
  var opt = new URLSearchParams(location.search).get('opt');
  var optFilter = document.querySelector('input.filter[data-table="opt-table"]');
  if (opt && optFilter) { optFilter.value = opt; optFilter.dispatchEvent(new Event('input')); }

  // What moved from the guide to a page of its own: its old addresses lead there (the app, the README and bookmarks have them).
  // Old name -> the name on that page; '': the same one.
  var MOVED = { 'tabs.html': { tabs: 'top', find: '', view: '', keys: '', reading: '', 'read-colours': '', 'hype-columns': '', 'check-colours-gap': '',
    'mixes-shows': '', 'mixes-list': '', 'mixes-sub-how': '', 'tempo-tab': '',
    'understand-filter': 'tracks-filter', 'understand-columns': 'tracks-columns', 'understand-many': 'tracks-many',
    'understand-keys': 'overview-keys', 'understand-notes': 'overview-notes', 'understand-panel': 'tab-panel' },
  'terminal.html': { cli: 'top', commands: '', options: '', results: '', 'res-explain': '', 'res-tempo': '', 'cli-tasks': '', 'cli-new-tracks': '',
    'cli-recoloured': '', 'cli-check-colours': '', 'cli-understand': '', 'cli-hold': '', 'cli-cues': '', 'cli-sync': '', 'cli-hype': '', 'cli-sets': '',
    'cli-genres': '', 'cli-tempo': '', 'cli-one-track': '', 'cli-mix': '', 'cli-update': '' } };
  function moved() {
    var id = location.hash.slice(1);
    if (location.href.indexOf(here) === 0 || document.getElementById(id)) return;  // only from the guide's own page
    for (var page in MOVED) { if (MOVED[page].hasOwnProperty(id)) { location.replace(here + page + '#' + (MOVED[page][id] || id)); return; } }
  }
  window.addEventListener('hashchange', moved);
  moved();

  // A link or a search result that leads to a folded part opens it, also when its address is there already
  function unfold() {
    var id = location.hash.slice(1), t = null, opened = false;
    try { t = id && document.getElementById(decodeURIComponent(id)); } catch (e) {}
    for (var d = t && t.closest('details'); d; d = d.parentElement.closest('details')) { if (!d.open) { d.open = true; opened = true; } }
    if (opened) t.scrollIntoView();
  }
  window.addEventListener('hashchange', unfold);
  document.addEventListener('click', function (ev) {
    var a = ev.target.closest && ev.target.closest('a[href*="#"]');
    if (a && a.href === location.href) setTimeout(unfold);
  });
  unfold();

  // Search: search-index.js then search.js (kept in order)
  ['search-index.js', 'search.js'].forEach(function (src) {
    var sc = document.createElement('script'); sc.src = here + src; sc.async = false; document.body.appendChild(sc);
  });

  // Light/dark, remembered per browser. The <head> has set a saved choice already (the app's own one when the guide has
  // none, since the app serves both); pictures come in two versions and follow it.
  var root = document.documentElement;
  function pictures() {
    var t = root.getAttribute('data-theme');
    document.querySelectorAll('picture source[srcset*="-dark."]').forEach(function (s) {
      s.media = t === 'dark' ? 'all' : t === 'light' ? 'not all' : '(prefers-color-scheme: dark)';
    });
  }
  pictures();
  var btn = document.getElementById('theme');
  if (btn) btn.addEventListener('click', function () {
    var dark = root.getAttribute('data-theme') ? root.getAttribute('data-theme') === 'dark'
      : window.matchMedia('(prefers-color-scheme: dark)').matches;
    var next = dark ? 'light' : 'dark';
    root.setAttribute('data-theme', next);
    pictures();
    try { localStorage.setItem('guide-theme', next); } catch (e) {}
  });
})();
