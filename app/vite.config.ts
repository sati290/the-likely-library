// The app's build and dev server. The Cloudflare plugin runs worker/index.js and a local R2 in
// workerd, for `vite dev` and `vite preview` alike (docs/decisions/0046-cloudflare-vite-plugin.md);
// in `vite dev` on a cut edition, /w/ comes from the deployed site instead (site-proxy.ts).
import { cloudflare } from "@cloudflare/vite-plugin";
import { execSync } from "node:child_process";
import { defineConfig } from "vite";
import { edition } from "./edition.ts";
import { siteProxy } from "./site-proxy.ts";

/** The commit built, for the self-test panel, and its branch unless it's main: LIKELY_COMMIT and
 * LIKELY_BRANCH if set (a PR's preview builds GitHub's merge commit, so they name the PR's head),
 * else git's. */
function commit(): string {
  const git = (args: string) => execSync(`git ${args}`, { encoding: "utf8" }).trim();
  try {
    const sha = (process.env.LIKELY_COMMIT || git("rev-parse HEAD")).slice(0, 6);
    // `HEAD` when detached: no branch to name.
    const branch = process.env.LIKELY_BRANCH || git("rev-parse --abbrev-ref HEAD");
    return branch === "main" || branch === "HEAD" ? sha : `${sha} ${branch}`;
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
