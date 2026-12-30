// The landing page with its 3D map, and without it: everything has to be there in still pictures too.

import { expect, test, withoutWebGL } from "./site.js";

const STILLS = ".step .still img";

async function expectStills(page) {
  await expect(page.locator("html")).not.toHaveClass(/live/);
  await expect(page.locator(".story canvas")).toBeHidden();
  const stills = await page.locator(STILLS).all();
  expect(stills.length).toBeGreaterThan(4);
  for (const still of stills) {
    await still.scrollIntoViewIfNeeded();
    await expect(still).toBeVisible();
    // expect.poll, because Playwright cannot wait for properties in Firefox when scripts are off.
    await expect.poll(() => still.evaluate((image) => image.complete && image.naturalWidth)).toBeGreaterThan(0);
  }
}

test("draws the 3D map, which changes from step to step", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium" && Boolean(process.env.CI), "may have no WebGL without a screen");
  await page.goto("./");
  await expect(page.locator("html")).toHaveClass(/live/);
  const canvas = page.locator(".story canvas");
  await expect(canvas).toBeInViewport();
  const picture = async (form) => {
    await page.getByRole("navigation", { name: "Forms of the map" }).getByRole("link", { name: form }).click();
    await page.waitForTimeout(2500);
    return canvas.screenshot();
  };
  const [chart, timeline] = [await picture("Org chart"), await picture("Timeline")];
  expect(chart.equals(timeline)).toBe(false);
});

test("adds a thought to the map", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium" && Boolean(process.env.CI), "may have no WebGL without a screen");
  await page.goto("./#your-turn");
  await page.getByLabel("Your thought").fill("Fog signal");
  await page.getByLabel("Your thought").press("Enter");
  const text = page.getByRole("group", { name: "The map as text" });
  await expect(text).toContainText("Fog signal");
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(text).not.toContainText("Fog signal");
});

test("takes no thought before the map is there", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium" && Boolean(process.env.CI), "may have no WebGL without a screen");
  let load;
  const loading = new Promise((resolve) => (load = resolve));
  await page.route("**/landing/scene/editing.js", async (route) => {
    await loading;
    await route.continue();
  });
  await page.goto("./#your-turn", { waitUntil: "commit" });
  const thought = page.getByLabel("Your thought");
  await expect(thought).toBeDisabled();
  load();
  await expect(thought).toBeEnabled();
});

test("never rests between two forms", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium" && Boolean(process.env.CI), "may have no WebGL without a screen");
  await page.goto("./");
  const story = page.locator(".story");
  await expect(story).toHaveAttribute("data-form", "mind-map");
  // As far as the second step ends and the third one begins, give or take a few pixels.
  for (const [position, form] of [[1.49, "org-chart"], [1.51, "fishbone"]]) {
    await page.evaluate((steps) => {
      const [track, view] = [document.querySelector(".track"), document.querySelector(".view")];
      const length = (track.offsetHeight - view.offsetHeight) / 6;
      scrollTo({ top: scrollY + track.getBoundingClientRect().top + steps * length, behavior: "instant" });
    }, position);
    await expect(story).toHaveAttribute("data-form", form);
    await expect(story).toHaveAttribute("data-moving", "false");
    // One text can be read, and it is the one of this form.
    await expect(page.locator(".step:not(.away)")).toHaveAttribute("id", form);
    await expect(page.locator(`#${form}`)).toHaveCSS("opacity", "1");
  }
});

test("keeps the way to the app in view", async ({ page }) => {
  await page.goto("./");
  for (const place of [".track", "#editor-title", ".site-footer"]) {
    await page.locator(place).evaluate((element) => element.scrollIntoView({ block: "end", behavior: "instant" }));
    await expect(page.getByRole("banner").getByRole("link", { name: "Open the app" })).toBeInViewport();
  }
});

test("stands still with reduced motion, and does not load three.js", async ({ page }) => {
  const scripts = [];
  page.on("request", (request) => scripts.push(request.url()));
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("./");
  await expectStills(page);
  expect(scripts.filter((url) => url.includes("/vendor/three/"))).toEqual([]);
});

test("works without WebGL", async ({ page }) => {
  await withoutWebGL(page);
  await page.goto("./");
  await expectStills(page);
});

test("works without scripts", async ({ browser, baseURL }) => {
  const context = await browser.newContext({ javaScriptEnabled: false, baseURL });
  const page = await context.newPage();
  await page.goto("./");
  await expectStills(page);
  await expect(page.getByRole("link", { name: "Open the app" }).first()).toBeVisible();
  await context.close();
});

test("plays the film of two people in one map only when asked", async ({ page, browserName }) => {
  const films = [];
  page.on("request", (request) => request.url().endsWith(".mp4") && films.push(request.url()));
  await page.goto("./#together");
  const film = page.getByLabel("Two people edit one map");
  await expect(film).toBeInViewport();
  await expect(film).toHaveJSProperty("paused", true);
  await expect(film).toHaveAttribute("preload", "none");
  // That is only a wish, and WebKit on Linux loads the film anyway.
  if (browserName !== "webkit") expect(films).toEqual([]);
  // Browsers for tests do not have this format on every system.
  test.skip(!(await film.evaluate((video) => video.canPlayType("video/mp4; codecs=avc1.640028"))), "cannot play it");
  await film.evaluate((video) => video.play());
  await expect.poll(() => film.evaluate((video) => video.currentTime)).toBeGreaterThan(0.2);
});
