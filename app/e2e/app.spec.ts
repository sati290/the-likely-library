// The app (index.html) on the dev edition: the boot screen, the load into a new worker, the
// GGUF kept in the Cache API (src/engine/cache.ts), the error screen's retry, and reading: the
// golden documents, a random one, find, the self-test; the URL, back/forward and the keys.
import { expect, test, type Page } from "@playwright/test";
import { STORE } from "../src/engine/cache";
import { golden, TEXT, tinySha256 } from "../src/engine/fixtures";
import { ggufKey, r2Path } from "../src/engine/load";
import { format } from "../src/url";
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

/** Opens `address` from the address field. */
const open = async (page: Page, address: string) => {
  await page.getByLabel("Address").fill(address);
  await page.getByRole("button", { name: "Open", exact: true }).click();
};

/** Expects the golden document `g` shown to its end: shown, as a hidden document keeps its text. */
const ended = async (page: Page, g: (typeof golden.documents)[number]) => {
  await expect(page.locator("#document")).toBeVisible();
  await expect(page.locator("#ending")).toHaveText(new RegExp(`fingerprint ${g.fingerprint}$`, "i"));
};

test("the page is cross-origin isolated and shows the edition it loads", async ({ page }) => {
  await page.goto("/");
  expect(await page.evaluate(() => crossOriginIsolated)).toBe(true);
  await expect(page.locator("#edition")).toHaveText("dev");
  await expect(page.locator("#engine")).toHaveText(withEngine ? /^WASM, 1 THREAD, [0-9a-f]{8}$/ : /^NOT BUILT/);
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

  test("a kept copy that fails its hash is dropped, and the retry downloads it", async ({ page, browserName }) => {
    // Playwright's WebKit loses the store across a reload (CI found it empty after one, with no
    // load having failed), so the kept copy never reaches the worker. Safari is checked by hand.
    test.skip(browserName === "webkit", "Playwright's WebKit doesn't keep the Cache API across a reload");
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
    await expect(page.locator("#failure")).toHaveText(/^File: /);
    expect(await kept(page, TINY_PATH)).toBeNull();
    await page.getByRole("button", { name: "Retry" }).click();
    await expect(page.locator("#cap")).toBeVisible();
    await expect.poll(() => kept(page, TINY_PATH)).toBe(size);
  });

  test("decodes the golden documents", async ({ page }) => {
    await page.goto(TINY);
    for (const g of golden.documents) {
      await open(page, g.address);
      await ended(page, g);
      await expect(page.locator("#status")).toHaveText(new RegExp(`, ${g.tokens} tokens, .*: ${g.end === "eot" ? "end of text" : "token limit"}$`));
    }
  });

  test("finds a text, and opens what it found", async ({ page }) => {
    await page.goto(TINY);
    await page.getByLabel("Text").fill(TEXT);
    await page.getByRole("button", { name: "Find" }).click();
    await expect(page.locator("#find-status")).toHaveText(/^Found: /);
    await page.getByRole("button", { name: "Open it" }).click();
    await expect(page.locator("#ending")).toHaveText(/^End of text\. /);
    await expect(page.locator("#text")).toHaveText(TEXT);
    // A span per token, its bits as its title.
    await expect(page.locator("#text span").first()).toHaveAttribute("title", /^\d+\.\d\d bits$/);
  });

  test("passes the self-test, then goes back to the document", async ({ page }) => {
    const [a] = golden.documents;
    await page.goto(TINY);
    await open(page, a.address);
    await ended(page, a);
    await page.getByRole("button", { name: "Self-test" }).click();
    await expect(page.locator("#selftest-status")).toHaveText("Pass");
    await expect(page.locator("#selftest-edition")).toHaveText("dev");
    await expect(page.locator("#selftest-fingerprint")).toHaveText(/^[0-9a-f]{8}$/);
    await page.keyboard.press("Escape");
    await ended(page, a);
  });

  test("opens a random document, and says why a malformed address can't open", async ({ page }) => {
    await page.goto(TINY);
    await page.getByRole("button", { name: "Random" }).click();
    await expect(page.locator("#status")).toHaveText(/^Page 1 of 1, \d+ tokens, [\d.]+ bits on this page, address \d+ characters: /);
    const text = await page.locator("#text").textContent();
    await open(page, "abc!");
    await expect(page.locator("#notice")).toHaveText(/is not an address character/);
    await expect(page.locator("#text")).toHaveText(text!);
  });

  test("the URL follows the document open: back, forward and reload", async ({ page }) => {
    const [a, b] = golden.documents;
    await page.goto(TINY);
    await open(page, a.address);
    await ended(page, a);
    expect(new URL(page.url()).hash).toBe(format("dev", a.address));
    await open(page, b.address);
    await ended(page, b);
    await page.goBack();
    await ended(page, a);
    await page.goBack();
    await expect(page.locator("#home")).toBeVisible();
    await page.goForward();
    await ended(page, a);
    await page.reload();
    await ended(page, a);
    expect(new URL(page.url()).hash).toBe(format("dev", a.address));
  });

  test("a link for another edition goes home, told why", async ({ page }) => {
    await page.goto(TINY + format("v0", golden.documents[0].address));
    await expect(page.locator("#home")).toBeVisible();
    await expect(page.locator("#notice")).toHaveText(/edition v0; this site serves dev/);
  });

  test("the keys open, find and leave find", async ({ page }) => {
    const [a] = golden.documents;
    await page.goto(TINY);
    await expect(page.locator("#home")).toBeVisible();
    await page.getByLabel("Address").fill(a.address);
    await page.keyboard.press("F2");
    await ended(page, a);
    await page.keyboard.press("F4");
    await expect(page.getByLabel("Text")).toBeFocused();
    await page.keyboard.type(TEXT);
    await page.keyboard.press("Enter");
    await expect(page.locator("#find-status")).toHaveText(/^Found: /);
    await page.keyboard.press("Escape");
    await expect(page.locator("#document")).toBeVisible();
    await page.keyboard.press("F3");
    await expect(page).not.toHaveURL(new RegExp(`a=${a.address}$`));
  });
});
