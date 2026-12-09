# 0041. One Worker, R2 on the same origin, cross-origin isolated

Status: accepted (2026-12-09) · Topic: hosting · Supersedes: — · Superseded by: —

**Decision:** the site is one Cloudflare Worker with static assets for the app and the public R2
bucket bound to it, serving the bucket's objects under `/w/<key>` on the same origin. Only `/w/*`
runs the Worker first; assets are served directly, with COOP/COEP from a `_headers` file, and the
Worker sets the same on its own responses. R2 objects are served uncompressed, with `Content-Length`, single byte ranges and
`Cache-Control: public, max-age=31536000, immutable, no-transform`.

**Why:**
- Workers, not Pages: Cloudflare is folding Pages into Workers.
- Weights and engines from R2, not static assets: assets are capped at 25 MiB a file (the 135M
  GGUF is 145 MB), and R2's egress is free, which matters when every visitor downloads the weights.
- The same origin means COOP/COEP needs no CORP or CORS on a second origin. Cross-origin isolation
  costs nothing now and is awkward to add once pages are shared: WASM threads need it if they come
  back ([0037](0037-one-thread.md)), and it gives full-resolution timers to the bench page.
- Assets served directly, not through the Worker: the free Workers plan caps requests at 100,000 a
  day, and every page, script and font would count. The two places that set the headers are kept
  in step by a test.
- Uncompressed: compression on the fly drops `Content-Length` and breaks range requests;
  `no-transform` stops Cloudflare compressing it. The keys are immutable
  ([0013](0013-immutable-r2-keys.md)), so browsers can cache an object for good.
- The Worker parses `Range` itself: local R2 ignores a range past the end instead of refusing it,
  and anything but one byte range is ignored (HTTP allows it), so the behaviour doesn't depend on
  which R2 answers.

**Rejected:**
- **The r2.dev URL** for the app (CORS and CORP on a second origin), or a custom domain on the
  bucket (a second hostname to manage). The r2.dev URL stays for `weights.py download`.
- **Every request through the Worker** (`run_worker_first: true`), so one place sets the headers:
  every asset becomes a Worker request, against the daily cap, and a Worker bug takes the whole
  site down.
- **Cloudflare's edge cache** in front of R2 (the Cache API): not needed while R2 serves every
  request; worth a look if R2's operation counts or latency say so.
