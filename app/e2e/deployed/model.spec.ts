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

  // Find, and open what it found: the text comes back, a span per token with its bits.
  await page.getByLabel("Text").fill(TEXT);
  await page.getByRole("button", { name: "Find" }).click();
  await expect(page.locator("#find-status")).toHaveText(/^Found: /, { timeout: RUN });
  const address = (await page.locator("#found").textContent())!;
  await page.getByRole("button", { name: "Open it" }).click();
  await expect(page.locator("#ending")).toHaveText(/^End of text\. /, { timeout: RUN });
  await expect(page.locator("#text")).toHaveText(TEXT);
  await expect(page.locator("#text span").first()).toHaveAttribute("title", /^\d+\.\d\d bits$/);
  expect(new URL(page.url()).hash).toBe(format(edition.name, address));

  // The self-test, then back to the document.
  await page.getByRole("button", { name: "Self-test" }).click();
  await expect(page.locator("#selftest-status")).toHaveText("Pass", { timeout: RUN });
  await expect(page.locator("#selftest-edition")).toHaveText(edition.name);
  await expect(page.locator("#selftest-fingerprint")).toHaveText(/^[0-9a-f]{8}$/);
  await page.keyboard.press("Escape");
  await expect(page.locator("#ending")).toHaveText(/^End of text\. /, { timeout: RUN });

  // A reload opens the document again, on the kept copy. (Playwright's WebKit drops the Cache API
  // across a reload, as e2e/app.spec.ts says: there it downloads again.)
  await page.reload();
  await expect(page.locator("#ending")).toHaveText(/^End of text\. /, { timeout: LOAD });
  await expect(page.locator("#text")).toHaveText(TEXT);

  // A link for another edition goes home, told why.
  const other = await context.newPage();
  await other.goto("/" + format("v0", address));
  await expect(other.locator("#home")).toBeVisible({ timeout: LOAD });
  await expect(other.locator("#notice")).toHaveText(new RegExp(`edition v0; this site serves ${edition.name}`));
});
