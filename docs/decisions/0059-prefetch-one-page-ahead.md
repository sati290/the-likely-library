# 0059. Prefetch one page ahead, while the reader reads

Status: accepted (2026-12-11) · Topic: hosting · Supersedes: — · Superseded by: —

**Decision:** once a page is shown whole (state `page`), the app asks the worker for the next one
in the background, with one more `next(256)` ([0051](0051-worker-protocol.md)): one page ahead,
never further, and none after `end` or `limit`. Its tokens are kept but not shown, nor counted in
the status line, until the reader turns to it. NEXT shows it at once if it's whole, or goes to
`retrieving` from where it got, the running job carrying on rather than starting again. Open,
random, find and close stop it, as they stop a retrieve now; a page stopped part way is carried on
by the next NEXT, as a `stopped` one is. A trap while prefetching goes to the error screen like any
other ([0057](0057-retry-does-again-what-failed.md)).

**Why:**
- A page is 256 tokens: 3.5 s at the start of a document and 6 s near the cap in desktop Chromium
  (13.4 and 24.3 ms/token, [research/engine-spike.md](../research/engine-spike.md#criteria)), and
  likely a few times that on phones. Reading its ~190 words takes most people 45 s or more. One
  page ahead turns every NEXT but the first into an instant one, for a reader who reads.
- One page bounds the cost: at most one page nobody reads per document, a few seconds of one core.
  Going further stays the reader's choice, the protocol's point of pulling by count.
- Decoding is deterministic, so a prefetched page is the page NEXT would have retrieved: nothing to
  check or throw away.
- It needs nothing new from the worker: the protocol was made for it, and the app already keeps a
  page stopped part way and carries it on.

**Rejected:**
- **No prefetch:** every NEXT waits the whole retrieve, longest on the deep pages and slow devices
  where the wait is worst.
- **More than one page, or decoding on until stopped:** CPU and battery on pages nobody asked for,
  and the worker pushing ahead of the reader, which [0051](0051-worker-protocol.md) rejects.
- **Prefetching only while the tab is visible:** a rule for one bounded page, not worth its state.
