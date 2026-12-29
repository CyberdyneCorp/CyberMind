import { defineConfig, devices } from "@playwright/test";

// Not the port of `build.py --serve`, so both can run at the same time.
const PORT = Number(process.env.SITE_PORT ?? 8796);
const PUBLIC = process.env.SITE_PUBLIC ?? "../public";

const chromium = {
  ...devices["Desktop Chrome"],
  // The whole browser instead of the smaller headless one: it draws like the one people use.
  channel: "chromium",
  // Machines without a graphics processor, such as those of GitHub Actions, draw WebGL in software.
  launchOptions: { args: ["--enable-unsafe-swiftshader"] },
};

// The app needs WebGL 2 or WebGPU, which these two may lack on a machine without a screen.
const testIgnore = process.env.CI ? ["links.spec.js", "app.spec.js"] : ["links.spec.js"];
// The pages of the docs share one template, so the first one stands for all.
const grepInvert = /\/docs\/.+\.html/;

export default defineConfig({
  testDir: ".",
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  workers: process.env.CI ? 2 : 4,
  timeout: 60_000,
  expect: { timeout: 15_000 },
  reporter: [["list"], ["html", { open: "never" }]],
  use: {
    baseURL: `http://127.0.0.1:${PORT}/CyberMind/`,
    // Traces of many failures can fill a disk.
    trace: process.env.CI ? "retain-on-failure" : "off",
    screenshot: "only-on-failure",
  },
  webServer: {
    command: `python3 ../build.py --no-build --serve --port ${PORT} --out ${PUBLIC}`,
    url: `http://127.0.0.1:${PORT}/CyberMind/`,
  },
  projects: [
    { name: "chromium", use: chromium },
    // Files are the same in every browser, so links.spec.js runs only once.
    { name: "firefox", use: devices["Desktop Firefox"], testIgnore, grepInvert },
    { name: "webkit", use: devices["Desktop Safari"], testIgnore, grepInvert },
  ],
});
