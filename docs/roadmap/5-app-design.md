# Phase 5: app design

## Why

The bare app proves the loop; this phase gives it the look. The design is in
[ui/](../ui/README.md): the UI spec, `reference.html` to match, and `crt.css` and `crt-layout.js` to
reuse (the layout ported to TS). It lives until the real UI is built, then goes. A new view over
the bare app's state machine, which stays as it is.

## Tasks

- [ ] **Deploys from CI**, first: on merge to main, with the smoke test (`npm run e2e:deployed`)
  after each one, replacing the deploys by hand ([app/README.md](../../app/README.md#deploying)).
  See To decide.
- [ ] Boot screen with the real download meter.
- [ ] States `home`, `loading`, `retrieving`, `page`, `stopped`, `end`, `limit`, `find`, `help`,
  `selftest`, `error`, with surprisal shading from real per-token bits (tune the 14-bit ceiling
  here).
- [ ] Layout modes (desktop, stacked, mobile), touch bar.
- [ ] **Prefetch the next page in the background,** one page ahead only, while the reader reads the
  current one.
- [ ] Error state inside the normal UI (a decode failing after load): needs a small design pass.
- [ ] Unsupported-edition warning: needs a small design pass (likely the status line or a line
  above the page).
- [ ] When it's built: delete what of `docs/ui/` the app now holds.

## To decide

- **Deploys from CI:** on every merge to main, or only when `app/` or `editions/` changes, or by
  hand from the Actions tab. The Cloudflare token: its scope (Workers edit on this account only)
  and where it's kept (a repository secret, or an environment that only main can use). Where
  `LIKELY_SITE_URL` comes from (a repository variable, like `LIKELY_R2_URL`). Whether a failed smoke
  test rolls back to the previous Worker version.
- **Prefetch depth** (the plan so far): one page ahead, never further. A page takes longer to read
  than to retrieve, until deep pages, so one page ahead hides the wait; going deeper stays the
  reader's choice, with no CPU spent on pages nobody asked for.
- The surprisal shading's ceiling (14 bits in the reference), against real per-token bits.

## Notes

- What the UI spec hasn't designed yet is Phase 7's ([7-app-the-rest.md](7-app-the-rest.md)).
