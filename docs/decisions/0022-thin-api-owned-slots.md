# 0022. A thin API with owned slots

Status: accepted · Topic: engine · Supersedes: — · Superseded by: —

**Decision:** `open` a GGUF as a `Model` (one trait over the paths), and make `Decoder` and
`Encoder` slots from it, each owning its KV cache and a handle (`Arc`) on the weights. The raw
forward pass is public only to the tools, behind a feature.

**Why:**
- Nothing can be passed alongside the wrong thing, by construction.
- Any number of slots costs nothing until made; how many the app holds is a memory question
  ([the memory budget](../roadmap.md#3-wasm-and-worker)), not the API's.

**Rejected:**
- **One document slot owned by the engine** (open, decode and find sharing it, as the POC's memory
  plan had it): a find would close the open document, and decoding would disturb a find under way.
- **A `Document` value borrowing the model:** ties the slot's lifetime to the weights', which a
  worker holding state between messages can't express.
- **Slots taking the model on every call** (`Library` plus `dec.next(&lib)`, the first version): a
  slot could be stepped with another library than the one that made it; only a doc comment
  prevented it.
- **An enum over the paths** (`Model` / `ModelState`): every call matched the pair and panicked on a
  mismatch the types could have ruled out, and every new method needed an arm per path.
- **Public typed models** (`Q8Model`, `F32Model`) with an erased wrapper: callers tied to a
  quantization, and a second way to do the same thing.
- **The cap fixed when the model is opened:** it doesn't stop a caller passing another one; the
  edition's cap is the `CAP` constant, and each slot takes its own.
- **Passing the GGUF parser's errors through:** the app can't act on which tensor is missing; it
  gets `File` or `Unsupported`, and `likely info` shows the detail.
