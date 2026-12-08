# 0001. Base32 addresses with implicit trailing zeros

Status: accepted · Topic: library · Supersedes: — · Superseded by: —

**Decision:** an address is a base32 string (`0-9a-v`) read as the binary fraction `0.<bits>`
followed by implicit trailing zeros, shown after a fixed `0.`.

**Why:**
- Any string in the alphabet is a valid address, and appending `0`s never changes the document.
- 5 bits per character keeps addresses short and URL-safe; reading it as a point in [0, 1) is
  exactly what the arithmetic decoder needs.

**Rejected:**
- Borges-style hall/shelf/volume formatting: decoration over a bitstring, no gain.
