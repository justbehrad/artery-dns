# Contributing to artery

## Toolchain loop

```sh
curl -fsSL https://blood-lang.org/install.sh | sh   # Blood 0.0.30+
export PATH="$HOME/.blood/bin:$PATH"
blood check          # must print: ok
blood test           # native; in CI/VM-restricted envs: blood test --engine vm
blood lint           # warnings are tracked; new ones in your diff = fix them
blood build -o artery
```

Read `AGENTS.md` and `docs/PROTOCOL.md` before touching the wire. The
protocol doc is the contract: **any wire/crypto change lands together with an
updated PROTOCOL.md section** in the same PR.

## Rules of thumb learned the hard way (v2)

- Never silently degrade: bad configs must fail loudly at startup
  (`config.validate_*`); runtime I/O errors are explicit events. The `catch {
  _ => stub }` pattern is banned for config parsing.
- Never trim payloads to fit a budget — compute the budget first
  (`config.uplink_budget` is exact and unit-tested against the wire).
- Linear ownership: fds live inside structs; scan with `view_linear()` and
  mutate with `swap_remove`+push-back; never `get()` an fd-holding struct out
  of a Vec.
- Blood has no mutable module globals — levels/config pass through structs;
  don't invent state.
- Every bug fixed here ships with a regression test (see the sess tests for
  the pattern: seq wrap, EOF, re-HELLO resync, id reuse…).

## Lint policy

`blood lint` warnings block CI. `blood-lint.json` allow-lists exactly two rule
codes — `empty_catch_swallow` and `silent_catch` — because this codebase's
non-blocking IO idiom IS `catch IoError => fallback` (EAGAIN handling,
best-effort `set_nonblocking`); that pattern accounted for ~70 of the 107
findings that kept CI red before v2.1. Everything else (unwired_export,
conditional_assert, needless_clone, ...) is enforced: if you introduce one,
fix it. Structural rules have caught real dead code (the unwired HTTP proxy,
unwired keepalives) — keep them loud.

## Local end-to-end test

`tests/e2e/e2e.sh` runs the REAL pipeline with no mocks: it builds nothing
itself (pass the binary), starts a fake recursive resolver (tests/e2e/
forwarder.py), the artery server, the client, and an HTTP origin, then pulls
traffic through SOCKS5, HTTP CONNECT, plain-HTTP forward proxying, and a
52 KB multi-packet transfer. It found the v2.0 server startup crash, the
stream-id recycling bug, the never-wired HTTP listener and an event-loop DoS.
Run it before merging anything that touches client.blood, server.blood or
sess.blood — it needs the binary, python3 and curl only:

```sh
blood build -o artery && bash tests/e2e/e2e.sh ./artery
```

## PR checklist

1. `blood check`, `blood test`, `blood lint` all clean.
2. New behavior → new test; bug fix → regression test referencing the old
   symptom.
3. Wire change → PROTOCOL.md updated in the same PR + version note in
   CHANGELOG.md.
4. Config addition → `examples/*.json`, README table, and
   `config.validate_*` coverage.
5. No telemetry, no network calls in the client beyond DNS to the configured
   resolvers and the documented `update` HTTPS check.

## Releasing

See `docs/RELEASING` checklist in `.github/workflows/release.yml`:
tag `vX.Y.Z` → CI builds linux/macOS/windows artifacts + SHA256SUMS → attach
to the GitHub Release. Never commit binaries to the repo.
