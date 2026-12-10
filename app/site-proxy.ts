// `npm run dev`, on the deployed edition: /w/ forwarded to the deployed site, so app work needs no engine
// build and no GGUF on disk (docs/decisions/0054-app-dev-on-the-deployed-edition.md). Vite's own
// `server.proxy` never sees /w/: the Cloudflare plugin hands it to the local Worker first, so this
// runs before that plugin.
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import type { ReadableStream } from "node:stream/web";
import type { Plugin } from "vite";
import { ENGINE_MODE } from "./edition.ts";
import { siteUrl } from "./site.ts";

/** What the loader's range and conditional requests need passed on. */
const FORWARD = ["range", "if-match", "if-none-match", "if-modified-since", "if-unmodified-since"];
/** The upstream connection's own headers, not the response's. */
const HOP = new Set(["connection", "keep-alive", "transfer-encoding"]);

/** In `vite dev` in any mode but engine (which serves `dev`), /w/ from the deployed site. */
export function siteProxy(): Plugin {
  return {
    name: "likely-site-proxy",
    apply: (_, env) => env.command === "serve" && !env.isPreview,
    enforce: "pre",
    configureServer(server) {
      if (server.config.mode === ENGINE_MODE) return;
      const site = siteUrl();
      server.middlewares.use("/w/", async (req, res, next) => {
        // Connect also mounts "/w/" on /w, /w.<ext> and any case; the Worker serves only /w/.
        if (!req.originalUrl?.startsWith("/w/")) return next();
        // Identity, so the body is passed on as served, its Content-Length right.
        const headers: Record<string, string> = { "accept-encoding": "identity" };
        for (const name of FORWARD) if (req.headers[name]) headers[name] = String(req.headers[name]);
        // A page that drops a download (a reload mid-GGUF) drops it upstream too.
        const abort = new AbortController();
        res.on("close", () => abort.abort());
        try {
          const upstream = await fetch(new URL(req.originalUrl, site), { method: req.method, headers, signal: abort.signal });
          res.writeHead(upstream.status, Object.fromEntries([...upstream.headers].filter(([name]) => !HOP.has(name))));
          if (upstream.body) await pipeline(Readable.fromWeb(upstream.body as ReadableStream), res);
          else res.end();
        } catch (error) {
          // The page gone (aborted) has no one to tell; else Vite's 500, if nothing is sent yet.
          if (!res.headersSent && !abort.signal.aborted) next(error);
          else res.destroy();
        }
      });
    },
  };
}
