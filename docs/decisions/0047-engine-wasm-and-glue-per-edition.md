# 0047. An edition's engine is its `.wasm` and glue in R2; the app is typed by the `.d.ts`

Status: accepted (2026-12-09) · Topic: editions · Supersedes: —

**Decision:** an edition's engine is likely-wasm's `.wasm` together with the wasm-bindgen JS glue
generated from it, both in R2 under hash-named keys (`<edition>/<sha256>.wasm`, `.js`). The app
imports the glue at runtime from `/w/` and never bundles it. The app's types come from the `.d.ts`
generated with it, committed in `app/`. A frozen edition's engine is a golden build, uploaded once
by hand, and its record pins the hashes; nothing has to rebuild to them. The dev edition's engine is
whatever the current build gives, under whatever hashes that build has.

**Why:**
- Each edition's engine is kept apart from app deploys ([0013](0013-immutable-r2-keys.md)), and the
  glue goes with it: its imports are wasm-bindgen's own, which change between wasm-bindgen versions,
  so another build's glue can't be relied on to run this `.wasm`.
- The generated `.d.ts` types the engine exactly as built, with nothing written by hand. Committing
  it lets the app type-check without Rust, and CI rebuilds the engine and fails if it changed.
- Pinning an uploaded build rather than a reproducible one keeps toolchain or path differences from
  changing an edition.

**Rejected:**
- **The engine built into the app's bundle:** every app deploy would ship an engine, and old
  editions would break with the next engine change.
- **Only the `.wasm` in R2, with the glue bundled in the app:** the app could open only editions
  built by its own wasm-bindgen version with an identical API.
- **A hand-written TypeScript interface for the engine:** a second copy of the API to keep in step.
- **Reproducible builds checked against the record:** needs the same toolchain and paths everywhere,
  for no gain once the golden build is in R2.
