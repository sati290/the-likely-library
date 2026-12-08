# 0004. 256-token pages, no page in the URL, deep links deferred

Status: proposed · Topic: library · Supersedes: — · Superseded by: —

**Decision:** pages of 256 tokens, presentation only; the URL holds the edition and the address but
no page, so shared links and reloads open page 1.

**Why:**
- Page size isn't part of the mapping, so it can change without changing any address.
- A page deep in a document can only be shown by decoding every page before it.

**Rejected:**
- **Deep links (`&p=<page>`) for `v1`.** A link to page 8 (about 2,000 tokens) would spin the CPU
  for most of a minute before showing anything. Maybe later, with a loading bar, at very low
  priority ([ROADMAP.md](../ROADMAP.md), Phase 9); at most up to the cap, since past it ([rolling context](../spec/library.md#rolling-context)) page 1,000
  would mean about 1¾ hours of decoding.
