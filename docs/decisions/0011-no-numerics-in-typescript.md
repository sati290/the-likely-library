# 0011. No numerics in TypeScript

Status: proposed · Topic: editions · Supersedes: — · Superseded by: —

**Decision:** coder, `exp`, quantization and tokenizer all live in the engine; the app only moves
bytes and shows them.

**Why:**
- The TS toolchain and the browsers' maths (`Math.exp`, `Math.log` may be approximated) can't then
  affect any address.
