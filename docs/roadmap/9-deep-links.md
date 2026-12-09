# Phase 9: deep links (maybe; very low priority)

## Why

Rejected for `v1` ([4-bare-app.md](4-bare-app.md), pages and URL): a deep page means decoding every
page before it first. Possibly added after launch if that wait can be made bearable.

## Tasks

- [ ] `&p=<page>` in the URL, within the 4,096-token cap; opening one decodes up to page p behind a
  loading bar (pages done, time left), cancellable, and if the document ends earlier it shows the
  last page.
- [ ] A design pass for the loading screen.

## To decide

- Whether the wait is bearable at all: measure time to page p in the browser before building.
- Whether a deep link changes the URL contract in a way older app versions must handle.
