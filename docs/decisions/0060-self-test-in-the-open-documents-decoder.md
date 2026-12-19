# 0060. The self-test decodes in the open document's decoder

Status: accepted (2026-12-11); its fingerprint compared by hand superseded by [0066](0066-self-test-golden-values-in-the-record.md) · Topic: hosting · Supersedes: —

**Decision:** the app's self-test finds a fixed sample sentence in find's slot, then opens the
address found in the open document's decoder and decodes it to its end; it passes if the text and
the shortest address come back, and shows the decode's coder fingerprint to compare across
browsers. The open document is decoded again, unshown, from its start when the reader goes on with
it, as after a retry ([0057](0057-retry-does-again-what-failed.md)). It's composed in the app from
the worker's `find`, `open` and `next` jobs: no job of its own. With find off for the session
([0052](0052-only-find-slot-fallible.md)), it can't run, and says so.

**Why:**
- No engine change and no memory beyond the two slots
  ([0049](0049-find-slot-on-demand.md)); the app already resumes a document its decoder dropped.
- The cost, decoding the open document again, falls only on someone who ran the self-test and goes
  back to read on.
- It checks what readers use: find's encoder and the decoder that opens links.

**Rejected:**
- **Find's slot turned into a decoder and back:** an engine API change for a rarely used check.
- **A temporary decoder:** about 50 MB more for the rest of the session.
- **Golden values in the edition, checked in the app:** `v1-rc1`'s record is pinned; the printed
  fingerprint is compared by hand for now.
