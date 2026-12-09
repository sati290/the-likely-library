// The site's contract (docs/architecture.md#hosting), in the Workers runtime with a local R2. The
// requests go to the Worker, not through the asset routing, so public/_headers is checked as text.
import { env, exports } from "cloudflare:workers";
import { beforeAll, describe, expect, it } from "vitest";
import headersFile from "../public/_headers?raw";
import { ISOLATION } from "./index.js";

const KEY = "dev/0123abcd.gguf";
const BYTES = new Uint8Array(1000).map((_, i) => i % 251);

/** @param {string} path @param {RequestInit} [init] */
const get = (path, init) => exports.default.fetch(`https://example.com${path}`, init);

beforeAll(async () => {
  await env.EDITIONS.put(KEY, BYTES, {
    httpMetadata: {
      contentType: "application/octet-stream",
      contentDisposition: 'attachment; filename="Tiny.gguf"',
    },
  });
});

function expectIsolated(response) {
  expect(response.headers.get("Cross-Origin-Opener-Policy")).toBe("same-origin");
  expect(response.headers.get("Cross-Origin-Embedder-Policy")).toBe("require-corp");
}

describe("static assets", () => {
  it("are isolated by public/_headers, with the Worker's headers on every path", () => {
    const rules = headersFile
      .split(/\r?\n/)
      .filter((line) => line.trim() && !line.startsWith("#"));
    expect(rules).toEqual([
      "/*",
      ...Object.entries(ISOLATION).map(([name, value]) => `  ${name}: ${value}`),
    ]);
  });

  it("serves the page through the Worker's fallback, cross-origin isolated", async () => {
    const response = await get("/");
    expect(response.status).toBe(200);
    expect(await response.text()).toContain("The Likely Library");
    expectIsolated(response);
  });

  it("isolates a missing path too", async () => {
    const response = await get("/nothing-here");
    expect(response.status).toBe(404);
    expectIsolated(response);
  });
});

describe("/w/: R2", () => {
  it("serves a whole object, uncompressed, with its length and metadata", async () => {
    const response = await get(`/w/${KEY}`, { headers: { "Accept-Encoding": "gzip, br" } });
    expect(response.status).toBe(200);
    expect(response.headers.get("Content-Length")).toBe("1000");
    expect(response.headers.get("Content-Encoding")).toBeNull();
    expect(response.headers.get("Content-Type")).toBe("application/octet-stream");
    expect(response.headers.get("Content-Disposition")).toBe('attachment; filename="Tiny.gguf"');
    expect(response.headers.get("Accept-Ranges")).toBe("bytes");
    expect(response.headers.get("Cache-Control")).toBe(
      "public, max-age=31536000, immutable, no-transform",
    );
    expect(response.headers.get("ETag")).toMatch(/^".+"$/);
    expectIsolated(response);
    expect(new Uint8Array(await response.arrayBuffer())).toEqual(BYTES);
  });

  it.each([
    ["bytes=0-3", 0, 4],
    ["bytes=990-", 990, 10],
    ["bytes=-5", 995, 5],
    ["bytes=998-5000", 998, 2],
  ])("serves the range %s", async (range, offset, length) => {
    const response = await get(`/w/${KEY}`, { headers: { Range: range } });
    expect(response.status).toBe(206);
    expect(response.headers.get("Content-Range")).toBe(
      `bytes ${offset}-${offset + length - 1}/1000`,
    );
    expect(response.headers.get("Content-Length")).toBe(String(length));
    expectIsolated(response);
    expect(new Uint8Array(await response.arrayBuffer())).toEqual(
      BYTES.slice(offset, offset + length),
    );
  });

  it.each(["bytes=1000-", "bytes=2000-2001", "bytes=-0"])("refuses the range %s", async (range) => {
    const response = await get(`/w/${KEY}`, { headers: { Range: range } });
    expect(response.status).toBe(416);
    expect(response.headers.get("Content-Range")).toBe("bytes */1000");
    expectIsolated(response);
  });

  it.each(["bytes=0-1,5-6", "bytes=5-2", "items=0-1"])("ignores the range %s", async (range) => {
    const response = await get(`/w/${KEY}`, { headers: { Range: range } });
    expect(response.status).toBe(200);
    expect(response.headers.get("Content-Length")).toBe("1000");
    expect(new Uint8Array(await response.arrayBuffer())).toEqual(BYTES);
  });

  it("answers HEAD with the length and no body", async () => {
    const response = await get(`/w/${KEY}`, { method: "HEAD" });
    expect(response.status).toBe(200);
    expect(response.headers.get("Content-Length")).toBe("1000");
    expectIsolated(response);
  });

  it.each(["GET", "HEAD"])("answers %s with 304 to a matching If-None-Match", async (method) => {
    const etag = (await get(`/w/${KEY}`, { method: "HEAD" })).headers.get("ETag");
    const response = await get(`/w/${KEY}`, { method, headers: { "If-None-Match": etag } });
    expect(response.status).toBe(304);
    expectIsolated(response);
  });

  it.each(["GET", "HEAD"])("answers %s with 412 to a failed If-Unmodified-Since", async (method) => {
    const response = await get(`/w/${KEY}`, {
      method,
      headers: { "If-None-Match": '"other"', "If-Unmodified-Since": "Mon, 01 Jan 2001 00:00:00 GMT" },
    });
    expect(response.status).toBe(412);
    expectIsolated(response);
  });

  it("gives 404 for a missing key or a malformed one, and 405 for a write", async () => {
    for (const path of ["/w/", "/w/dev/missing.gguf", "/w/%E0%A4%A"]) {
      const response = await get(path);
      expect(response.status).toBe(404);
      expectIsolated(response);
    }
    const response = await get(`/w/${KEY}`, { method: "PUT", body: "x" });
    expect(response.status).toBe(405);
    expect(response.headers.get("Allow")).toBe("GET, HEAD");
  });
});
