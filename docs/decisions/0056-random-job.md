# 0056. A random document is a job of its own, drawn in the worker

Status: accepted (2026-12-11) · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** the worker protocol gains a job, `random`, alongside [0051](0051-worker-protocol.md)'s.
The worker draws 2,048 bits from `crypto.getRandomValues`, makes their address with the engine's
`addressFromBytes` (410 base32 characters, [0001](0001-base32-address.md)) and opens it, dropping
the open document, as `open` does. Both end `opened`, with the address opened, which the app needs
for the random one.

**Why:**
- The address format has one home, the engine, which runs only in the worker: the app on the UI
  thread can't call `addressFromBytes` without a second instance of it.
- One job rather than two (bytes to an address, then `open`): the app never holds an address it
  hasn't opened, and a random document costs one round trip, like any other.
- `crypto.getRandomValues` is as good in a worker as on the UI thread.

**Rejected:**
- **`open` taking either an address or random bytes:** the app draws the bits, but `open` then
  means two things, and its reply carries an address only for one of them.
- **Base32 written again in TypeScript:** a second home for the address format, which would have to
  match the engine's bit for bit.
