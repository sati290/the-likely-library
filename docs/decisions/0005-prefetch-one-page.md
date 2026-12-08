# 0005. Prefetch one page ahead only

Status: proposed · Topic: library · Supersedes: — · Superseded by: —

**Decision:** the next page is retrieved in the background while the reader reads the current one,
and never further.

**Why:**
- A page takes longer to read than to retrieve, until deep pages, so one page ahead hides the wait.
- Going deep stays the reader's choice: no CPU spent on pages nobody asked for.
