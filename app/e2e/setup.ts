// Puts the tiny test model into the local R2 as a dev GGUF, `dev/<sha256>.gguf`, for the worker's
// test: the real one is 145 MB and not in CI's local R2.
import { execSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

export const TINY = fileURLToPath(new URL("../../engine/testdata/tiny.gguf", import.meta.url));
export const tinySha256 = () => createHash("sha256").update(readFileSync(TINY)).digest("hex");

export default function setup() {
  execSync(
    `npx --no-install cf r2 objects put dev/${tinySha256()}.gguf --bucket-name likely-editions --local ` +
      `--file "${TINY}" --content-type application/octet-stream`,
    { stdio: "inherit" },
  );
}
