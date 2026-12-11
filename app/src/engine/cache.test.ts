// ./cache.ts in Node, on an in-memory Cache: Node has no Cache API.
import { describe, expect, it } from "vitest";
import { cached } from "./cache";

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

/** A fetch of FILE in chunks of 10,000 bytes, counting its calls and its cancels. */
function network(status = 200) {
  const calls = { fetched: 0, cancelled: 0 };
  const fetch = async () => {
    calls.fetched++;
    let at = 0;
    const body = new ReadableStream<Uint8Array>({
      pull(c) {
        if (at < FILE.length) c.enqueue(FILE.slice(at, (at += 10_000)));
        else c.close();
      },
      cancel: () => void calls.cancelled++,
    });
    return new Response(body, { status, headers: { "Content-Length": String(FILE.length) } });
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

  it("keeps only a full response", async () => {
    const cache = new MemoryCache();
    const sources = cached(network(206).fetch, async () => cache as unknown as Cache);
    await bytes(await sources.fetch(PATH));
    await settled();
    expect(cache.entries.size).toBe(0);
  });

  it("fetches without a store", async () => {
    const { fetch, calls } = network();
    const sources = cached(fetch, () => Promise.reject(new DOMException("denied", "SecurityError")));
    expect(await bytes(await sources.fetch(PATH))).toEqual(FILE);
    await sources.forget(PATH);
    expect(calls.fetched).toBe(1);
  });
});
