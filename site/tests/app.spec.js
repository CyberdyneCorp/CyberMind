// The real editor. It draws on one canvas, so there are no elements to look for. These tests press keys and then
// check what the app stored or downloaded, and that the picture changed.
//
// Not covered: whether the picture is right, panels and buttons on the canvas, dragging, touch, export formats
// other than .cybermind, and the assistant, which needs a key. The Rust tests cover the editor itself.

import { readFile } from "node:fs/promises";
import { expect, test } from "./site.js";

const map = (page) => page.locator("canvas");

/** Starts the app with nothing stored: every test has its own browser profile. */
async function start(page) {
  await page.goto("app/");
  await isReady(page);
}

async function isReady(page) {
  // The app sets the title when it draws its window for the first time.
  await expect(page).toHaveTitle(/ — CyberMind$/, { timeout: 45_000 });
  await expect(map(page)).toBeVisible();
}

/** The document in the storage of the browser, where the app saves it shortly after every change. */
function storedDocument(page) {
  return page.evaluate(async () => {
    const result = (request) =>
      new Promise((resolve, reject) => {
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
      });
    const database = await result(indexedDB.open("cybermind", 1));
    const store = database.transaction("sessions").objectStore("sessions");
    const session = await result(store.get("cybermind.session"));
    database.close();
    return session ? JSON.parse(JSON.parse(session).document) : null;
  });
}

const titles = (sheet) => sheet.topics.map((topic) => topic.title);

async function expectStored(page, check) {
  // Nothing is stored before the first change.
  const holds = (document) => document !== null && check(document);
  await expect.poll(async () => holds(await storedDocument(page))).toBe(true);
}

async function addTopic(page, title) {
  await page.keyboard.press("Tab");
  await page.keyboard.type(title);
  await page.keyboard.press("Enter");
}

test("shows a message while it loads", async ({ page }) => {
  let release;
  const held = new Promise((resolve) => (release = resolve));
  await page.route("**/*.wasm", async (route) => {
    await held;
    await route.continue();
  });
  await page.goto("app/", { waitUntil: "commit" });
  await expect(page.getByRole("status")).toContainText("Loading CyberMind");
  release();
  await isReady(page);
  await expect(page.getByRole("status")).toBeHidden();
});

test("starts below the bar that leads back to the site", async ({ page }) => {
  await start(page);
  const bar = await page.getByRole("navigation", { name: "Site" }).boundingBox();
  const canvas = await map(page).boundingBox();
  const window = page.viewportSize();
  expect(canvas.y).toBeGreaterThanOrEqual(bar.y + bar.height);
  expect(canvas.y + canvas.height).toBeCloseTo(window.height, 0);
  expect(canvas.width).toBe(window.width);
  await page.getByRole("link", { name: "CyberMind site" }).click();
  await expect(page).toHaveURL(/\/CyberMind\/$/);
});

test("adds a topic from the keyboard and draws it", async ({ page }) => {
  await start(page);
  const before = await map(page).screenshot();
  await addTopic(page, "Buy lamp oil");
  await expectStored(page, (document) => titles(document.sheets[0]).includes("Buy lamp oil"));
  const after = await map(page).screenshot();
  expect(after.equals(before)).toBe(false);
});

test("makes a flowchart sheet with shapes and a connector", async ({ page }) => {
  await start(page);
  await page.keyboard.press("ControlOrMeta+Alt+f");
  await expectStored(page, (document) => document.sheets.length === 2);
  await addTopic(page, "Check the lamp");
  await expectStored(page, ({ sheets: [, sheet] }) => {
    const added = sheet.topics.find((topic) => topic.title === "Check the lamp");
    return sheet.diagram.kind === "flowchart" && sheet.relationships?.some((line) => line.to === added?.id);
  });
});

test("presents in full screen and still hears the keyboard", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium", "Only Chromium goes to full screen without a screen");
  await start(page);
  const isFull = () => page.evaluate(() => document.fullscreenElement !== null);
  await page.keyboard.press("F5");
  await expect.poll(isFull).toBe(true);
  await expect(page.getByRole("navigation", { name: "Site" })).toBeHidden();
  const canvas = await map(page).boundingBox();
  expect(canvas.height).toBeCloseTo(page.viewportSize().height, 0);
  await page.keyboard.press("f");
  await expect.poll(isFull).toBe(false);
  // Ends the presentation, or the topic would not be added.
  await page.keyboard.press("Escape");
  await addTopic(page, "After presenting");
  await expectStored(page, (document) => titles(document.sheets[0]).includes("After presenting"));
});

test("still has the map after a reload", async ({ page }) => {
  await start(page);
  await addTopic(page, "Before the reload");
  await expectStored(page, (document) => titles(document.sheets[0]).includes("Before the reload"));
  await page.reload();
  await isReady(page);
  // What is stored now comes from the app again, not from before the reload.
  await addTopic(page, "After the reload");
  await expectStored(page, (document) => titles(document.sheets[0]).includes("After the reload"));
  expect(titles((await storedDocument(page)).sheets[0])).toContain("Before the reload");
});

test("saves a file and opens it again", async ({ page }, testInfo) => {
  await start(page);
  await addTopic(page, "In the file");
  const downloading = page.waitForEvent("download");
  await page.keyboard.press("ControlOrMeta+s");
  const download = await downloading;
  expect(download.suggestedFilename()).toMatch(/\.cybermind$/);
  const file = testInfo.outputPath("saved.cybermind");
  await download.saveAs(file);
  expect(titles(JSON.parse(await readFile(file, "utf8")).sheets[0])).toContain("In the file");

  const choosing = page.waitForEvent("filechooser");
  await page.keyboard.press("ControlOrMeta+o");
  await (await choosing).setFiles(file);
  await expect(page).toHaveTitle("saved — CyberMind");
});

test("shows the licences of the libraries beside the app", async ({ page, context }) => {
  await start(page);
  const opening = context.waitForEvent("page");
  await page.keyboard.press("ControlOrMeta+k");
  await page.keyboard.type("licences");
  await page.keyboard.press("Enter");
  const licences = await opening;
  await expect(licences.getByRole("heading", { level: 1 })).toHaveText(/^Licences of CyberMind \d/);
  await expect(licences.getByRole("row", { name: /^gpui \d/ })).toBeVisible();
  await licences.getByRole("link", { name: "Rust standard library" }).click();
  await expect(licences.getByRole("heading", { level: 1 })).toContainText("Rust Standard Library");
  await expect(map(page)).toBeVisible();
});
