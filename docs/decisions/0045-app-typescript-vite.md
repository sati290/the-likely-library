# 0045. The app: TypeScript + Vite, no UI framework

Status: accepted (2026-12-09) · Topic: hosting · Supersedes: —

**Decision:** the app in `app/` is plain TypeScript modules (a small state machine and a thin view
over the DOM) built with Vite, with no UI framework. It holds no numerics: the engine does them
([0019](0019-own-rust-engine.md), [0007](0007-coder-exp-and-frequencies.md)).

**Why:**
- The UI is a fixed grid with about ten states: a state machine and a view in plain modules cover
  it, and the logic tests with Vitest without a DOM.
- Vite does what the app needs from a build: module workers, `.wasm` and `wasm-bindgen`'s output,
  hashed filenames for immutable caching, and COOP/COEP from its dev server.
- TypeScript types the worker protocol on both sides of `postMessage`.

**Rejected:**
- **A UI framework** (React, Svelte, Preact): a runtime and a component model for ten states, and
  a dependency to keep current for the site's lifetime.
- **No bundler** (hand-written modules served as they are): hashed filenames, worker bundling and
  the `.wasm` wiring by hand.
- **Plain JavaScript:** the protocol's messages untyped across the worker boundary.
