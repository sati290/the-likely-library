import { expect, test } from "@playwright/test";

test("the page is cross-origin isolated and loads the dev engine from R2", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#isolated")).toHaveText("true");
  await expect(page.locator("#engine")).toHaveText(/^version \d+\.\d+\.\d+$/);
});
