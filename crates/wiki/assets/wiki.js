// The preview box of a link (UIX-20) and the search (UIX-19). Everything is local: no request
// leaves the computer.
"use strict";
(function () {
  var box = document.getElementById("preview");

  function show(link) {
    box.textContent = link.getAttribute("data-tip");
    box.hidden = false;
    var at = link.getBoundingClientRect();
    var width = box.offsetWidth, height = box.offsetHeight;
    var left = Math.max(8, Math.min(at.left, window.innerWidth - width - 8));
    var top = at.bottom + 6;
    if (top + height > window.innerHeight - 8) { top = at.top - height - 6; }
    box.style.left = left + "px";
    box.style.top = Math.max(8, top) + "px";
  }
  function hide() { box.hidden = true; }
  function linkOf(event) {
    return event.target.closest ? event.target.closest("a[data-tip]") : null;
  }
  ["mouseover", "focusin"].forEach(function (name) {
    document.addEventListener(name, function (e) { var a = linkOf(e); if (a) { show(a); } });
  });
  ["mouseout", "focusout"].forEach(function (name) {
    document.addEventListener(name, function (e) { if (linkOf(e)) { hide(); } });
  });
  window.addEventListener("scroll", hide, { passive: true });

  var input = document.getElementById("q");
  var list = document.getElementById("results");
  var root = document.body.getAttribute("data-root");
  var rank = { module: 0, term: 1, topic: 2, guide: 3, option: 4 };

  function score(entry, query, words) {
    var title = entry.t.toLowerCase();
    if (title === query) { return 1000 - rank[entry.k]; }
    if (title.indexOf(query) === 0) { return 500 - rank[entry.k]; }
    function has(text) { return words.every(function (w) { return text.indexOf(w) >= 0; }); }
    if (has(title)) { return 300 - rank[entry.k]; }
    if (has((title + " " + entry.s + " " + entry.b).toLowerCase())) { return 100 - rank[entry.k]; }
    return 0;
  }

  function search() {
    var query = input.value.trim().toLowerCase();
    list.textContent = "";
    list.hidden = !query;
    if (!query) { return; }
    var words = query.split(/\s+/);
    var hits = [];
    window.WIKI_INDEX.forEach(function (entry) {
      var s = score(entry, query, words);
      if (s) { hits.push([s, entry]); }
    });
    hits.sort(function (a, b) { return b[0] - a[0] || a[1].t.length - b[1].t.length; });
    hits.slice(0, 20).forEach(function (hit) {
      var item = document.createElement("li");
      var link = document.createElement("a");
      link.href = root + hit[1].u;
      link.textContent = hit[1].t;
      link.setAttribute("data-tip", hit[1].s);
      var kind = document.createElement("small");
      kind.textContent = hit[1].k;
      item.appendChild(link);
      item.appendChild(kind);
      list.appendChild(item);
    });
    if (!hits.length) {
      var none = document.createElement("li");
      none.textContent = "No page matches. Try one word.";
      list.appendChild(none);
    }
  }
  input.addEventListener("input", search);
  input.addEventListener("keydown", function (e) {
    var first = list.querySelector("a");
    if (e.key === "Enter" && first) { window.location.href = first.href; }
  });
  document.addEventListener("keydown", function (e) {
    if (e.key === "Escape") { hide(); list.hidden = true; }
  });
})();
