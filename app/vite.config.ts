// The app's build and dev server. The Cloudflare plugin runs worker/index.js and a local R2 in
// workerd, for `vite dev` and `vite preview` alike (docs/decisions/0046-cloudflare-vite-plugin.md).
import { cloudflare } from "@cloudflare/vite-plugin";
import { fileURLToPath } from "node:url";
import { defineConfig, normalizePath, type Plugin } from "vite";
import { ISOLATION } from "./worker/index.js";

/** The dev engine's keys, which src/engine/dev.ts imports (tools/engine.py writes them). */
const DEV_ENGINE = normalizePath(fileURLToPath(new URL("../.cache/engine/dev.json", import.meta.url)));

/**
 * Vite sees changes to dev.json once it's imported, but not the file's first appearance outside its
 * root: restart the dev server then, so the glob finds it.
 */
const devEngine = (): Plugin => ({
  name: "likely-dev-engine",
  configureServer(server) {
    server.watcher.add(DEV_ENGINE);
    server.watcher.on("add", (path) => {
      if (normalizePath(path) === DEV_ENGINE) void server.restart();
    });
  },
});

export default defineConfig({
  plugins: [cloudflare(), devEngine()],
  server: {
    // The dev server's own modules don't get public/_headers (`vite preview` and production do).
    headers: ISOLATION,
    // src/engine/dev.ts imports the dev engine's keys from the repo's .cache/.
    fs: { allow: [".", "../.cache/engine"] },
  },
});
