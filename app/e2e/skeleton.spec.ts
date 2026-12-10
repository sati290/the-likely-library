import { expect, test, type Page } from "@playwright/test";
import { golden, TEXT, tinySha256 } from "../src/engine/fixtures";

test("the page is cross-origin isolated", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#isolated")).toHaveText("true");
  await expect(page.locator("#engine")).toHaveText(/^dev\/[0-9a-f]{64}$/);
});

/** Loads the tiny model, from the local R2 (./setup.ts), into the page's worker. */
async function loadTiny(page: Page) {
  await page.goto("/");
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
  await page.getByLabel("GGUF").fill(tinySha256);
  await page.getByLabel("Cap").fill(String(golden.cap));
  await page.getByRole("button", { name: "Load" }).click();
  await expect(page.locator("#status")).toHaveText(`loaded, cap ${golden.cap} tokens`);
});
