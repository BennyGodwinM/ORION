/* ORION User Guide - progressive enhancement. No network requests, no telemetry.
   Everything here is optional: the pages read fine with JavaScript off. */
(function () {
  'use strict';
  var root = document.documentElement;
  var $ = function (s, c) { return (c || document).querySelector(s); };
  var $$ = function (s, c) { return Array.prototype.slice.call((c || document).querySelectorAll(s)); };
  var KEY = 'sf-guide-theme';

  /* ---------------------------------------------------------------- theme */
  var mq = window.matchMedia ? window.matchMedia('(prefers-color-scheme: dark)') : null;
  function stored() { try { return localStorage.getItem(KEY) || 'system'; } catch (e) { return 'system'; } }
  function effective(choice) { return choice === 'system' ? (mq && mq.matches ? 'dark' : 'light') : choice; }
  function syncPictures() {
    var theme = effective(stored());
    $$('picture[data-themed] source').forEach(function (s) {
      var want = s.getAttribute('data-theme-source');
      s.media = (want === theme) ? 'all' : 'not all';
    });
  }
  function applyTheme(choice, persist) {
    if (choice === 'light' || choice === 'dark') root.setAttribute('data-theme', choice);
    else root.removeAttribute('data-theme');
    if (persist) { try { if (choice === 'system') localStorage.removeItem(KEY); else localStorage.setItem(KEY, choice); } catch (e) {} }
    $$('[data-theme-choice]').forEach(function (b) { b.setAttribute('aria-pressed', String(b.getAttribute('data-theme-choice') === choice)); });
    syncPictures();
  }
  $$('[data-theme-choice]').forEach(function (b) {
    b.addEventListener('click', function () { applyTheme(b.getAttribute('data-theme-choice'), true); });
  });
  if (mq && mq.addEventListener) mq.addEventListener('change', function () { if (stored() === 'system') syncPictures(); });
  applyTheme(stored(), false);

  /* ---------------------------------------------------------------- entrance motion (off under reduced motion) */
  var calm = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (!calm && 'IntersectionObserver' in window) {
    root.classList.add('js-motion');
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) { if (e.isIntersecting || e.boundingClientRect.top < 0) { e.target.classList.add('in'); io.unobserve(e.target); } });
    }, { rootMargin: '0px 0px -8% 0px' });
    $$('.prose > *, .article-foot').forEach(function (el) { el.classList.add('rise'); io.observe(el); });
  }

  /* ---------------------------------------------------------------- sidebar drawer (small screens) */
  var toggle = $('.nav-toggle'), sidebar = $('#sidebar'), scrim = $('.sidebar-scrim');
  function setNav(open) {
    document.body.classList.toggle('nav-open', open);
    if (toggle) toggle.setAttribute('aria-expanded', String(open));
    if (scrim) scrim.hidden = !open;
    if (open && sidebar) { var cur = $('[aria-current="page"]', sidebar) || $('a', sidebar); if (cur) cur.focus({ preventScroll: false }); }
    else if (!open && toggle && document.activeElement && sidebar && sidebar.contains(document.activeElement)) toggle.focus();
  }
  if (toggle) {
    toggle.addEventListener('click', function () { setNav(!document.body.classList.contains('nav-open')); });
    if (scrim) scrim.addEventListener('click', function () { setNav(false); });
    document.addEventListener('keydown', function (e) { if (e.key === 'Escape' && document.body.classList.contains('nav-open')) setNav(false); });
    if (sidebar) sidebar.addEventListener('click', function (e) { if (e.target.closest && e.target.closest('a')) setNav(false); });
  }
  var cur = $('.sidebar [aria-current="page"]');
  if (cur && cur.scrollIntoView) { try { cur.scrollIntoView({ block: 'center' }); } catch (e) {} }

  /* ---------------------------------------------------------------- copy buttons on code */
  $$('.codeblock').forEach(function (block) {
    var head = $('.codeblock-head', block), pre = $('pre', block);
    if (!head || !pre) return;
    var btn = document.createElement('button');
    btn.type = 'button'; btn.className = 'copy-btn'; btn.textContent = 'Copy';
    btn.setAttribute('aria-label', 'Copy code to clipboard');
    var live = document.createElement('span');
    live.className = 'visually-hidden'; live.setAttribute('role', 'status');
    btn.addEventListener('click', function () {
      var text = pre.innerText.replace(/\n$/, '');
      var done = function (ok) {
        btn.textContent = ok ? 'Copied' : 'Press Ctrl+C'; btn.setAttribute('data-state', ok ? 'copied' : 'failed');
        live.textContent = ok ? 'Code copied to clipboard' : 'Copy failed; select the code and press Ctrl+C';
        setTimeout(function () { btn.textContent = 'Copy'; btn.removeAttribute('data-state'); live.textContent = ''; }, 1800);
      };
      if (navigator.clipboard && window.isSecureContext) navigator.clipboard.writeText(text).then(function () { done(true); }, function () { done(false); });
      else {
        var ta = document.createElement('textarea'); ta.value = text; ta.setAttribute('readonly', ''); ta.style.position = 'fixed'; ta.style.opacity = '0';
        document.body.appendChild(ta); ta.select(); var ok = false;
        try { ok = document.execCommand('copy'); } catch (e) {}
        document.body.removeChild(ta); done(ok);
      }
    });
    head.appendChild(btn); head.appendChild(live);
  });

  /* ---------------------------------------------------------------- keyboard-reachable scrollers */
  function markScrollers() {
    $$('.prose pre, .table-wrap, .equation').forEach(function (el) {
      var scrolls = el.scrollWidth > el.clientWidth + 1;
      if (scrolls) { el.setAttribute('tabindex', '0'); el.setAttribute('role', 'region'); if (!el.getAttribute('aria-label')) el.setAttribute('aria-label', el.tagName === 'PRE' ? 'Code, scrollable' : 'Scrollable content'); }
      else if (el.getAttribute('data-auto-tab')) { el.removeAttribute('tabindex'); el.removeAttribute('role'); }
      if (scrolls) el.setAttribute('data-auto-tab', '1');
    });
  }
  markScrollers();
  window.addEventListener('resize', function () { clearTimeout(markScrollers.t); markScrollers.t = setTimeout(markScrollers, 150); });
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(markScrollers);

  /* ---------------------------------------------------------------- on-this-page scrollspy */
  var tocLinks = $$('.toc a');
  if (tocLinks.length && 'IntersectionObserver' in window) {
    var map = {};
    tocLinks.forEach(function (a) { var id = decodeURIComponent(a.hash.slice(1)); var h = document.getElementById(id); if (h) map[id] = { a: a, h: h }; });
    var ids = Object.keys(map);
    var setCurrent = function (id) { tocLinks.forEach(function (a) { a.removeAttribute('aria-current'); }); if (id && map[id]) map[id].a.setAttribute('aria-current', 'location'); };
    var update = function () {
      var line = 90, current = null;
      ids.forEach(function (id) { if (map[id].h.getBoundingClientRect().top <= line + 1) current = id; });
      setCurrent(current || ids[0]);
    };
    var ticking = false;
    window.addEventListener('scroll', function () { if (!ticking) { ticking = true; requestAnimationFrame(function () { ticking = false; update(); }); } }, { passive: true });
    update();
  }

  /* ---------------------------------------------------------------- search */
  var dialog = $('.search-dialog'), openers = $$('.search-btn');
  if (dialog && typeof dialog.showModal === 'function' && openers.length) {
    var input = $('#search-input'), list = $('#search-results'), status = $('#search-status');
    var index = null, loading = false, active = -1, lastFocus = null, results = [];
    var esc = function (s) { return s.replace(/[&<>"]/g, function (c) { return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]; }); };
    var tokenize = function (s) { return (s.toLowerCase().match(/[a-z0-9_À-ɏͰ-Ͽ]+/g) || []).filter(function (t) { return t.length > 1 || /\d/.test(t); }); };

    function load(cb) {
      if (index) return cb();
      if (loading) return;
      loading = true;
      var s = document.createElement('script');
      s.src = 'search-index.js?v=' + (root.getAttribute('data-guide-version') || '');
      s.onload = function () { index = window.__SEARCH_INDEX || null; if (index) { index.keys = Object.keys(index.terms).sort(); } loading = false; cb(); };
      s.onerror = function () { loading = false; status.textContent = 'The search index could not be loaded.'; };
      document.head.appendChild(s);
    }
    function lowerBound(keys, p) { var lo = 0, hi = keys.length; while (lo < hi) { var m = (lo + hi) >> 1; if (keys[m] < p) lo = m + 1; else hi = m; } return lo; }
    function search(q) {
      var toks = tokenize(q);
      if (!toks.length) return [];
      var scores = null;
      toks.forEach(function (t, i) {
        var last = i === toks.length - 1, hit = {};
        var from = lowerBound(index.keys, t);
        for (var k = from; k < index.keys.length; k++) {
          var key = index.keys[k];
          if (key.indexOf(t) !== 0) break;
          if (!last && key !== t) continue;
          var postings = index.terms[key], bonus = key === t ? 1.5 : 1;
          for (var j = 0; j < postings.length; j += 2) { var d = postings[j]; hit[d] = (hit[d] || 0) + postings[j + 1] * bonus; }
        }
        if (scores === null) scores = hit;
        else { var next = {}; for (var d in hit) if (scores[d] !== undefined) next[d] = scores[d] + hit[d]; scores = next; }
      });
      var out = Object.keys(scores).map(function (d) { return { doc: index.docs[d], score: scores[d] }; });
      out.sort(function (a, b) { return b.score - a.score; });
      return out.slice(0, 30);
    }
    function hl(text, toks) {
      if (!toks.length) return esc(text);
      var re = new RegExp('(' + toks.map(function (t) { return t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'); }).join('|') + ')', 'ig');
      return text.split(re).map(function (p, i) { return i % 2 ? '<mark>' + esc(p) + '</mark>' : esc(p); }).join('');
    }
    function render() {
      var q = input.value.trim(), toks = tokenize(q);
      list.innerHTML = ''; active = -1; results = [];
      if (!q) { status.textContent = ''; input.setAttribute('aria-expanded', 'false'); return; }
      if (!index) { status.textContent = 'Loading the search index...'; return; }
      results = search(q);
      status.textContent = results.length ? results.length + (results.length === 1 ? ' result' : ' results') + (results.length === 30 ? ' (showing the best 30)' : '') : 'No results for "' + q + '"';
      results.forEach(function (r, i) {
        var li = document.createElement('li'); li.setAttribute('role', 'presentation');
        var a = document.createElement('a'); a.href = r.doc[0]; a.id = 'sr-' + i; a.setAttribute('role', 'option'); a.setAttribute('aria-selected', 'false');
        a.innerHTML = '<span class="r-page">' + esc(r.doc[2]) + '</span><span class="r-title">' + hl(r.doc[1], toks) + '</span><span class="r-snip">' + hl(r.doc[3], toks) + '</span>';
        li.appendChild(a); list.appendChild(li);
      });
      input.setAttribute('aria-expanded', String(results.length > 0));
    }
    function select(i) {
      var items = $$('a', list);
      if (!items.length) return;
      active = (i + items.length) % items.length;
      items.forEach(function (a, n) { a.setAttribute('aria-selected', String(n === active)); });
      input.setAttribute('aria-activedescendant', items[active].id);
      items[active].scrollIntoView({ block: 'nearest' });
    }
    function open() {
      lastFocus = document.activeElement;
      if (!dialog.open) dialog.showModal();
      input.focus(); input.select();
      load(render);
    }
    openers.forEach(function (b) { b.hidden = false; b.addEventListener('click', open); });
    document.addEventListener('keydown', function (e) {
      if (e.key === '/' && !e.ctrlKey && !e.metaKey && !e.altKey && !/^(INPUT|TEXTAREA|SELECT)$/.test((document.activeElement || {}).tagName || '') && !(document.activeElement && document.activeElement.isContentEditable)) { e.preventDefault(); open(); }
    });
    input.addEventListener('input', render);
    input.addEventListener('keydown', function (e) {
      if (e.key === 'ArrowDown') { e.preventDefault(); select(active + 1); }
      else if (e.key === 'ArrowUp') { e.preventDefault(); select(active - 1); }
      else if (e.key === 'Enter') { e.preventDefault(); var items = $$('a', list); var t = items[active >= 0 ? active : 0]; if (t) window.location.href = t.href; }
    });
    list.addEventListener('click', function () { dialog.close(); });
    dialog.addEventListener('click', function (e) { if (e.target === dialog) dialog.close(); });
    dialog.addEventListener('close', function () { if (lastFocus && lastFocus.focus) lastFocus.focus(); });
  } else {
    openers.forEach(function (b) { b.hidden = true; });
  }
})();
