// The tiny test model and its golden documents, for the tests in Node and the browser
// (docs/architecture.md#validation). Data, and when the engine's tests run: the dev engine is
// ./testing.ts's.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

/** Whether the engine's tests run, given the dev engine's hash (VITE_DEV_ENGINE_HASH): with a build,
 * and always in CI, which builds it and fails without one
 * (docs/decisions/0054-app-dev-on-the-deployed-edition.md). */
export const withEngine = (hash: string | undefined): boolean => Boolean(hash) || Boolean(process.env.CI);

export const TINY = fileURLToPath(new URL("../../../engine/testdata/tiny.gguf", import.meta.url));
export const tiny = new Uint8Array(readFileSync(TINY));
export const tinySha256 = createHash("sha256").update(tiny).digest("hex");
export const golden = JSON.parse(
  readFileSync(fileURLToPath(new URL("../../../engine/testdata/golden.json", import.meta.url)), "utf8"),
) as {
  cap: number;
  documents: { address: string; tokens: number; end: "eot" | "cap"; fingerprint: string }[];
};
export const TEXT = "The library holds every text there is, and each one has an address of its own.";

/** A coder fingerprint as golden.json writes it. */
export const hex8 = (fingerprint: number) => fingerprint.toString(16).padStart(8, "0");

/** A download of `file` in chunks of 10,000 bytes, with its Content-Length; `onCancel` sees it
 * cancelled. */
export function chunked(file: Uint8Array, { status = 200, onCancel = () => {} } = {}): Response {
  let at = 0;
  const body = new ReadableStream<Uint8Array>({
    pull(c) {
      if (at < file.length) c.enqueue(file.slice(at, (at += 10_000)));
      else c.close();
    },
    cancel: onCancel,
  });
  return new Response(body, { status, headers: { "Content-Length": String(file.length) } });
}
