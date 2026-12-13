# 0057. The error screen's retry does again what failed

Status: superseded by [0064](0064-error-popup-after-the-load.md) · Topic: hosting · Supersedes: — · Superseded by: [0064](0064-error-popup-after-the-load.md)

**Decision:** when a job fails in a way that kills the worker (a `Trap`, or the worker gone), the
app goes to the error screen, whose retry loads in a new worker
([0052](0052-only-find-slot-fallible.md)) and then runs again what failed: the open, the random
document, the find, or the page being retrieved. A page retrieved again is reached by decoding the
document again from its first token in the new worker, the tokens already shown not shown twice.
A retry whose load fails keeps what it's to do again for the next retry.

**Why:**
- The reader asked for something and didn't get it; a retry that lands on the home screen loses
  their place and makes them ask again.
- The retrieved text is kept by the app, so decoding it again costs time but shows nothing new: the
  reader sees where they were, then the page they asked for.
- Each action is one function of the app's state machine (`app/src/app.ts`), so running it again is
  a closure kept with the error.

**Rejected:**
- **Home after a retry:** the reader's document, and their place in it, gone.
- **The document reopened at page 1:** the place lost, for a page that may well retrieve fine the
  second time.
