// The site's Worker (docs/architecture.md#hosting): the public R2 bucket's objects under /w/<key>,
// on the app's origin. Static assets are served without it, with public/_headers; it gets only
// /w/ and the paths no asset matches, and sets COOP/COEP on what it returns.

/** Cross-origin isolation, as public/_headers sets it on the assets. */
export const ISOLATION = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
};

/**
 * R2 keys are hash-named and locked, so an object never changes (docs/decisions/0013-immutable-r2-keys.md).
 * `no-transform` keeps Cloudflare from compressing it, which would drop `Content-Length` and break
 * range requests.
 */
const IMMUTABLE = "public, max-age=31536000, immutable, no-transform";

const PREFIX = "/w/";

export default {
  /**
   * @param {Request} request
   * @param {{ ASSETS: Fetcher, EDITIONS: R2Bucket }} env
   */
  async fetch(request, env) {
    const path = new URL(request.url).pathname;
    const response = path.startsWith(PREFIX)
      ? await fromR2(request, env.EDITIONS, decodeURIComponent(path.slice(PREFIX.length)))
      : await env.ASSETS.fetch(request);
    // A fetched response's headers are immutable: copy it to set them.
    const isolated = new Response(response.body, response);
    for (const [name, value] of Object.entries(ISOLATION)) isolated.headers.set(name, value);
    return isolated;
  },
};

/**
 * One R2 object, with ranges and conditional requests.
 * @param {Request} request
 * @param {R2Bucket} bucket
 * @param {string} key
 */
async function fromR2(request, bucket, key) {
  if (request.method !== "GET" && request.method !== "HEAD") {
    return new Response(null, { status: 405, headers: { Allow: "GET, HEAD" } });
  }
  if (key === "") return notFound();

  if (request.method === "HEAD") {
    const object = await bucket.head(key);
    if (object === null) return notFound();
    const headers = objectHeaders(object);
    headers.set("Content-Length", String(object.size));
    return new Response(null, { headers });
  }

  const range = parseRange(request.headers.get("Range"));
  let object;
  try {
    object = await bucket.get(key, { range, onlyIf: request.headers });
  } catch {
    // R2 may reject a range past the end rather than answer it.
    const head = await bucket.head(key);
    return head === null ? notFound() : unsatisfiable(head.size);
  }
  if (object === null) return notFound();

  const headers = objectHeaders(object);
  if (!("body" in object)) {
    // A precondition failed: R2 gives the object's metadata without its body.
    const unchanged = request.headers.has("If-None-Match") || request.headers.has("If-Modified-Since");
    return new Response(null, { status: unchanged ? 304 : 412, headers });
  }
  if (range) {
    const { offset, length } = resolveRange(range, object.size);
    if (length <= 0) {
      await object.body.cancel();
      return unsatisfiable(object.size);
    }
    headers.set("Content-Range", `bytes ${offset}-${offset + length - 1}/${object.size}`);
    headers.set("Content-Length", String(length));
    return new Response(object.body, { status: 206, headers });
  }
  headers.set("Content-Length", String(object.size));
  return new Response(object.body, { headers });
}

/** @param {R2Object} object */
function objectHeaders(object) {
  const headers = new Headers();
  object.writeHttpMetadata(headers);
  headers.set("ETag", object.httpEtag);
  headers.set("Accept-Ranges", "bytes");
  headers.set("Cache-Control", IMMUTABLE);
  return headers;
}

/**
 * A `Range` header with one byte range, as an R2 range; anything else is ignored, which HTTP
 * allows (the whole object is served).
 * @param {string | null} header
 * @returns {R2Range | undefined}
 */
function parseRange(header) {
  const match = /^bytes=(\d*)-(\d*)$/.exec(header?.trim() ?? "");
  if (!match || (match[1] === "" && match[2] === "")) return undefined;
  if (match[1] === "") return { suffix: Number(match[2]) };
  const offset = Number(match[1]);
  if (match[2] === "") return { offset };
  const last = Number(match[2]);
  return last < offset ? undefined : { offset, length: last - offset + 1 };
}

/**
 * A range as an offset and a length within the object; the length is 0 or less if it can't be
 * satisfied.
 * @param {R2Range} range
 * @param {number} size
 */
function resolveRange(range, size) {
  if ("suffix" in range) {
    const length = Math.min(range.suffix, size);
    return { offset: size - length, length };
  }
  const offset = range.offset ?? 0;
  const length = Math.min(range.length ?? size - offset, size - offset);
  return { offset, length };
}

/** @param {number} size */
function unsatisfiable(size) {
  return new Response(null, { status: 416, headers: { "Content-Range": `bytes */${size}` } });
}

function notFound() {
  return new Response("Not found\n", {
    status: 404,
    headers: { "Content-Type": "text/plain; charset=utf-8" },
  });
}
