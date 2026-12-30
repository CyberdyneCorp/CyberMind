// Every link, picture, style and script inside the site leads to something, also with the exact capitals.

import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { PAGES, PUBLIC, expect, test } from "./site.js";

const files = new Set(readdirSync(PUBLIC, { recursive: true }).map((file) => file.replaceAll("\\", "/")));

/** Runs in the page: all addresses in its elements. */
function addresses() {
  const plain = [...document.querySelectorAll("[href]:not(base), [src]")].map(
    (element) => element.getAttribute("href") ?? element.getAttribute("src"),
  );
  const sets = [...document.querySelectorAll("[srcset]")].flatMap((element) =>
    element.srcset.split(",").map((part) => part.trim().split(/\s+/)[0]),
  );
  const posters = [...document.querySelectorAll("[poster]")].map((video) => video.getAttribute("poster"));
  return [...plain, ...sets, ...posters];
}

function idsOf(html) {
  return new Set([...html.matchAll(/\s(?:id|name)="([^"]+)"/g)].map(([, id]) => id));
}

function findFile(path) {
  const file = path.replace(/\/$/, "");
  if (path === "" || path.endsWith("/")) return join(file, "index.html").replaceAll("\\", "/");
  return file;
}

/** GitHub Pages shows 404.html at any address. Its <base> says that its links start in the docs. */
const startOf = (page) => (page === "404.html" ? "docs/" : page);

/** What is wrong with an address, or null. */
function problem(address, page, home) {
  // The link of a heading to itself. In 404.html <base> spoils it, which does no harm.
  if (page === "404.html" && address.startsWith("#")) return null;
  if (address.startsWith("/")) return "is not relative, so it fails in the folder on GitHub Pages";
  const url = new URL(address, home + startOf(page));
  if (!/^https?:$/.test(url.protocol)) return null;
  if (!url.href.startsWith(home)) return url.origin === new URL(home).origin ? "leaves the site" : null;
  const file = findFile(decodeURIComponent(url.pathname).slice(new URL(home).pathname.length));
  if (!files.has(file)) return "does not exist";
  if (!url.hash || !file.endsWith(".html")) return null;
  const id = decodeURIComponent(url.hash.slice(1));
  return idsOf(readFileSync(join(PUBLIC, file), "utf8")).has(id) ? null : "has no such place in the page";
}

for (const name of PAGES) {
  test(`links of /${name}`, async ({ browser, baseURL }) => {
    // Without scripts: only what the file itself says.
    const context = await browser.newContext({ javaScriptEnabled: false, baseURL });
    const page = await context.newPage();
    await page.route(/\.(wasm|webp|svg|png|woff2)$/, (route) => route.abort());
    await page.setContent(readFileSync(join(PUBLIC, findFile(name)), "utf8"));
    const found = [];
    for (const address of new Set(await page.evaluate(addresses))) {
      const wrong = problem(address, name, baseURL);
      if (wrong) found.push(`${address} ${wrong}`);
    }
    await context.close();
    expect(found).toEqual([]);
  });
}

test("addresses in styles", () => {
  const missing = [];
  for (const style of [...files].filter((file) => file.endsWith(".css"))) {
    const text = readFileSync(join(PUBLIC, style), "utf8");
    for (const [, address] of text.matchAll(/url\(["']?([^"')#?]+)/g)) {
      const target = join(PUBLIC, dirname(style), address);
      const known = files.has(relative(PUBLIC, target).replaceAll("\\", "/")) && existsSync(target);
      if (!address.startsWith("data:") && !known) missing.push(`${style}: ${address}`);
    }
  }
  expect(missing).toEqual([]);
});
