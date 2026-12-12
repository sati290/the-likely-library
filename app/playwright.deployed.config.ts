// The deployed site in each browser, at LIKELY_SITE_URL (site.ts); nothing is served locally. After
// `npm run deploy`, the smoke test: `npm run e2e:deployed` (e2e/deployed/site.spec.ts). On a PR's
// preview, all of e2e/deployed/, the real model too: `npm run e2e:preview`.
import { defineConfig } from "@playwright/test";
import { browsers } from "./playwright.config";
import { siteUrl } from "./site";

export default defineConfig({
  testDir: "e2e/deployed",
  // A test.only left in would quietly skip the rest of the smoke test after a deploy.
  forbidOnly: !!process.env.CI,
  reporter: "list",
  // A failure keeps its trace and a screenshot in test-results/, which CI uploads.
  use: { baseURL: siteUrl(), trace: "retain-on-failure", screenshot: "only-on-failure" },
  // The tests share nothing, and each waits on the network.
  fullyParallel: true,
  projects: browsers,
});
