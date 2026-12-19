# 0061. Fonts bundled from Fontsource, served with the app

Status: accepted (2026-12-11) · Topic: hosting · Supersedes: — · Superseded by: —

**Decision:** the app's fonts come from Fontsource's npm packages (`@fontsource/vt323` first),
pinned in `app/package.json` and imported by the app, so Vite serves their `woff2` files from the
site itself. No font is fetched from Google Fonts or any other origin at runtime.

**Why:**
- Nothing about a visit leaves the site: Google Fonts would learn of every visit.
- The site is cross-origin isolated (COEP `require-corp`, [architecture.md](../architecture.md#hosting)):
  same-origin files need no CORS setup, while a third-party stylesheet and fonts would.
- One origin to be up, and the font is versioned with the app like every other dependency.
- Fontsource ships the same OFL fonts split into `unicode-range` subsets, so a page downloads only
  the subsets its text uses (VT323's Latin subset is 18 kB).

**Rejected:**
- **Google Fonts at runtime**, as the design mock (`docs/ui/reference.html`) did: the privacy leak and the CORS
  setup above.
- **Font files copied into the repo by hand:** the same result, but unpinned and updated by hand.
- **The system monospace font:** the CRT look depends on VT323.
