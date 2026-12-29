// Holds for every page, whoever wrote it: no errors, no other hosts, fits a phone, accessible.

import AxeBuilder from "@axe-core/playwright";
import { DOCUMENTS, expect, test } from "./site.js";

// Rules of WCAG 2.2 A and AA. The other rules of axe are advice.
const RULES = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
// A checkbox in the page template of mdBook that is announced as a button.
const FROM_MDBOOK = "#mdbook-sidebar-toggle";
const PHONE = { width: 360, height: 740 };

async function scrollThrough(page) {
  // Pictures with loading="lazy" are asked for only when they come near.
  await page.evaluate(async () => {
    for (let y = 0; y < document.documentElement.scrollHeight; y += innerHeight / 2) {
      scrollTo({ top: y, behavior: "instant" });
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
  });
}

function brokenPictures() {
  const pictures = [...document.images].filter((image) => image.complete && image.currentSrc);
  return pictures.filter((image) => image.naturalWidth === 0).map((image) => image.currentSrc);
}

for (const name of DOCUMENTS) {
  test.describe(`/${name}`, () => {
    test("loads without errors or other hosts", async ({ page }) => {
      await page.goto(name);
      await expect(page).toHaveTitle(/CyberMind/);
      await scrollThrough(page);
      await page.waitForLoadState("networkidle");
      expect(await page.evaluate(brokenPictures)).toEqual([]);
    });

    test("fits a phone", async ({ page }) => {
      await page.setViewportSize(PHONE);
      await page.goto(name);
      await page.evaluate(() => document.fonts.ready);
      const width = await page.evaluate(() => document.documentElement.scrollWidth);
      expect(width).toBeLessThanOrEqual(PHONE.width);
    });

    for (const colorScheme of ["light", "dark"]) {
      // With preload, axe loads imported styles again, from the wrong folder.
      test(`is accessible in ${colorScheme}`, async ({ page }) => {
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        await page.goto(name);
        await page.evaluate(() => document.fonts.ready);
        const axe = new AxeBuilder({ page }).options({ preload: false }).withTags(RULES).exclude(FROM_MDBOOK);
        const { violations } = await axe.analyze();
        const found = violations.map(({ id, nodes }) => `${id}: ${nodes.map((node) => node.target).join(", ")}`);
        expect(found).toEqual([]);
      });
    }
  });
}
