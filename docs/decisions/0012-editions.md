# 0012. What defines an edition, the freeze, the unsupported-edition fallback

Status: proposed · Topic: editions · Supersedes: — · Superseded by: —

**Decision:** an edition is model and weights (GGUF hash, covering the tokenizer), engine commit,
coder constants and token cap; it is frozen when its first address is shared; links carry it, and
an unsupported one opens in the current edition with a warning.

**Why:**
- Everything that changes a single logit or frequency changes what addresses open; page size and UI
  don't, so they stay free to change.
- Freezing at the first share is the last moment a change is free. No address is stable before
  `v1`.
- A toy first and foremost: old editions might be kept, no promises, so a link must still open
  something, and switching the URL to the current edition keeps sharing it again consistent.
- The tokenizer only decides find's result, so its changes after the freeze never change what a
  shared address opens.
