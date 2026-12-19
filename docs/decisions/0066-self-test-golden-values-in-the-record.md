# 0066. An edition's record holds its self-test's golden values, and the app checks them

Status: accepted (2026-12-19) · Topic: editions · Supersedes: the fingerprint compared by hand in [0060](0060-self-test-in-the-open-documents-decoder.md)

**Decision:** an edition's record, but for `dev`'s, has a `[selftest]` table: the address find
gives the self-test's sample sentence, and the coder fingerprint (8 hex digits) of decoding that
address to its end. They're written by hand before the cut, from the native CLI (`likely encode`,
`likely decode`), and `tools/edition.py cut` refuses a record without them. The app bundles them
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
- The native CLI computes them: native and WASM are bit-identical
  ([architecture.md#validation](../architecture.md#validation)), and the preview's real-model test
  checks the deployed build passes them.

**Rejected:**
- **The values in the app's code:** a second home for a fact of the edition, which an app change
  could edit while the edition stays the same.
- **Computed by `cut`:** it builds only the WASM engine; running the native CLI on the GGUF from
  the cut is more machinery for two values written once per edition.
- **The fingerprint alone:** a wrong address from find would go unreported whenever it still
  decodes to the sample.
