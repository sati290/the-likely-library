# 0059. No prefetch: a page is retrieved when the reader asks for it, shown as it arrives

Status: accepted (2026-12-11) · Topic: hosting · Supersedes: — · Superseded by: —

**Decision:** the app never decodes ahead of the reader. NEXT asks the worker for the page then
(`next(256)`, [0051](0051-worker-protocol.md)), and the reader watches it arrive token by token in
`retrieving`. This settles the prefetch [0051](0051-worker-protocol.md) left room for: there is none.

**Why:**
- Watching the text arrive is the site's look and feel: the page being taken off the shelf,
  character by character, with the meter and tok/s in the status line. A prefetched page would
  appear whole, and the design would be gone from every page but the first.
- Faking the arrival from a prefetched page would keep the look but not the point: a wait put on
  for show, pretending to retrieve what's already there, to hide a wait that never happened.
- The wait is short enough to watch: a 256-token page takes 3.5 s at a document's start and 6 s
  near the cap in desktop Chromium (13.4 and 24.3 ms/token,
  [research/engine-spike.md](../research/engine-spike.md#criteria)), and STOP is there for a page
  the reader doesn't want.
- No CPU or battery on pages nobody reads, and no hidden job for the state machine to adopt, stop
  or carry on.

**Rejected:**
- **Prefetching one page ahead, shown whole:** NEXT instant after the first page, but the
  token-by-token arrival, the site's look, gone.
- **Prefetching, then replaying the page at decode speed:** the look kept as a fake, for no gain.
- **Prefetching only on slow devices or deep pages:** two behaviours for one key, and the look gone
  exactly where the wait is long enough to see it.
