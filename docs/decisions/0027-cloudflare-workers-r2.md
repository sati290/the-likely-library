# 0027. Cloudflare Workers with static assets, R2 on the same origin, COOP/COEP

Status: proposed · Topic: hosting · Supersedes: — · Superseded by: —

**Decision:** the app is a Cloudflare Worker with static assets; weights and engines come from R2
through the same Worker (`/w/…`); COOP/COEP on every response from day one.

**Why:**
- Workers, not Pages, which Cloudflare is folding into Workers.
- R2, not static assets: static assets are capped at 25 MiB per file, and R2 has free egress, which
  matters when every visitor downloads the weights.
- The same origin means COOP/COEP needs no CORP/CORS on a second origin.
- COOP/COEP is needed for WASM threads, easy to set from the start, awkward to add later.
- The GGUF is served uncompressed: compression on the fly would drop `Content-Length` and break
  range requests.
