// The site: the app's build as static assets, served directly with public/_headers, and the public
// R2 bucket under /w/ through worker/index.js, on the same origin (docs/architecture.md#hosting).
import { bindings, defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "likely-library",
    compatibilityDate: "2026-12-01",
    entrypoint: "./worker/index.js",
    // A pull request's version answers at its alias's preview URL (.github/workflows/preview.yml).
    previewUrls: true,
    assets: {
      // Only R2 goes through the Worker, so assets don't count as Worker requests; the Worker also
      // answers any path no asset matches.
      runWorkerFirst: ["/w/*"],
    },
    env: {
      ASSETS: bindings.assets(),
      // tools/cloudflare.py creates it; tools/edition.py cut (and weights.py upload, for dev) fill it.
      EDITIONS: bindings.r2({ name: "likely-editions" }),
    },
  },
});
