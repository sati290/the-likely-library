// The deployed site serves what the deploy built: the edition in app/.env.deploy, cross-origin
// isolated, its files from R2 under /w/ with the headers docs/architecture.md#hosting asks for.
// Only a few bytes of the GGUF: loading the model is checked by hand.
import { expect, test } from "@playwright/test";
import { readFileSync } from "node:fs";
import { readEdition } from "../../edition";
import { r2Path } from "../../src/engine/load";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf-8");
const name = process.env.VITE_EDITION || /^VITE_EDITION=(.+)$/m.exec(read("../../.env.deploy"))![1].trim();
const edition = readEdition(name, read(`../../../editions/${name}.toml`));

test("the page is cross-origin isolated and serves the deployed edition", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#isolated")).toHaveText("true");
  await expect(page.locator("#engine")).toHaveText(`${edition.name}/${edition.engine}`);
});

/** Fetches `key` from the page, so the browser's own COEP and CORP rules apply. */
async function fetchFromPage(page: import("@playwright/test").Page, key: string, range?: string) {
  await page.goto("/");
  return page.evaluate(
    async ([path, range]) => {
      const response = await fetch(path, range ? { headers: { Range: range } } : {});
      const body = new Uint8Array(await response.arrayBuffer());
      return { status: response.status, headers: Object.fromEntries(response.headers), size: body.length, head: [...body.slice(0, 4)] };
    },
    [r2Path(key), range] as const,
  );
}

const isolatedAndImmutable = {
  "cross-origin-opener-policy": "same-origin",
  "cross-origin-embedder-policy": "require-corp",
  "cache-control": "public, max-age=31536000, immutable, no-transform",
};

test("the GGUF answers a range request", async ({ page }) => {
  const got = await fetchFromPage(page, `${edition.name}/${edition.gguf}.gguf`, "bytes=0-3");
  expect(got.status).toBe(206);
  expect(got.headers).toMatchObject({ ...isolatedAndImmutable, "content-range": expect.stringMatching(/^bytes 0-3\/\d+$/) });
  expect(String.fromCharCode(...got.head)).toBe("GGUF");
});

test("the engine's .wasm and glue are served as such", async ({ page }) => {
  const key = `${edition.name}/${edition.engine}`;
  const wasm = await fetchFromPage(page, `${key}.wasm`);
  expect(wasm.status).toBe(200);
  expect(wasm.headers).toMatchObject({ ...isolatedAndImmutable, "content-type": "application/wasm" });
  expect(wasm.head).toEqual([0, 0x61, 0x73, 0x6d]);
  const glue = await fetchFromPage(page, `${key}.js`);
  expect(glue.status).toBe(200);
  expect(glue.headers).toMatchObject({ ...isolatedAndImmutable, "content-type": expect.stringMatching(/javascript/) });
});
