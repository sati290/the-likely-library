// The built site in a real browser, served by `vite preview`: the Worker and the local R2 in
// workerd, where tools/engine.py put the dev engine and e2e/setup.ts the tiny test model. The same
// golden fingerprints in each browser (docs/architecture.md#validation). Playwright's WebKit isn't
// Safari, which is checked by hand.
import { defineConfig, devices } from "@playwright/test";

const PORT = 4173;

/** Each browser the tests run in; the deployed site's (playwright.deployed.config.ts) too. */
export const browsers = [
  { name: "chromium", use: { ...devices["Desktop Chrome"] } },
  { name: "firefox", use: { ...devices["Desktop Firefox"] } },
  { name: "webkit", use: { ...devices["Desktop Safari"] } },
];

export default defineConfig({
  testDir: "e2e",
  // The deployed site has its own config: playwright.deployed.config.ts.
  testIgnore: "deployed/**",
  globalSetup: "./e2e/setup.ts",
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? "github" : "list",
  // A failure keeps its trace and a screenshot in test-results/, which CI uploads.
  use: { baseURL: `http://localhost:${PORT}`, trace: "retain-on-failure", screenshot: "only-on-failure" },
  projects: browsers,
  webServer: {
    // Built here, in mode engine: the dev edition, on the dev engine (edition.ts).
    command: `npx --no-install vite build --mode engine && npx --no-install vite preview --port ${PORT} --strictPort`,
    url: `http://localhost:${PORT}`,
    reuseExistingServer: !process.env.CI,
  },
});
