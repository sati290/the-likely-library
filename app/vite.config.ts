// The app's build and dev server. The Cloudflare plugin runs worker/index.js and a local R2 in
// workerd, for `vite dev` and `vite preview` alike (docs/decisions/0046-cloudflare-vite-plugin.md);
// in `vite dev` on a cut edition, /w/ comes from the deployed site instead (site-proxy.ts).
import { cloudflare } from "@cloudflare/vite-plugin";
import { defineConfig } from "vite";
import { edition } from "./edition.ts";
import { siteProxy } from "./site-proxy.ts";

export default defineConfig({
  plugins: [siteProxy(), cloudflare(), edition()],
  // The engine's Web Worker as a module, as in dev: it imports the engine's glue at runtime.
  worker: { format: "es" },
  server: {
    // The dev server's own modules don't get public/_headers (`vite preview` and production do),
    // so the same cross-origin isolation here.
    headers: {
      "Cross-Origin-Opener-Policy": "same-origin",
      "Cross-Origin-Embedder-Policy": "require-corp",
    },
  },
});
