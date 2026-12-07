# 0030. TypeScript + Vite, no UI framework

Status: proposed · Topic: hosting · Supersedes: — · Superseded by: —

**Decision:** the front end is TypeScript built with Vite, with no UI framework; the engine reaches
it through `wasm-bindgen`.

**Why:**
- A fixed grid with about ten states is plain TS modules and a small state machine.
- Vite handles module workers, `.wasm` and hashed filenames, and its dev server can send COOP/COEP.
