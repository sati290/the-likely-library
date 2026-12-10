// The app's build and dev server. The Cloudflare plugin runs worker/index.js and a local R2 in
// workerd, for `vite dev` and `vite preview` alike (docs/decisions/0046-cloudflare-vite-plugin.md).
import { cloudflare } from "@cloudflare/vite-plugin";
import { defineConfig } from "vite";
import { edition } from "./edition.ts";

export default defineConfig({
  plugins: [cloudflare(), edition()],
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
