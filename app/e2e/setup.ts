// Puts the tiny test model into the local R2 as a dev GGUF, `dev/<sha256>.gguf`, for the worker's
// test: the real one is 145 MB and not in CI's local R2.
import { execSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { TINY, tinySha256 } from "../src/engine/fixtures";

export default function setup() {
  execSync(
    `npx --no-install cf r2 objects put dev/${tinySha256}.gguf --bucket-name likely-editions --local ` +
      `--file "${TINY}" --content-type application/octet-stream`,
    // From app/, where the cf config is, wherever Playwright was started.
    { stdio: "inherit", cwd: fileURLToPath(new URL("..", import.meta.url)) },
  );
}
