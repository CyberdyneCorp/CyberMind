// What all tests share: the list of pages, and a page that reports errors and requests to other hosts.

import { readdirSync } from "node:fs";
import { resolve } from "node:path";
import { test as base, expect } from "@playwright/test";

export { expect };
export const PUBLIC = resolve(import.meta.dirname, process.env.SITE_PUBLIC ?? "../public");

/** All HTML files as addresses relative to the site, without index.html. */
export const PAGES = readdirSync(PUBLIC, { recursive: true })
  .map((file) => file.replaceAll("\\", "/"))
  .filter((file) => file.endsWith(".html"))
  .map((file) => file.replace(/(^|\/)index\.html$/, "$1"))
  .sort();

/**
 * The app is not a document: app.spec.js tests it. The licences of the Rust library come with the compiler as they
 * are. mdBook needs the last two pages only inside others.
 */
const PARTS = ["app/", "app/licences/rust-library.html", "docs/toc.html", "docs/print.html"];
export const DOCUMENTS = PAGES.filter((page) => !PARTS.includes(page));

// mdBook sets an empty function that Chrome no longer runs. It has no effect on the page.
const HARMLESS = /unload is not allowed in this document/;

function watch(page, problems, home) {
  page.on("console", (message) => {
    if (message.type() === "error" && !HARMLESS.test(message.text())) problems.push(`console: ${message.text()}`);
  });
  page.on("pageerror", (error) => problems.push(`script: ${error.message}`));
  page.on("response", (response) => {
    if (response.status() >= 400) problems.push(`${response.status()}: ${response.url()}`);
  });
  page.on("request", (request) => {
    const url = new URL(request.url());
    const local = ["data:", "blob:"].includes(url.protocol) || url.href.startsWith(home);
    if (!local) problems.push(`request outside the site: ${url.href}`);
  });
}

/** Fails every test in which the page has an error or asks another host for something. */
export const test = base.extend({
  page: async ({ page, baseURL }, use) => {
    const problems = [];
    watch(page, problems, baseURL);
    await use(page);
    expect(problems).toEqual([]);
  },
});

/** Pages opened from now on cannot draw in 3D. */
export function withoutWebGL(page) {
  return page.addInitScript(() => {
    const getContext = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = function (kind, ...rest) {
      return kind.startsWith("webgl") ? null : getContext.call(this, kind, ...rest);
    };
  });
}
