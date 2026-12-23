// UIX-19.2/.3/.4 and UIX-20.1, measured in headless Chromium from file:// with every request
// that is not a file blocked.
//
//   cargo run -p wiki -- build target/help
//   node scripts/wiki_check.js target/help [screenshot.png]
//
// Needs the Playwright package (a development tool; nothing of it ships).
"use strict";
const fs = require("fs");
const path = require("path");
const { pathToFileURL } = require("url");
const { chromium } = require("playwright");

const root = path.resolve(process.argv[2] || "target/help");
const url = (page) => pathToFileURL(path.join(root, page)).href;
const terms = fs.readFileSync(path.join(__dirname, "..", "docs", "wiki", "search-terms.txt"), "utf8")
  .split(/\r?\n/).filter(Boolean);

function pagesUnder(dir) {
  return fs.readdirSync(path.join(root, dir), { withFileTypes: true }).flatMap((e) => {
    const rel = dir ? `${dir}/${e.name}` : e.name;
    return e.isDirectory() ? pagesUnder(rel) : rel.endsWith(".html") ? [rel] : [];
  });
}

// A fixed seed, so a failure can be repeated.
let seed = 20;
const random = (n) => { seed = (seed * 48271) % 2147483647; return seed % n; };

(async () => {
  const browser = await chromium.launch();
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  let blocked = 0;
  await context.route((u) => u.protocol !== "file:", (route) => { blocked++; return route.abort(); });
  await context.setOffline(true);
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("requestfailed", (r) => errors.push(`request failed: ${r.url()}`));
  const failures = [];

  // .2 the time to open the wiki, in a browser that has not seen it.
  let start = Date.now();
  await page.goto(url("index.html"), { waitUntil: "load" });
  const openMs = Date.now() - start;
  if (openMs >= 2000) failures.push(`open took ${openMs} ms`);

  // .4 every page loads, with its style and script.
  const pages = pagesUnder("");
  let failed = 0;
  for (const p of pages) {
    const before = errors.length;
    await page.goto(url(p), { waitUntil: "load" });
    const ok = await page.evaluate(() => !!document.querySelector("h1") &&
      Array.isArray(window.WIKI_INDEX) && getComputedStyle(document.querySelector("header")).display === "flex");
    if (!ok || errors.length > before) { failed++; failures.push(`page failed: ${p}`); }
  }

  // .3 each listed term: typed into the search, the first result is its page.
  await page.goto(url("index.html"));
  let searchMs = 0;
  for (const term of terms) {
    const [title, ms] = await page.evaluate((term) => {
      const input = document.getElementById("q");
      const start = performance.now();
      input.value = term;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      const first = document.querySelector("#results a");
      document.getElementById("results").getBoundingClientRect(); // includes layout
      return [first && `${first.textContent}|${first.getAttribute("href")}`, performance.now() - start];
    }, term);
    searchMs = Math.max(searchMs, ms);
    const [text, href] = (title || "|").split("|");
    if (text !== term || !href.startsWith("terms/")) failures.push(`search '${term}' gave ${title}`);
    if (ms >= 200) failures.push(`search '${term}' took ${ms} ms`);
  }

  // .1 of UIX-20: rest the pointer on 200 random links; time until the box shows its summary.
  let hovered = 0, hoverMs = 0;
  while (hovered < 200) {
    await page.goto(url(pages[random(pages.length)]));
    const links = page.locator("a[data-tip]:visible");
    const count = await links.count();
    for (let n = 0; n < 5 && hovered < 200; n++, hovered++) {
      const link = links.nth(random(count));
      await link.scrollIntoViewIfNeeded();
      await page.mouse.move(0, 799);
      const tip = await link.getAttribute("data-tip");
      const start = Date.now();
      await link.hover();
      await page.waitForFunction((tip) => {
        const box = document.getElementById("preview");
        return !box.hidden && box.textContent === tip && box.getBoundingClientRect().height > 0;
      }, tip, { timeout: 2000 });
      hoverMs = Math.max(hoverMs, Date.now() - start);
    }
  }
  if (hoverMs >= 300) failures.push(`slowest preview ${hoverMs} ms`);

  if (process.argv[3]) {
    const shot = await browser.newContext({ viewport: { width: 1100, height: 720 }, deviceScaleFactor: 2 });
    const view = await shot.newPage();
    await view.goto(url("terms/gci.html"));
    await view.locator("main a[data-tip]", { hasText: "Richardson extrapolation" }).first().hover();
    await view.screenshot({ path: process.argv[3] });
  }
  await browser.close();
  console.log(JSON.stringify({ pages: pages.length, failedPages: failed, openMs,
    slowestSearchMs: Math.round(searchMs * 10) / 10, searchTerms: terms.length,
    hoveredLinks: hovered, slowestPreviewMs: hoverMs, blockedRequests: blocked }));
  if (failures.length) { console.error(failures.join("\n")); process.exit(1); }
})();
