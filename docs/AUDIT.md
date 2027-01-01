# Artery security & correctness audit (v2.1.0 baseline)

**Date:** 2027-01-02 · **Baseline:** commit `c0af969` (v2.1.0 + audit hardening)
**Auditor:** automated integration pass (this file) — **this is a first-pass
audit, not a substitute for a human review or a formal crypto audit.** Hand
this document to whoever continues the work: every finding has an ID, a
severity, an exact code pointer, and either a fix (landed) or a concrete
suggested fix (open).

---

## 1. Scope & method

- Full read of every module (~9.5k lines): `sess`, `client`, `server`,
  `balancer`, `dnstransport`, `dotransport`, `dnsmsg`, `b32`, `wire`,
  `cryptoutil`, `config`, `socks5`, `httpproxy`, `rules`, `dnsfwd`, `hud`,
  `scan`, `setup`, `i18n`, `qr`, `log`, CLI.
- Dynamic verification that actually executes the pipeline:
  - `tests/e2e/e2e.sh` — real tunnel (client → fake recursive resolver →
    server → origin), 8 live checks (SOCKS, HTTP CONNECT, plain-HTTP forward,
    52 KB multi-packet transfer, share roundtrip). **This harness found four
    serious shipped bugs** — keep it in CI (roadmap Track E1).
  - Live DoH + DoT smoke against public resolvers (real rcode-0 answers).
  - 138 unit tests incl. property/fuzz tests (fixed PRNG seeds) and
    byte-exact v2 interop vectors (`src/wirevectors.blood`).
  - CI green on ubuntu/windows/macos (check+lint+test).

## 2. Fixed findings (landed in 2.1.0 / audit commit)

| ID | Severity | Component | Finding | Fix pointer |
|---|---|---|---|---|
| A-01 | **Critical** | `server.blood` | Server crashed at startup for any domain ≥ 2 chars: FNV domain-tag multiply overflowed u64 (blood traps on overflow). The v2 server had *never* run end-to-end. | `@overflow(wrap)` + regression test; found by e2e in minutes |
| A-02 | **Critical** | `sess.alloc_id` + `client`/`server` | Stream-id recycling was unsound: client-side EOF could be unsent when the id was freed; the server kept the old life's recv state and dropped the recycled stream's bytes as "stale retransmissions" — the second tunnel stream silently never opened. | Monotonic ids per session (65535/epoch, `.None` on wrap) + server-side reincarnation reset + tests |
| A-03 | High | `client.blood` | HTTP proxy listener (`http_listen`) was dead code — never bound; README claimed it worked. | Wired (CONNECT/PAC/405) + plain-HTTP forward proxying; e2e-verified |
| A-04 | High | `server.suffix_match` | Authenticated remote crash: slicing an attacker-controlled UTF-8 CONNECT target could land inside a codepoint → trap. | Byte-wise compare (`ends_with` + `byte()`); hostile-host regression test |
| A-05 | High | `client` event loops | Unparseable HTTP-proxy requests (and non-SOCKS bytes on the SOCKS port) spun the level-triggered loop forever — CPU DoS + zombie conns. | Complete-but-unparseable heads answered 400/407 and closed; version-byte guard on SOCKS |
| A-06 | Medium | `client`/`server`/`scan` | Wall-clock step backwards (NTP) trapped every elapsed-time u64 subtraction → tunnel death. | `sess.ns_since` saturating helper at every site |
| A-07 | Medium | `client.blood` | App-side EOF left the fd registered readable forever (second hot loop). | Real deregistration (`drop_poll`) on the unwatched-eof path |
| A-08 | Medium | `dotransport` | RFC 9525 violation: IP-literal DoH/DoT endpoints sent an IP inside a **Dns** SNI (AWS-LC rejects; also fingerprint-leaking). | `ServerName.Ip4/Ip6` with iPAddress matching; live-verified |
| A-09 | Medium | `server.blood` | `listen_tcp` accepted unauthenticated TCP clients without bound → fd exhaustion. | `TCP_CLIENT_CAP = 256`; over-cap accepts closed. **Open follow-up:** make the cap configurable (`tcp_client_cap`) and return a DNS-level signal (SERVFAIL/REFUSED) instead of silent close. |
| A-10 | Medium | `client` HTTP listener | The HTTP proxy ignored `socks_user`/`socks_pass` entirely — a LAN-exposed HTTP listener was an open proxy even with credentials set. | RFC 7617 Basic enforced (407 + close), password via `std.Redacted`; same secret as SOCKS by design |
| A-11 | Medium | `httpproxy.forward_rewrite` | Forward-proxy rewrite (a) leaked hop-by-hop `Proxy-*` headers (incl. credentials) to origins, (b) dropped the header terminator so origins hung. | `Proxy-*` stripped (case-insensitive), terminator restored, Host inserted before it; e2e caught (b) live within one run |
| A-12 | Low | `wire`/`socks5`/`config` | 107 lint findings incl. structural dead code (unwired exports = shipped-but-unreachable features); wire-supplied strings decoded with silent fallbacks. | Lint gate now clean (documented allow-list for the IO idiom only); lossy UTF-8 with rationale |
| A-13 | Low | `.github`, packaging | CI was red before v2.1 (lint gate + broken windows installer + uncommitted `package.lock`). | PowerShell installer, pinned toolchain 0.0.30, committed lock, SOURCE_DATE_EPOCH |

## 3. Open findings (work items, with suggested fixes)

| ID | Severity | Component | Finding → suggested fix |
|---|---|---|---|
| O-01 | **High** | `client.tcp_send`, `client.dial_into`, `client.dotransport` TLS connect, `server.dial_target` | **Blocking dials freeze the whole event loop** (one slow upstream/resolver stalls every app connection; stdlib has no non-blocking connect). Fix direction: (1) dial queue — create socket, set non-blocking, `connect()` and treat EINPROGRESS-style writability as completion (needs `std.sys.Net.connect_nb` or raw fd option access in std); (2) until then, keep the documented bound and add a hard timeout wrapper at the FFI layer if Blood gains one. This is the biggest remaining availability bug. |
| O-02 | Medium | `server.handle_query` | Every query with an unknown `key_id` still costs a NXDOMAIN build+send; a reflection flood from one IP is bounded by `max_qps_per_src`, but distributed floods are not. Fix direction: per-key_id answer budget (NXDOMAIN rate per /24) + optional `--quiet-foreign` mode that drops instead of answering. |
| O-03 | Medium | `dotransport` | One TLS connection per DNS exchange (handshake ≈ 2 RTT per query) — slow and loud. Fix: persistent per-resolver TLS sessions with pipelined queries + idle timeout, modeled on the existing resolver-TCP reuse path. |
| O-04 | Medium | `scan` | The scanner probes **UDP only** — `https://`/`tls://` resolver entries are never end-to-end verified, so `scan` cannot rank the transports that matter most under filtering. Fix: probe each scheme (DoH GET + DoT framed probe) and emit per-transport results in `resolvers.json`. |
| O-05 | Medium | `server` (TLS side) | There is **no server-side DoT/DoH listener** — the server speaks DNS only over UDP/53 (+TCP on `listen_tcp`). Under "HTTPS-only egress" censorship the *authoritative* hop needs TLS too. Fix: `listen_dot` (TLS wrapper around the DNS path, reuse `tls.awslc`) and a documented reverse-proxy recipe for DoH fronting (see `docs/HYBRID-TRANSPORTS.md` §3). |
| O-06 | Low | `server.wm_put`/`pong_next` | LRU rebuild is O(cap) per operation and the PONG counter can wrap its LRU window (nonce-band reuse after 4096 evictions for the same cid). Fix: replace order-vec LRU with an intrusive order field (generation counter) and widen the counter to 8 bytes stored beside it. Perf/hygiene, not exploitable today. |
| O-07 | Low | `server.qps_allow` | >65536 tracked sources wipes the whole token-bucket map (one spoofed flood resets everyone's budget). Fix: random-evict a fixed batch instead of clearing, or ring-buffer the map. |
| O-08 | Low | `client` | `sent_stamps` holds one stamp per outstanding packet with no cap; a wedged cwnd with lost ACKs grows the vec. Fix: cap at `window * 4` and drop oldest. |
| O-09 | Low | `client.rules` | `direct` targets resolve through the **client's system resolver** (by design for domestic sites) — this is a deliberate DNS-leak exception; document louder in SECURITY.md and add a `direct_dns: system\|tunnel` knob. |
| O-10 | Low | `dotransport` | TLS resolvers bypass `scan`/`check` verification (see O-04) and `history_file` seeding ignores them. Same fix set. |
| O-11 | Medium | Windows port | `dotransport.load_trust` reads PEM bundles (Debian/RHEL/mac paths + `SSL_CERT_FILE`) — **no Windows cert-store integration**. Windows builds must ship a CA PEM bundle at a known path or read the store (see `docs/PLAN-WINDOWS.md` §TLS). |
| O-12 | Info | release engineering | Windows/macOS release binaries are CI-built but have never been *run* end-to-end. Before the next release tag: run the e2e harness (or at least `scan` + a SOCKS fetch) on windows-latest and macos-latest runners. |
| O-13 | Info | crypto | AES-256-GCM + BLAKE2b via `std.crypto`, TLS via AWS-LC: **unaudited integration** (library-level quality but no formal review). The tunnel's confidentiality rests on the PSK AEAD; TLS is an anti-blocking wrapper only. Keep SECURITY.md's phrasing.

**status 2027-01-02 (O-01, roadmap C4, branch `d/dial-queue`):** the stdlib DOES
have a non-blocking connect after all — `std.sys.Net.connect_start(addr) ->
TcpConnectStart` (`Connected { fd }` / `InProgress { fd }`, socket already
non-blocking, `TCP_NODELAY` applied) plus `connect_finish(fd)` (SO_ERROR check).
The server's upstream dials no longer block the loop: `dial_target_addr` +
`connect_start`; an `InProgress` dial parks in `sv.dials` (bounded by
`artery.dialq.MAX_PENDING = 64`, writable-registered under `TOKEN_DIAL_BASE`)
and completes on the writable event; a dial past `dial_timeout_ms` (new config
knob, default 4000, validated 100..60000) is swept FIFO-oldest-first and fails
exactly like a refused connect (OPEN_ERR 2 through the saved reply path).
**Remaining limitation:** `std.sys.Dns.resolve` for a fresh domain target is
still a blocking stdlib call (no async resolver in std.sys) — that one lookup
per new domain target can still stall the loop. Client-side sites
(`dial_into`, `tcp_send`, the DoH/DoT TCP connect) are the same mechanical
change on the client event loop and follow this branch. |

**status 2027-01-02 (O-07, branch `d/audit-hygiene`):** fixed. The overflow
valve no longer clears the whole token-bucket map: past `QPS_TRACK_CAP` (65536)
it evicts a small fixed batch (`QPS_EVICTION_BATCH` = 256) of the OLDEST
tracked sources (std.Map insertion order), so one spoofed flood resets at most
256 sources instead of everyone. Insertion-order behavior otherwise unchanged;
pure eviction policy regression-tested (`qps_evict_list`).

**status 2027-01-02 (O-08, branch `d/audit-hygiene`):** fixed. Outstanding RTT
stamps per resolver are capped at `window * 4` (`cap_stamps`, applied in
`transmit`), dropping the oldest so the reply path's RTT anchor stays a
still-outstanding query; a wedged cwnd with lost ACKs can no longer grow the
vec unbounded. Normal path (under cap) is byte-identical; regression-tested. |


## 4. Accepted risks (by design — do not "fix" without rethinking)

1. **Metadata is visible.** Query sizes/timing reach the resolver and the VPS.
   `pad_pow2`, `pacing`, `edns_pad` and idle backoff shrink the surface;
   they do not erase it (SECURITY.md).
2. **The VPS sees plaintext destinations** (SOCKS target headers are
   AEAD-protected in transit but terminate at your server).
3. **`direct` split-tunnel targets use the system resolver** (O-09) —
   intended for domestic reachability.
4. **NXDOMAIN for foreign queries** — the endpoint looks like a normal,
   boring authoritative NS. Silent-drop mode would be stealthier for
   targeted probes but breaks troubleshooting; keep behind a config knob
   if added (O-02).
5. **No telemetry, ever.** The only non-DNS network call is the report-only
   `update` check. Any auto-updater must stay report-only or add
   signature verification first.

## 5. How to continue the audit (for the next contributor)

```sh
export PATH="$HOME/.blood/bin:$PATH"
blood check && blood lint && blood test --engine vm   # gate
blood build -o artery
bash tests/e2e/e2e.sh ./artery                        # live pipeline, 8 checks
blood test --engine vm --seeds 3                      # extra randomized runs
```

- Re-run `scripts/doh_smoke.blood` (needs a native build with the `tls`
  deps) whenever `dotransport.blood` changes.
- Add a regression test for **every** fix (house rule since v2).
- Fuzz targets to extend: `socks5.parse_request`, `httpproxy.parse_request`,
  `rules` CIDR parsing, `dnsfwd` framing (they are pure — cheap to fuzz).
- When touching the wire (`wire.blood`/`cryptoutil.blood`): update
  `docs/PROTOCOL.md` AND regenerate `src/wirevectors.blood` vectors in the
  same commit.
