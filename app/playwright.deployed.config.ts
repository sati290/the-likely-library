// The deployed site, checked in each browser after `npm run deploy`: `npm run e2e:deployed`. Its
// URL is LIKELY_SITE_URL (site.ts); nothing is served locally.
import { defineConfig } from "@playwright/test";
import { browsers } from "./playwright.config";
import { siteUrl } from "./site";

export default defineConfig({
  testDir: "e2e/deployed",
  // A test.only left in would quietly skip the rest of the smoke test after a deploy.
  forbidOnly: !!process.env.CI,
  reporter: "list",
  use: { baseURL: siteUrl() },
  // The tests share nothing, and each waits on the network.
  fullyParallel: true,
  projects: browsers,
});
