// A PR's preview reading on the deployed edition's real model, on Cloudflare: the load from R2,
// the copy kept in the Cache API, find, the self-test, the URL and a link for another edition
// (docs/architecture.md#validation). One test per browser, so the 145 MB GGUF downloads once: a
// new page in the same context shares the kept copy. The dev edition's tests (e2e/app.spec.ts)
// check what needs the tiny model. Only the preview runs it (`npm run e2e:preview`), not the smoke
// test after a deploy.
import { expect, test, type Page } from "@playwright/test";
import { deployEnv, editionName, loadEdition } from "../../edition";
import { STORE } from "../../src/engine/cache";
import { TEXT } from "../../src/engine/fixtures";
import { ggufKey, r2Path } from "../../src/engine/load";
import { format } from "../../src/url";

// As the build reads it: the default mode, the environment winning over .env.deploy.
const edition = loadEdition(editionName("production", deployEnv()));
const GGUF_PATH = r2Path(ggufKey(edition.name, edition.gguf));

/** The real model's download, and its load into the worker, from a cold cache. */
const LOAD = 5 * 60_000;
/** A short find, decode or self-test on the real model, in the slowest browser. */
const RUN = 2 * 60_000;

/** The size of the page's kept copy of the GGUF, or null. */
const kept = (page: Page) =>
  page.evaluate(async ([store, path]) => {
    const response = await (await caches.open(store)).match(path);
    return response ? (await response.arrayBuffer()).byteLength : null;
  }, [STORE, GGUF_PATH] as const);

test("reads on the real model: load, find, self-test, the URL", async ({ page, context }) => {
  test.setTimeout(15 * 60_000);

  await page.goto("/");
  expect(await page.evaluate(() => crossOriginIsolated)).toBe(true);
  await expect(page.locator("#edition")).toHaveText(edition.name);
  await expect(page.locator("#cap")).toBeVisible({ timeout: LOAD });
  await expect(page.locator("#boot")).toBeHidden();
  await expect.poll(() => kept(page), { timeout: RUN }).toBeGreaterThan(0);

  // Find, and open what it found: the text comes back, a span per token, shaded by its bits.
  await page.getByRole("button", { name: "F4 FIND" }).click();
  await page.locator("#find-text").fill(TEXT);
  await page.keyboard.press("Enter");
  await expect(page.locator("#status")).toHaveText(/^FOUND/, { timeout: RUN });
  const address = (await page.locator("#finder a").getAttribute("data-open"))!;
  await page.locator("#finder a").click();
  await expect(page.locator("#ending")).toHaveText(/END OF TEXT/, { timeout: RUN });
  await expect(page.locator("#text")).toHaveText(TEXT);
  await expect(page.locator("#text span").first()).toHaveAttribute("title", /^\d+\.\d\d bits$/);
  await expect(page.locator("#text span").first()).toHaveAttribute("style", /--s: ?[01]\.\d\d/);
  expect(new URL(page.url()).hash).toBe(format(edition.name, address));

  // The self-test, from options, back to them, then to the document. F5 opens them, not the
  // browser's reload.
  await page.keyboard.press("F5");
  await expect(page.locator("#options")).toBeVisible();
  await page.keyboard.press("t");
  const reference = edition.selftest ? "\\s+MATCHES REFERENCE\\s+PASS" : "";
  await expect(page.locator("#selftest-body")).toHaveText(new RegExp(`ROUND TRIP\\s+PASS\\s+SHORTEST ADDRESS\\s+PASS${reference}`), { timeout: RUN });
  await expect(page.locator("#selftest-body")).toHaveText(new RegExp(`FINGERPRINT [0-9a-f]{8}\\s+EDITION\\s+${edition.name}`));
  await page.keyboard.press("Escape");
  await expect(page.locator("#options")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator("#options")).toBeHidden();
  await expect(page.locator("#ending")).toHaveText(/END OF TEXT/, { timeout: RUN });

  // A reload opens the document again, on the kept copy. (Playwright's WebKit drops the Cache API
  // across a reload, as e2e/app.spec.ts says: there it downloads again.)
  await page.reload();
  await expect(page.locator("#ending")).toHaveText(/END OF TEXT/, { timeout: LOAD });
  await expect(page.locator("#text")).toHaveText(TEXT);

  // A link for another edition goes home, warned why, and the warning stays through help.
  const other = await context.newPage();
  await other.goto("/" + format("v0", address));
  await expect(other.locator("#home")).toBeVisible({ timeout: LOAD });
  const warning = `EDITION V0. THIS SITE HAS ${edition.name.toUpperCase()},`;
  await expect(other.locator("#warning")).toContainText(warning);
  await other.keyboard.press("F1");
  await other.keyboard.press("Escape");
  await expect(other.locator("#warning")).toContainText(warning);
});
