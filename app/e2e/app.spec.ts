// The bare app (index.html) on the dev edition: the boot screen, the load into a new worker, the
// GGUF kept in the Cache API (src/engine/cache.ts), and the error screen's retry.
import { expect, test, type Page } from "@playwright/test";
import { STORE } from "../src/engine/cache";
import { golden, tinySha256 } from "../src/engine/fixtures";
import { ggufKey, r2Path } from "../src/engine/load";
import { withEngine } from "./engine";

/** The app on the tiny model, from the local R2 (./setup.ts), at the golden cap. */
const TINY = `/?gguf=${tinySha256}&cap=${golden.cap}`;
const TINY_PATH = r2Path(ggufKey("dev", tinySha256));

/** The size of the page's kept copy of `path`, or null. */
const kept = (page: Page, path: string) =>
  page.evaluate(async ([store, path]) => {
    const response = await (await caches.open(store)).match(path);
    return response ? (await response.arrayBuffer()).byteLength : null;
  }, [STORE, path] as const);

test("the page is cross-origin isolated and shows the edition it loads", async ({ page }) => {
  await page.goto("/");
  expect(await page.evaluate(() => crossOriginIsolated)).toBe(true);
  await expect(page.locator("#edition")).toHaveText("dev");
  await expect(page.locator("#engine")).toHaveText(withEngine ? /^dev\/[0-9a-f]{64}$/ : /^not built/);
});

test("a failed load goes to the error screen, and retries", async ({ page }) => {
  // Not in R2; without a dev engine built, the engine fails first, named the same.
  await page.goto(`/?gguf=${"0".repeat(64)}`);
  await expect(page.locator("#failure")).toHaveText(/^Download: /);
  await expect(page.locator("#advice")).toHaveText(/connection/);
  await page.getByRole("button", { name: "Retry" }).click();
  await expect(page.locator("#failure")).toHaveText(/^Download: /);
});

test.describe("on the dev engine", () => {
  test.skip(!withEngine, "no dev engine built: python tools/engine.py build");

  test("loads the model and keeps it", async ({ page }) => {
    await page.goto(TINY);
    await expect(page.locator("#cap")).toHaveText(golden.cap.toLocaleString("en"));
    await expect(page.locator("#boot")).toBeHidden();
    await expect.poll(() => kept(page, TINY_PATH)).toBeGreaterThan(0);
  });

  test("a kept copy that fails its hash is dropped, and the retry downloads it", async ({ page }) => {
    await page.goto(TINY);
    await expect(page.locator("#cap")).toBeVisible();
    await expect.poll(() => kept(page, TINY_PATH)).toBeGreaterThan(0);
    // Its last byte changed: the file parses, and fails only its SHA-256.
    const size = await page.evaluate(async ([store, path]) => {
      const cache = await caches.open(store);
      const response = (await cache.match(path))!;
      const bytes = new Uint8Array(await response.arrayBuffer());
      bytes[bytes.length - 1] ^= 1;
      await cache.put(path, new Response(bytes, { headers: response.headers }));
      return bytes.length;
    }, [STORE, TINY_PATH] as const);

    await page.reload();
    // DIAGNOSTIC (temporary): what WebKit shows after the reload, and what the store holds.
    await page.waitForFunction(() => document.querySelector("#failure")?.textContent || !document.querySelector<HTMLElement>("#home")!.hidden, null, { timeout: 15_000 }).catch(() => {});
    console.log("DIAG", test.info().project.name, JSON.stringify(await page.evaluate(async ([store, path]) => {
      const cache = await caches.open(store);
      const keys = (await cache.keys()).map((r) => r.url);
      const hit = await cache.match(path);
      const bytes = hit && new Uint8Array(await hit.arrayBuffer());
      return {
        failure: document.querySelector("#failure")!.textContent,
        home: !document.querySelector<HTMLElement>("#home")!.hidden,
        loading: !document.querySelector<HTMLElement>("#loading")!.hidden,
        bytes: document.querySelector("#bytes")!.textContent,
        keys,
        last: bytes && bytes[bytes.length - 1],
        vary: hit?.headers.get("vary"),
      };
    }, [STORE, TINY_PATH] as const)));
    await expect(page.locator("#failure")).toHaveText(/^File: /);
    expect(await kept(page, TINY_PATH)).toBeNull();
    await page.getByRole("button", { name: "Retry" }).click();
    await expect(page.locator("#cap")).toBeVisible();
    await expect.poll(() => kept(page, TINY_PATH)).toBe(size);
  });
});
