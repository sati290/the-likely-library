# 0058. The URL is `#e=<edition>&a=<address>`, in the fragment, with no page

Status: accepted (2026-12-11) · Topic: library · Supersedes: — · Superseded by: —

**Decision:** a link to a document is the site's URL with the fragment `#e=<edition>&a=<address>`
(`app/src/url.ts`). It names no page: a link, a reload or back/forward opens page 1, pages being
presentation only (256 tokens, changing no address). Opening a document pushes a history entry;
turning pages and find don't. A link for another edition than the site serves, or naming none,
goes home with a notice and opens nothing; a malformed address leaves the reader where they were
(home, if nothing is open) with the engine's message, the URL left as it is.

**Why:**
- In the fragment, an address never reaches the server or its logs: find runs on the device, and
  what it found stays there until the reader shares it.
- The edition in the link keeps an address from silently opening another edition's document, which
  the same address does once the weights or engine change.
- A page in the link means decoding every page before it on open: page 8 spins the CPU for most of
  a minute.
- One entry per document makes back go to the document before, which is the reader's own path; one
  per page would make back a slow Prev.

**Rejected:**
- **A query string (`?e=&a=`):** the address goes to the server, in its logs and Cloudflare's, for
  no use: the site serves the same page for every address.
- **A path (`/v1/<address>`):** the same, and the Worker would have to route it to the app.
- **A page in the link (`&p=`):** the wait above; maybe later, behind a loading bar.
- **A link with another edition opened anyway:** it shows a document that isn't the one shared, and
  nothing says so.
