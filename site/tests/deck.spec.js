// The presentation, used from the keyboard as a speaker does.

import { expect, test, withoutWebGL } from "./site.js";

const slide = (page, number) => page.locator(`[id="${number}"].slide`);

async function expectSlide(page, number) {
  await expect(page).toHaveURL(new RegExp(`#${number}$`));
  // The others are out of reach for the keyboard and for screen readers.
  await expect(page.locator(".slide:not([inert])")).toHaveCount(1);
  await expect(slide(page, number)).not.toHaveAttribute("inert");
  await expect(slide(page, number)).toBeInViewport();
}

async function press(page, ...keys) {
  for (const key of keys) await page.keyboard.press(key);
}

test.beforeEach(async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("presentation/");
  await expect(page).toHaveTitle(/^1\. /);
});

test("goes through all slides with the keyboard", async ({ page }) => {
  const count = await page.locator(".slide").count();
  for (let number = 2; number <= count; number += 1) {
    await press(page, "ArrowRight");
    await expectSlide(page, number);
  }
  await press(page, "ArrowRight");
  await expectSlide(page, count);
  await press(page, "Home");
  await expectSlide(page, 1);
  await press(page, "End");
  await expectSlide(page, count);
  await press(page, "PageUp");
  await expectSlide(page, count - 1);
  await press(page, "Shift+Space", "Space", "Space");
  await expectSlide(page, count);
});

test("opens at the slide of the address, and Back returns", async ({ page }) => {
  await page.goto("presentation/#3");
  await page.reload();
  await expectSlide(page, 3);
  await press(page, "ArrowRight");
  await expectSlide(page, 4);
  await page.goBack();
  await expectSlide(page, 3);
});

test("has an overview, notes and help", async ({ page }) => {
  await press(page, "o");
  await expect(page.getByRole("navigation", { name: "All slides" })).toBeVisible();
  await page.getByRole("link", { name: /^5 / }).press("Enter");
  await expectSlide(page, 5);
  await press(page, "n");
  await expect(page.getByRole("complementary", { name: "Speaker notes" })).toBeVisible();
  await press(page, "Escape");
  await expect(page.getByRole("complementary", { name: "Speaker notes" })).toBeHidden();
  await press(page, "?");
  await expect(page.getByRole("dialog")).toBeVisible();
  await press(page, "Escape");
  await expect(page.getByRole("dialog")).toBeHidden();
});

test("shows one drawing at a time, and says which", async ({ page }) => {
  await press(page, "ArrowRight");
  const choices = slide(page, 2).getByRole("group", { name: "Question to the plan" }).getByRole("button");
  const drawings = slide(page, 2).locator(".drawings img");
  await expect(choices).toHaveCount(await drawings.count());
  for (const [index, choice] of (await choices.all()).entries()) {
    await choice.click();
    await expect(choice).toHaveAttribute("aria-pressed", "true");
    await expect(drawings.nth(index)).toBeVisible();
    await expect(drawings.filter({ visible: true })).toHaveCount(1);
  }
});

test("shows a slide after the title was seen again", async ({ page }) => {
  await press(page, "n", "n", "ArrowRight", "Home", "n", "n", "End");
  await expectSlide(page, await page.locator(".slide").count());
  await expect(page.locator(".slide").last().getByRole("heading")).toBeInViewport();
});

test("gives the keyboard back from the editor, which has no bar of the site", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium" && Boolean(process.env.CI), "may have no WebGL without a screen");
  await page.goto("presentation/#9");
  await page.reload();
  await page.getByRole("button", { name: "Start the editor here" }).click();
  const editor = page.frameLocator("iframe");
  await expect(editor.locator("canvas")).toBeVisible({ timeout: 45_000 });
  await expect(editor.locator("#site-bar")).toBeHidden();
  await expect(page.locator("iframe")).toBeFocused();
  await press(page, "ArrowRight");
  await expectSlide(page, 9);
  await press(page, "Control+F6");
  await expect(page.getByRole("button", { name: "Close the editor" })).toBeFocused();
  await press(page, "Enter");
  await expect(page.locator("iframe")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Start the editor here" })).toBeFocused();
});

test("works without WebGL, and then does not load three.js", async ({ page }) => {
  // The page from before this test may still be loading three.js.
  await page.goto("about:blank");
  await withoutWebGL(page);
  const scripts = [];
  page.on("request", (request) => scripts.push(request.url()));
  await page.goto("presentation/");
  await press(page, "ArrowRight");
  await expectSlide(page, 2);
  await press(page, "o");
  await expect(page.locator("html")).toHaveClass(/list/);
  expect(scripts.filter((url) => url.includes("/vendor/three/"))).toEqual([]);
});

test("is an article with all slides without scripts", async ({ browser, baseURL }) => {
  const context = await browser.newContext({ javaScriptEnabled: false, baseURL });
  const page = await context.newPage();
  await page.goto("presentation/");
  for (const one of await page.locator(".slide").all()) await expect(one).toBeVisible();
  await context.close();
});
