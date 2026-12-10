# 0051. The worker protocol: pulled by count, one job at a time

Status: accepted (2026-12-10) · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** the engine runs in one Web Worker, which serves jobs to the app: `load`, `open`,
`next(count)`, `find` and `stop` (`app/src/engine/protocol.ts`). The worker downloads the GGUF
itself, from `/w/`, and checks its hash. `next(count)` decodes up to `count` tokens, one `token`
message each, and pauses; the app pulls the next page when it wants it. Jobs run one at a time,
in the order sent; `stop` cancels the running job and any queued. Between tokens and find steps
the worker yields to its message queue, so a `stop` takes effect within one token.

**Why:**
- Pulled, so the worker never decodes what nobody reads, and the app decides how far ahead to go:
  a page per request, and Phase 5's prefetch is one more request.
- By count rather than a token per request: a round trip per token would add a message each way
  to every token, for nothing the app needs.
- One job at a time: open and find have their own slots ([0049](0049-find-slot-on-demand.md)), but
  the worker has one thread ([0037](0037-one-thread.md)), so interleaving them only slows both.
  The app stops a decode before a find when it wants the find at once.
- The worker downloads: no I/O on the UI thread, no chunks passed between threads, and the Cache
  API is there for the worker too.
- Yielding through a `MessageChannel` rather than `setTimeout`, which browsers clamp to 4 ms once
  nested.
- Typed on both sides by one module ([0045](0045-app-typescript-vite.md)), with a promise per job
  on the app's side (`client.ts`), and the logic apart from the worker (`serve.ts`) so that Node
  tests it on the tiny model.

**Rejected:**
- **A token per request:** a round trip per token, and the app's loop drives the decode's pace.
- **Pushing tokens until stopped:** the worker decodes ahead of the reader, and pages, prefetch and
  stop all become the app racing the worker.
- **Interleaving a find with a decode:** both slower, for a state the app has no use for.
- **The app downloading and transferring chunks:** I/O on the UI thread for nothing the worker
  can't do.
