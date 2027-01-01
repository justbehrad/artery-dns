# audit/ — independent review passes

`docs/AUDIT.md` is the first-pass audit that ships with the code (kept in
`docs/` by its author). This directory holds *additional* independent passes.

- [`AUDIT-SECOND-PASS-2027-01-02.md`](AUDIT-SECOND-PASS-2027-01-02.md) — full
  second pass at commit `27672d8`: re-verification of O-01/O-02/O-07/O-08,
  25 new findings (N-01…N-25) with exact line pointers and suggested fixes,
  fix-order recommendation, and a "what is solid" section.
- **Persian TL;DR** is at the top of that file.

Nothing here modifies `docs/`, `src/`, or the GUI work in `gui/` — it is
review output only.
