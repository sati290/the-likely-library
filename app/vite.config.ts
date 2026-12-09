// The app's build and dev server. The Cloudflare plugin runs worker/index.js and a local R2 in
// workerd, for `vite dev` and `vite preview` alike (docs/decisions/0046-cloudflare-vite-plugin.md).
import { cloudflare } from "@cloudflare/vite-plugin";
import { existsSync, readFileSync } from "node:fs";
import { defineConfig } from "vite";
import { ISOLATION } from "./worker/index.js";

// The dev edition's engine keys, which tools/engine.py writes; null until it has run.
const devEngine = new URL("../.cache/engine/dev.json", import.meta.url);
const DEV_ENGINE = existsSync(devEngine) ? JSON.parse(readFileSync(devEngine, "utf-8")) : null;

export default defineConfig({
  plugins: [cloudflare()],
  define: { DEV_ENGINE: JSON.stringify(DEV_ENGINE) },
  // The dev server's own modules don't get public/_headers (`vite preview` and production do).
  server: { headers: ISOLATION },
});
