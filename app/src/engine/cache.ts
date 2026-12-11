// The GGUF kept in the Cache API, written while it loads, so a reload or a retry reads it from disk
// rather than the network (docs/decisions/0055-gguf-in-cache-api.md). Keys are `/w/` paths, which
// never change what they hold (docs/decisions/0013-immutable-r2-keys.md), so an entry never goes
// stale; one that fails the load as `File` is forgotten. Every GGUF stays: nothing is evicted.
import type { Sources } from "./serve";

/** The Cache API store the GGUFs are kept in. */
export const STORE = "likely-gguf";

/** `fetch` for the worker's `Sources`, through the store `open` gives. Without a store (the Cache
 * API refused, as in some private modes) it fetches; a store that fails to write is skipped. */
export function cached(
  fetch: (path: string) => Promise<Response>,
  open: () => Promise<Cache> = () => caches.open(STORE),
): Pick<Sources, "fetch" | "forget"> {
  let store: Promise<Cache | undefined> | undefined;
  // `then`, so a missing `caches` (not a secure context) is a refusal too, not a throw.
  const cache = () => (store ??= Promise.resolve().then(open).catch(() => undefined));
  /** Writes under way: `forget` waits for one, so it can't land after the delete. */
  const writes = new Map<string, Promise<unknown>>();

  return {
    async fetch(path) {
      const c = await cache();
      const hit = await c?.match(path).catch(() => undefined);
      if (hit) return hit;
      const response = await fetch(path);
      if (!c || response.status !== 200 || !response.body) return response;
      const [mine, theirs, drop] = split(response.body);
      // A `put` that fails without reading to the end, or cancelling, must not hold the load back.
      const write = c.put(path, new Response(theirs, response)).catch(drop);
      writes.set(path, write);
      void write.then(() => writes.get(path) === write && writes.delete(path));
      return new Response(mine, response);
    },
    async forget(path) {
      await writes.get(path);
      await (await cache())?.delete(path).catch(() => {});
    },
  };
}

/** Two streams of `body`'s chunks: the first is read, the second follows it, at most a few chunks
 * behind. Unlike `tee`, the first's cancel cancels the download and errors the second, so a stopped
 * load leaves no entry (`put` stores a body only once it has ended); and the second's cancel, or
 * the third value's call (a store that failed to write), leaves the first going on alone. */
function split(
  body: ReadableStream<Uint8Array>,
): [ReadableStream<Uint8Array>, ReadableStream<Uint8Array>, () => void] {
  const reader = body.getReader();
  let copy!: ReadableStreamDefaultController<Uint8Array>;
  let dropped = false;
  /** Wakes a read of the first waiting for the second to catch up. */
  let wake = () => {};
  /** The second no longer followed: the first goes on alone. */
  const drop = () => {
    dropped = true;
    wake();
  };
  const second = new ReadableStream<Uint8Array>(
    {
      start: (c) => void (copy = c),
      pull: () => wake(),
      cancel: drop,
    },
    { highWaterMark: 4 },
  );
  const first = new ReadableStream<Uint8Array>({
    async pull(c) {
      while (!dropped && (copy.desiredSize ?? 1) <= 0) await new Promise<void>((resolve) => (wake = resolve));
      let chunk: ReadableStreamReadResult<Uint8Array>;
      try {
        chunk = await reader.read();
      } catch (error) {
        if (!dropped) copy.error(error);
        throw error;
      }
      if (chunk.done) {
        if (!dropped) copy.close();
        c.close();
      } else {
        // The same bytes to both: the loader copies a chunk in, and nothing transfers it.
        if (!dropped) copy.enqueue(chunk.value);
        c.enqueue(chunk.value);
      }
    },
    cancel(reason) {
      if (!dropped) copy.error(reason);
      return reader.cancel(reason);
    },
  });
  return [first, second, drop];
}
