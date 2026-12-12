/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** The dev edition's engine build, by its `.wasm`'s SHA-256 (tools/engine.py sets it). */
  readonly VITE_DEV_ENGINE_HASH?: string;
  /** The commit built, its first 6 characters, then its branch unless it's main (vite.config.ts). */
  readonly VITE_COMMIT: string;
}

declare module "virtual:edition" {
  /** The edition this build serves (edition.ts). */
  const edition: import("../edition").Edition;
  export default edition;
}
