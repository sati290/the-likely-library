// Whether the e2e tests that need the dev engine run: Vite's env files, as the build reads them.
import { fileURLToPath } from "node:url";
import { loadEnv } from "vite";
import { ENGINE_MODE } from "../edition";
import { withEngine as withBuild } from "../src/engine/fixtures";

export const withEngine = withBuild(
  loadEnv(ENGINE_MODE, fileURLToPath(new URL("..", import.meta.url)), "VITE_").VITE_DEV_ENGINE_HASH,
);
