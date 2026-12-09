/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** The dev edition's engine build, by its `.wasm`'s SHA-256 (tools/engine.py sets it). */
  readonly VITE_DEV_ENGINE_HASH?: string;
}
