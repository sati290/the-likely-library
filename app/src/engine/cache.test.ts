// ./cache.ts in Node, on an in-memory Cache: Node has no Cache API.
import { describe, expect, it } from "vitest";
import { cached } from "./cache";
import { chunked } from "./fixtures";

const PATH = "/w/test/abc.gguf";
const FILE = new Uint8Array(25_000).map((_, i) => i % 251);

/** A Cache that, like the browser's, stores a body only once it has been read to its end. */
class MemoryCache {
  entries = new Map<string, { bytes: Uint8Array; init: ResponseInit }>();
  async match(path: string) {
    const entry = this.entries.get(path);
    return entry && new Response(entry.bytes.slice(), entry.init);
  }
  async put(path: string, response: Response) {
    const bytes = new Uint8Array(await response.arrayBuffer());
    this.entries.set(path, { bytes, init: { status: response.status, headers: response.headers } });
  }
  async delete(path: string) {
    return this.entries.delete(path);
  }
}

/** A fetch of FILE, counting its calls and its cancels. */
function network(status = 200) {
  const calls = { fetched: 0, cancelled: 0 };
  const fetch = async () => {
    calls.fetched++;
    return chunked(FILE, { status, onCancel: () => void calls.cancelled++ });
  };
  return { fetch, calls };
}

const bytes = async (response: Response) => new Uint8Array(await response.arrayBuffer());
/** Lets the store's write finish. */
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("cached", () => {
  it("keeps a download, and reads it back without the network", async () => {
    const cache = new MemoryCache();
    const { fetch, calls } = network();
    const sources = cached(fetch, async () => cache as unknown as Cache);
    const first = await sources.fetch(PATH);
    expect(first.headers.get("Content-Length")).toBe(String(FILE.length));
    expect(await bytes(first)).toEqual(FILE);
    await settled();
    const again = await sources.fetch(PATH);
    expect(again.headers.get("Content-Length")).toBe(String(FILE.length));
    expect(await bytes(again)).toEqual(FILE);
    expect(calls.fetched).toBe(1);
  });

  it("keeps nothing of a download cancelled halfway, and stops it", async () => {
    const cache = new MemoryCache();
    const { fetch, calls } = network();
    const sources = cached(fetch, async () => cache as unknown as Cache);
    const reader = (await sources.fetch(PATH)).body!.getReader();
    await reader.read();
    await reader.cancel();
    await settled();
    expect(calls.cancelled).toBe(1);
    expect(cache.entries.size).toBe(0);
  });

  it("forgets a kept file, even one still being written", async () => {
    const cache = new MemoryCache();
    const sources = cached(network().fetch, async () => cache as unknown as Cache);
    const response = await sources.fetch(PATH);
    const read = bytes(response);
    const forgot = sources.forget(PATH);
    await read;
    await forgot;
    expect(cache.entries.size).toBe(0);
  });

  it("loads on when the store stops writing halfway", async () => {
    const cache = new MemoryCache();
    // Out of room after a chunk: the store cancels what it was reading.
    cache.put = async (_, response) => {
      const reader = response.body!.getReader();
      await reader.read();
      await reader.cancel();
      throw new DOMException("full", "QuotaExceededError");
    };
    const sources = cached(network().fetch, async () => cache as unknown as Cache);
    expect(await bytes(await sources.fetch(PATH))).toEqual(FILE);
    expect(cache.entries.size).toBe(0);
  });

  it("loads on when the store refuses a write without reading it", async () => {
    const cache = new MemoryCache();
    cache.put = async () => {
      throw new DOMException("refused", "InvalidStateError");
    };
    const sources = cached(network().fetch, async () => cache as unknown as Cache);
    expect(await bytes(await sources.fetch(PATH))).toEqual(FILE);
    await sources.forget(PATH);
  });

  it("keeps only a full response", async () => {
    const cache = new MemoryCache();
    const sources = cached(network(206).fetch, async () => cache as unknown as Cache);
    await bytes(await sources.fetch(PATH));
    await settled();
    expect(cache.entries.size).toBe(0);
  });

  it("fetches when opening the store throws", async () => {
    const { fetch, calls } = network();
    const sources = cached(fetch, () => {
      throw new ReferenceError("caches is not defined");
    });
    expect(await bytes(await sources.fetch(PATH))).toEqual(FILE);
    expect(calls.fetched).toBe(1);
  });

  it("fetches without a store", async () => {
    const { fetch, calls } = network();
    const sources = cached(fetch, () => Promise.reject(new DOMException("denied", "SecurityError")));
    expect(await bytes(await sources.fetch(PATH))).toEqual(FILE);
    await sources.forget(PATH);
    expect(calls.fetched).toBe(1);
  });
});
