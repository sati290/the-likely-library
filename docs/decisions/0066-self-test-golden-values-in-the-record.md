# 0066. An edition's record holds its self-test's golden values, and the app checks them

Status: accepted (2026-12-19) · Topic: editions · Supersedes: the fingerprint compared by hand in [0060](0060-self-test-in-the-open-documents-decoder.md)

**Decision:** an edition's record, but for `dev`'s, has a `[selftest]` table: the address find
gives the self-test's sample sentence, and the coder fingerprint (8 hex digits) of decoding that
address to its end. `tools/edition.py cut` writes it with `[engine]`: it runs the self-test's find
and decode on the golden build it just made, in Node, and the sample has one home, a JSON file the
app and `cut` both read. The app bundles them
with the rest of the record, and its self-test reports a third verdict, the golden values, besides
the round trip and the shortest address; it passes only if all three do.

**Why:**
- A self-test that only prints its fingerprint needs a second browser and someone comparing by
  hand; with the golden values any one browser says pass or fail.
- The fingerprint covers every frequency table of the decode, and the address covers find's
  encoder, so the check covers the engine build, the weights and the tokenizer on the device that
  runs it.
- In the record they're pinned with the engine they check: a record never changes once its engine
  is pinned ([0053](0053-one-command-cuts-an-edition.md)), so the values can't drift from the build,
  and the app bundles the record already.
- Computed by the command that pins the build, on that very build and the published GGUF, they
  can't be mistyped or taken from another build; the preview's real-model test then checks the
  deployed site passes them in each browser.

**Rejected:**
- **The values in the app's code:** a second home for a fact of the edition, which an app change
  could edit while the edition stays the same.
- **Written by hand, from the native CLI (`likely encode`, `likely decode`):** a value mistyped or
  taken from another build is pinned for good, and only a new edition fixes it.
- **Computed by `cut` with the native CLI:** a second build, which isn't the one pinned; Node runs
  the pinned `.wasm` itself.
- **The fingerprint alone:** a wrong address from find would go unreported whenever it still
  decodes to the sample.
