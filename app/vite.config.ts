// The app's build and dev server. The Cloudflare plugin runs worker/index.js and a local R2 in
// workerd, for `vite dev` and `vite preview` alike (docs/decisions/0046-cloudflare-vite-plugin.md).
import { cloudflare } from "@cloudflare/vite-plugin";
import { defineConfig } from "vite";
import { ISOLATION } from "./worker/index.js";

export default defineConfig({
  plugins: [cloudflare()],
  server: {
    // The dev server's own modules don't get public/_headers (`vite preview` and production do).
    headers: ISOLATION,
    // src/engine/dev.ts imports the dev engine's keys from the repo's .cache/.
    fs: { allow: [".", "../.cache/engine"] },
  },
});
