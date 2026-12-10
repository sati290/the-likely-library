// Two projects: the Worker in the Workers runtime on a local R2 (worker/), and the app's own
// modules in Node (src/, and the build's edition.ts). The Playwright tests (e2e/) run apart: `npm run e2e`.
import { cloudflareTest } from "@cloudflare/vitest-plugin";
import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    projects: [
      {
        plugins: [
          cloudflareTest({
            config: "./cloudflare.config.ts",
            // The build decides what the assets are; the Worker's tests need only an assets binding.
            miniflare: { assets: { directory: "./public", binding: "ASSETS" } },
          }),
        ],
        test: { name: "worker", include: ["worker/**/*.test.js"] },
      },
      {
        test: { name: "app", include: ["src/**/*.test.ts", "edition.test.ts"], environment: "node" },
      },
    ],
  },
});
