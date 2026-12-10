// The deployed site, checked in each browser after `npm run deploy`: `npm run e2e:deployed`. Its
// URL is LIKELY_SITE_URL, from the environment or the root's git-ignored .env, as R2's URL is
// (docs/decisions/0029-r2-url-out-of-repo.md); nothing is served locally.
import { defineConfig } from "@playwright/test";
import { existsSync, readFileSync } from "node:fs";
import { parseEnv } from "node:util";
import { browsers } from "./playwright.config";

// The environment wins over the file. Only this one setting: the file also holds R2's keys.
const ENV = new URL("../.env", import.meta.url);
const site =
  process.env.LIKELY_SITE_URL ?? (existsSync(ENV) ? parseEnv(readFileSync(ENV, "utf-8")).LIKELY_SITE_URL : undefined);
if (!site || !URL.canParse(site)) {
  throw new Error(`LIKELY_SITE_URL: the deployed site's absolute URL, in the environment or ../.env; got ${site ?? "nothing"}`);
}

export default defineConfig({
  testDir: "e2e/deployed",
  reporter: "list",
  use: { baseURL: site },
  // The tests share nothing, and each waits on the network.
  fullyParallel: true,
  projects: browsers,
});
