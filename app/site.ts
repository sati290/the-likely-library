// The deployed site's URL, LIKELY_SITE_URL, kept out of the repo as R2's URL is
// (docs/decisions/0029-r2-url-out-of-repo.md): from the environment, else the root's git-ignored .env.
import { existsSync, readFileSync } from "node:fs";
import { parseEnv } from "node:util";

const ENV = new URL("../.env", import.meta.url);

/** The deployed site's absolute URL; throws if it isn't set. Only this setting: .env also holds R2's keys. */
export function siteUrl(): string {
  const site =
    process.env.LIKELY_SITE_URL ??
    (existsSync(ENV) ? parseEnv(readFileSync(ENV, "utf-8")).LIKELY_SITE_URL : undefined);
  if (!site || !URL.canParse(site)) {
    throw new Error(`LIKELY_SITE_URL: the deployed site's absolute URL, in the environment or ../.env; got ${site ?? "nothing"}`);
  }
  return site;
}
