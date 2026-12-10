import { expect, test, type Page } from "@playwright/test";
import { fileURLToPath } from "node:url";
import { loadEnv } from "vite";
import { ENGINE_MODE } from "../edition";
import { golden, TEXT, tinySha256, withEngine as withBuild } from "../src/engine/fixtures";

/** Whether the engine's tests run: Vite's env files, as the build reads them. */
const withEngine = withBuild(loadEnv(ENGINE_MODE, fileURLToPath(new URL("..", import.meta.url)), "VITE_").VITE_DEV_ENGINE_HASH);

test("the page is cross-origin isolated", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#isolated")).toHaveText("true");
  await expect(page.locator("#engine")).toHaveText(withEngine ? /^dev\/[0-9a-f]{64}$/ : /^not built/);
});

test.describe("on the dev engine", () => {
  test.skip(!withEngine, "no dev engine built: python tools/engine.py build");

  /** Loads the tiny model, from the local R2 (./setup.ts), into a new worker; on a new page unless
   * `goto` is false. */
  async function loadTiny(page: Page, goto = true) {
    if (goto) await page.goto("/");
    await page.getByLabel("GGUF").fill(tinySha256);
    await page.getByLabel("Cap").fill(String(golden.cap));
    await page.getByRole("button", { name: "Load" }).click();
    await expect(page.locator("#status")).toHaveText(`loaded, cap ${golden.cap} tokens`);
  }

  test("the worker decodes the golden documents", async ({ page }) => {
    await loadTiny(page);
    for (const g of golden.documents) {
      await page.getByLabel("Address").fill(g.address);
      await page.getByRole("button", { name: "Open" }).click();
      await expect(page.locator("#status")).toHaveText(
        new RegExp(`^ended ${g.end}, ${g.tokens} tokens, fingerprint ${g.fingerprint}, `),
      );
    }
  });

  test("the worker finds a text, and opens what it found", async ({ page }) => {
    await loadTiny(page);
    await page.getByLabel("Text").fill(TEXT);
    await page.getByRole("button", { name: "Find" }).click();
    await expect(page.locator("#status")).toHaveText(/^found, /);
    await page.getByRole("button", { name: "Open" }).click();
    await expect(page.locator("#status")).toHaveText(/^ended eot, /);
    await expect(page.locator("#text")).toHaveText(TEXT);
  });

  test("a failed load, then a load in a new worker", async ({ page }) => {
    await page.goto("/");
    await page.getByLabel("GGUF").fill("0".repeat(64));
    await page.getByRole("button", { name: "Load" }).click();
    await expect(page.locator("#status")).toHaveText(/^failed: Download: /);
    await loadTiny(page, false);
  });
});
