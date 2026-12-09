/// <reference types="vite/client" />

/** The dev edition's engine, from .cache/engine/dev.json at build time (vite.config.ts). */
declare const DEV_ENGINE: import("./engine/load").EngineKeys | null;
