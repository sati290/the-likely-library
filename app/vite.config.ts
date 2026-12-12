// The app's build and dev server. The Cloudflare plugin runs worker/index.js and a local R2 in
// workerd, for `vite dev` and `vite preview` alike (docs/decisions/0046-cloudflare-vite-plugin.md);
// in `vite dev` on a cut edition, /w/ comes from the deployed site instead (site-proxy.ts).
import { cloudflare } from "@cloudflare/vite-plugin";
import { execSync } from "node:child_process";
import { defineConfig } from "vite";
import { edition } from "./edition.ts";
import { siteProxy } from "./site-proxy.ts";

/** The commit built, for the self-test panel: LIKELY_COMMIT if set (a PR's preview builds GitHub's
 * merge commit, so it names the PR's head), else git's HEAD. */
function commit(): string {
  try {
    return (process.env.LIKELY_COMMIT || execSync("git rev-parse HEAD", { encoding: "utf8" })).trim().slice(0, 6);
  } catch {
    return "unknown";
  }
}

export default defineConfig({
  plugins: [siteProxy(), cloudflare(), edition()],
  define: { "import.meta.env.VITE_COMMIT": JSON.stringify(commit()) },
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
