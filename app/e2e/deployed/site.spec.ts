// The deployed site serves what the deploy built: the edition `npm run deploy` bundles (edition.ts),
// cross-origin isolated, its files from R2 under /w/ with the headers docs/architecture.md#hosting
// asks for. Only a few bytes of each file: the model's load is model.spec.ts's, on the preview.
import { expect, test, type Page } from "@playwright/test";
import { deployEnv, editionName, loadEdition } from "../../edition";
import { ggufKey, r2Path } from "../../src/engine/load";

// As the deploy's build reads it: the default mode, the environment winning over .env.deploy.
const edition = loadEdition(editionName("production", deployEnv()));

/** A page of the site's origin that loads nothing: the Worker's 404 under /w/. The app's page
 * starts the model's 145 MB download as it opens. */
const BLANK = "/w/";

test("the page is cross-origin isolated and serves the deployed edition", async ({ page }) => {
  // The app's download, stopped where the browser lets a route see the worker's requests, and
  // otherwise cut off when the test ends: the page fails its load, showing the same edition.
  await page.route("**/*.gguf", (route) => route.abort());
  await page.goto("/");
  expect(await page.evaluate(() => crossOriginIsolated)).toBe(true);
  await expect(page.locator("#engine")).toHaveText(`WASM, 1 THREAD, ${edition.engine.slice(0, 8)}`);
});

/** Fetches `key` from the page, as the app does: same-origin, from a cross-origin isolated page. */
function fetchFromPage(page: Page, key: string, range?: string) {
  return page.evaluate(
    async ([path, range]) => {
      const response = await fetch(path, range ? { headers: { Range: range } } : {});
      const head = [...new Uint8Array(await response.arrayBuffer()).slice(0, 4)];
      return { status: response.status, headers: Object.fromEntries(response.headers), head };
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
  await page.goto(BLANK);
  const got = await fetchFromPage(page, ggufKey(edition.name, edition.gguf), "bytes=0-3");
  expect(got.status).toBe(206);
  expect(got.headers).toMatchObject({ ...isolatedAndImmutable, "content-range": expect.stringMatching(/^bytes 0-3\/\d+$/) });
  expect(String.fromCharCode(...got.head)).toBe("GGUF");
  // The loader reads the whole file and needs its Content-Length (src/engine/serve.ts): only the
  // headers of a full GET, its body cancelled.
  const full = await page.evaluate(async (path) => {
    const response = await fetch(path);
    await response.body?.cancel();
    return { status: response.status, length: response.headers.get("content-length") };
  }, r2Path(ggufKey(edition.name, edition.gguf)));
  expect(full).toEqual({ status: 200, length: got.headers["content-range"].split("/")[1] });
});

test("the engine's .wasm and glue are served as such", async ({ page }) => {
  await page.goto(BLANK);
  const key = `${edition.name}/${edition.engine}`;
  const [wasm, glue] = await Promise.all([
    fetchFromPage(page, `${key}.wasm`, "bytes=0-3"),
    fetchFromPage(page, `${key}.js`),
  ]);
  expect(wasm.status).toBe(206);
  expect(wasm.headers).toMatchObject({ ...isolatedAndImmutable, "content-type": "application/wasm" });
  expect(wasm.head).toEqual([0, 0x61, 0x73, 0x6d]);
  expect(glue.status).toBe(200);
  expect(glue.headers).toMatchObject({ ...isolatedAndImmutable, "content-type": expect.stringMatching(/javascript/) });
});
