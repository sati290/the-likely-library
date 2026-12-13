# 0064. After the load, an engine failure is a popup over the reader

Status: accepted (2026-12-13) · Topic: hosting · Supersedes: [0057](0057-retry-does-again-what-failed.md) · Superseded by: —

**Decision:** when the engine stops after the load (a `Trap`, the worker gone, or anything else
[0052](0052-only-find-slot-fallible.md) doesn't let a worker survive), a popup goes over what was
shown: `COULD NOT <action>`, the error's name in the screen's voice, and RETRY, the only thing that
works. Retry loads a new worker, the popup staying up with the load's meter in RETRY's place, then
closes the popup, the action's progress shown as if it hadn't failed, and does the action again: the open, the random document, the find, the self-test, or the
page being retrieved, which is reached by decoding the document again from its first token, the
tokens already shown not shown twice. A load that fails, the retry's included, goes to the boot
error screen, whose retry also does again what failed. The raw error goes to the console.

**Why:**
- The reader asked for something and didn't get it; a retry that lands on the home screen loses
  their place and makes them ask again (kept from 0057).
- A popup keeps the page in view, so the failure reads as one action failing, not the library
  going away; the boot screen is for a library that never started.
- Nothing else works under the popup, the restart's load included: the worker is dead, so any
  other action would only wait for the same restart, and a reader UI that looked live then would
  ignore what was asked of it.
- A themed name per cause (`ENGINE PANIC`, `STACK OVERFLOW`, `COMMUNICATION ERROR`, …) is short
  enough to quote in a report and still says which failure it was; the raw message is noise on the
  screen.

**Rejected:**
- **The boot error screen for every failure** (0057's): the page gone for a failure whose retry
  usually brings it back.
- **A notice in the status line, the next action restarting the engine:** no retry of what failed,
  and a dead engine that looks alive.
- **A page of its own in the document area:** heavier than the failure of one action.
- **The raw error on screen:** unreadable, and different in every browser.
- **Home after a retry, or the document reopened at page 1** (from 0057): the place lost.
