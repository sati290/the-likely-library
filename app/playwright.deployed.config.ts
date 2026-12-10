// The deployed site, checked in each browser after `npm run deploy`: `npm run e2e:deployed`. Its
// URL is LIKELY_SITE_URL, from the environment or the root's git-ignored .env, as R2's URL is
// (docs/decisions/0029-r2-url-out-of-repo.md); nothing is served locally.
import { defineConfig, devices } from "@playwright/test";
import { existsSync } from "node:fs";

// The environment wins over the file.
const ENV = new URL("../.env", import.meta.url);
if (existsSync(ENV)) process.loadEnvFile(ENV);
const site = process.env.LIKELY_SITE_URL;
if (!site) throw new Error("LIKELY_SITE_URL: the deployed site's URL, in the environment or ../.env");

export default defineConfig({
  testDir: "e2e/deployed",
  reporter: "list",
  use: { baseURL: site },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "firefox", use: { ...devices["Desktop Firefox"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
});
