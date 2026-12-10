# 0047. An edition's engine is its `.wasm` and glue in R2; the app is typed by the `.d.ts`

Status: accepted (2026-12-09); its upload by hand superseded by [0053](0053-one-command-cuts-an-edition.md) · Topic: editions · Supersedes: —

**Decision:** an edition's engine is likely-wasm's `.wasm` together with the wasm-bindgen JS glue
generated from it: one build, named by the `.wasm`'s SHA-256, both files in R2 under that one hash
(`<edition>/<sha256>.wasm`, `.js`). The app imports the glue at runtime from `/w/` and never bundles
it. The app's types come from the `.d.ts` generated with it, committed in `app/`. A frozen edition's
engine is a golden build, uploaded once by hand, and its record pins that hash; nothing has to
rebuild to it. The dev edition's engine is whatever the current build gives, and the app gets its
hash from `VITE_DEV_ENGINE_HASH`.

**Why:**
- Each edition's engine is kept apart from app deploys ([0013](0013-immutable-r2-keys.md)), and the
  glue goes with it: its imports are wasm-bindgen's own, which change between wasm-bindgen versions,
  so another build's glue can't be relied on to run this `.wasm`.
- One hash for the pair: the glue works with its own `.wasm` only, so they're one artifact, and one
  name can't pair a glue with another build's `.wasm`. The `.wasm`'s hash, since it's what decides
  what an address opens; the lock refuses a second, different glue under a name already taken.
- The dev engine's hash as a Vite variable: Vite reads it from `app/.env.local` in every mode and
  restarts on a change, and CI or a deploy can set it the same way.
- The generated `.d.ts` types the engine exactly as built, with nothing written by hand. Committing
  it lets the app type-check without Rust, and CI rebuilds the engine and fails if it changed.
- Pinning an uploaded build rather than a reproducible one keeps toolchain or path differences from
  changing an edition.

**Rejected:**
- **The engine built into the app's bundle:** every app deploy would ship an engine, and old
  editions would break with the next engine change.
- **Only the `.wasm` in R2, with the glue bundled in the app:** the app could open only editions
  built by its own wasm-bindgen version with an identical API.
- **Each file named by its own hash:** two values that must always travel together, with nothing
  tying them.
- **A hash over both files:** covers a different glue for the identical `.wasm`, which needs a
  different wasm-bindgen that leaves the `.wasm` unchanged; it costs the plain link to the `.wasm`.
- **The dev keys in a file under `.cache/`, imported by the app:** the app reaching outside `app/`,
  and a watcher of our own to see the first build.
- **A hand-written TypeScript interface for the engine:** a second copy of the API to keep in step.
- **Reproducible builds checked against the record:** needs the same toolchain and paths everywhere,
  for no gain once the golden build is in R2.
