# Artery roadmap

**Status after v2.1 (2027-01-02):** every item of the old post-v2 roadmap
(A1–A6, B1–B6) is delivered or explicitly re-scoped below — nothing was
silently dropped. The old "parked" ideas are resolved the same way. What
follows is the NEW plan, ordered by impact on people who need the tunnel
during a blackout.

## Delivered in v2.1 (for the record)

| Old item | Where it landed |
|---|---|
| A1 per-resolver congestion polish / pacing | `sess.pacing_gap_ns` + client pump (`pacing`, default on); burst shaping test |
| A2 resolver pool intelligence | `scan --save resolvers.json`, `history_file` seeding, throughput accounting (`on_reply_bytes`), port-5353 entries already generic |
| A3 robustness fuzzing | property tests for b32/dnsmsg/sess with fixed PRNG seeds; byte-exact v2 interop vectors (`src/wirevectors.blood`) |
| A4 DoH/DoT transports | `https://` (RFC 8484) + `tls://` (RFC 7858), AWS-LC TLS, live-verified; `docs/DOH.md` |
| A5 fragmentation/pacing extras | EDNS0 padding (`edns_pad`, RFC 8467-style); the 63-char label split was already exact; TTL-cached negative answers evaluated and *rejected* (changes visible behavior per resolver, fragile win — see "declined") |
| A6 multipath aggregation v2 | RTT-aware retransmit routing (`pick_fastest`); aggregate-mode window split was already in |
| B1 Android experience | `scripts/install-termux.sh`, DEPLOY/README Termux sections, GUIDE-FA; QR handled honestly: `share --qr` prints local-rendering instructions — **never** paste PSK links into web QR generators |
| B2 GUI/dashboard | HUD phase 1 (throughput, sparkline, events ring); tray/Tauri app stays below |
| B3 onboarding to zero | `artery setup` wizard (unattended flags), hardened idempotent `install-server.sh`, `docs/GUIDE-FA.md` |
| B4 split tunneling + DNS server mode | `rules.blood` + `rules_file`, local-dial relay; `dns_listen`/`dns_forward` tunnel DNS forwarder |
| B5 i18n | `src/i18n.blood`, `--lang fa`, client `lang`; Persian guide |
| B6 server admin surface | config (`admin_listen`/`control_token`, loopback-validated) is in; the control-socket protocol is re-scoped below |
| Parked: interop test vectors | DONE — `src/wirevectors.blood` + PROTOCOL.md section |
| Parked: reproducible builds | DONE — pinned toolchain 0.0.30, committed package.lock, SOURCE_DATE_EPOCH in release CI |
| Parked: free-infrastructure recipes | DONE — `docs/FREE-INFRA.md` (dated, honest caveats) |
| Parked: Tor bootstrap channel | re-scoped below |

## New roadmap (what actually comes next)

### Track C — filter resistance (the point)

1. **DoH/DoT end-to-end hardening** (P1, M) — the transports work and are
   live-verified; harden the edges: connection reuse across queries (one TLS
   session per resolver instead of per exchange), scanner probes for
   `https://`/`tls://` entries (today the scanner probes UDP only), and
   retry semantics when a TLS resolver fails its handshake mid-session.
2. **Server-side DoH/DoT fronting recipe** (P1, M) — a documented reverse
   proxy (nginx/Caddy) fronting the artery NS over 443 so the authoritative
   endpoint itself is reachable when only HTTPS egress survives.
3. **SNI strategy** (P2, M) — document and test fronting domains / domain
   fronting viability honestly per provider; ECH when Blood's TLS grows it.
4. **Traffic-shaping study** (P2, S) — measure how `pad_pow2` + pacing +
   idle backoff actually look on the wire vs a normal resolver's traffic;
   publish the capture methodology.

### Track D — operations & reach

1. **`artery admin` control surface** (P1, M) — `admin_listen`/
   `control_token` config is in and validated (loopback-only, token ≥ 16
   chars); ship the loopback JSON control protocol: live sessions, per-PSK
   stats, hot PSK add/remove with graceful reload. Contract: touches
   `server.blood`.
2. **Android APK** (P2, L) — thin wrapper (VPNService + SOCKS) around the
   artery binary, studying SlipNet's client; the binary stays the engine.
3. **Desktop tray/GUI phase 2** (P2, M) — spawn/manage the client, configs in
   `~/.artery/`.
4. **Reproducible release attestation** (P2, S) — publish the toolchain hash
   + build recipe next to SHA256SUMS so third parties can reproduce.

### Track E — correctness depth

1. **Live e2e in CI** (P1, S) — run `tests/e2e/e2e.sh` on ubuntu-latest per
   push (it needs only the built binary + python3).
2. **Fuzz the parsers against a corpus** (P2, M) — seed the property tests
   from real captures (decoy TXT, compressed QNAMEs, TC replies).
3. **Interop vectors expansion** (P2, S) — add PONG/BYE/OPEN_ERR vectors and
   a padded-query vector to `src/wirevectors.blood`.

## Explicitly declined (and why — so nobody re-litigates blindly)

- **TTL-cached negative answers during scan/keepalive** (old A5): the win
  depends on per-resolver cache behavior we cannot control or verify from the
  client, and it makes probe traffic look different from ordinary NXDOMAIN
  traffic. The plain probe is already one query per resolver.
- **QUIC-based downlink** (old parked item): Blood's `quic` package exists
  (early, ngtcp2+OpenSSL) but would double the FFI surface and pull OpenSSL
  into a tool that currently ships only AWS-LC; the ARQ over TXT replies
  already achieves most of the win at much smaller framing. Revisit if the
  `quic` package matures and field data shows downlink congestion loss
  dominating.
- **Tor bootstrap fetch of `artery://` configs** (old parked item): the
  client has no Tor stack and embedding one is a large, auditable surface;
  the practical path today is distributing share links over any surviving
  channel (the link itself is AEAD-protected content, not metadata-free
  transport). Revisit only with a real user need from the field.
- **Web QR generation** (old B1 stretch): a QR containing the PSK pasted into
  a website is a credential leak; `share --qr` instead prints offline
  rendering instructions (`qrencode -t ANSIUTF8`).

## Working together

Same file-ownership model as before (see `docs/CONTRIBUTING.md`): branch
`c/<feature>` for Track C, `d/<feature>` for Track D/E, one feature per
branch, `blood check && blood lint && blood test --engine vm` green (plus
`tests/e2e/e2e.sh` for anything touching the event loops), wire changes need
PROTOCOL.md in the same PR, and `blood lint` warnings are release blockers —
the two idioms allowed in `blood-lint.json` are documented there.
