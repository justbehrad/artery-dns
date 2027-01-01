# Artery vs. the tools it learned from (v2)

Artery exists because four good tools each solved a different *part* of the
"DNS when everything is dead" problem. This page is an honest technical
comparison — what each does well, and what artery does differently. Verified
against each project's public docs in January 2027; treat rows as
"as-of-then" and re-check before quoting them.

The tools:

- [SlipNet](https://github.com/anonvector/SlipNet) — anti-censorship client
  (Android app + Go CLI) bundling DNSTT/VayDNS/Slipstream/SSH/NaiveProxy/Tor
  with a resolver scanner (AGPL-3.0).
- [Slipstream](https://github.com/EndPositive/slipstream) — DNS covert channel
  over multipath QUIC, written in C (Apache-2.0).
- [MasterDnsVPN](https://github.com/masterking32/MasterDnsVPN) — Go DNS tunnel
  focused on multi-resolver routing and tiny headers (MIT).
- [VayDNS](https://github.com/net2share/vaydns) — hardened DNSTT fork with
  DoH/DoT, uTLS camouflage and its own message format (CC0).

## Snapshot table (v2)

| | SlipNet | Slipstream | MasterDnsVPN | VayDNS | **Artery v2** |
|---|---|---|---|---|---|
| Resolver scanner | ✓ (app) | – | ✓ | ✓ | ✓ CLI, end-to-end probe w/ timestamp-echo freshness |
| Multi-resolver failover | partial | ✓ | ✓ | ✓ | ✓ watchdog + strikes + cooldown, never-empty pool |
| Mirror mode (send to K) | partial | ✓ | ✓ | – | ✓ first reply wins |
| Aggregate throughput mode | – | – | – | – | ✓ window split across resolvers |
| TCP/53 transport + auto UDP→TCP fallback | partial | – | partial | ✓ (DoT) | ✓ both, per-resolver memory |
| Congestion control | – | ✓ (QUIC) | – | – | ✓ AIMD + dup-ACK fast retransmit |
| Padding / size shaping | – | – | – | – | ✓ power-of-two plaintext buckets |
| Payload compression | – | – | – | – | ✓ deflate (flagged) |
| Replay protection | Noise | TLS | shared-key | Noise | timestamp + watermark LRU + seq-bound AAD |
| Multi-user PSK / egress filter | – | – | – | – | ✓ / ✓ |
| Single static binary | ✗ (app+CLI) | ✓ | ✓ | ✓ | ✓ |
| Implementation language | Go/Kotlin/Rust | C | Go | Go | **Blood** |
| License | AGPL | Apache-2.0 | MIT | CC0 | MIT |

## Where artery differs technically

- **Language.** Artery is written in [Blood](https://blood-lang.org): linear
  ownership (no data races by construction), typed effects (`needs {
  std.sys.Net }` — the compiler knows which functions touch sockets),
  hardware-accelerated AES-256-GCM, and a single small binary. It is also a
  demonstration of the language on a real systems task.
- **Downlink path.** Server→client payloads ride as raw ciphertext inside TXT
  rdata with a compression-pointer answer name — no base32 on the reply path
  and no doubled QNAME (v1 repeated the full name twice; v2 pointer-codes it).
- **Correctness-first ARQ.** v2's session layer survived a full audit: ACK
  processing on both ends, real downlink retransmission (v1 self-acked its own
  sends), exact uplink budgets validated at startup, RFC-1982 sequence
  arithmetic, EOF that closes sockets.
- **Self-healing sessions.** Re-HELLO with in-flight requeueing, implicit
  re-HELLO for unknown sessions, replay watermarks — a resolver flap or a
  server restart is a hiccup, not a restart.
- **Stealth knobs.** Power-of-two padding, optional deflate, random query ids,
  case-randomization-proof QNAME parsing, idle-poll backoff with jitter —
  none of the compared tools ship all four.
- **Operational surface.** Multi-PSK users with per-key revocation, egress
  filters, per-source rate limiting, share links, HUD — artery is built to be
  *run* by real groups, not just compiled.

## What the others still do better

- **SlipNet** is a full client *platform* (Android VPN app, protocol
  multiplexer, SSH/Tor/NaiveProxy chaining, GUI). Artery is one protocol done
  end-to-end with a CLI — pair it with your favorite SOCKS-capable app (an
  Android APK is on the roadmap).
- **Slipstream's** QUIC multipath gives proper congestion control at QUIC
  quality and 0-RTT resumption; artery's ARQ is deliberately simpler but has
  smaller per-packet framing over the QNAME bottleneck.
- **VayDNS** ships DoH/DoT *transports* (TLS-wrapped DNS) and uTLS fingerprint
  camouflage; artery's v2 transports are UDP/53 + TCP/53 — DoH/DoT fronting is
  the top roadmap item (it needs a TLS stack in Blood's std).
- **MasterDnsVPN** has more operational polish (Docker multi-arch, Termux
  builds, Telegram channel, huge user base). Artery v2 has Docker, Termux
  instructions and a fast-moving changelog — but a smaller user base.

## Fair numbers

All tunnels are bottlenecked by resolver rate limits, not by header size:
expect single-digit KB/s to a few dozen KB/s per resolver in the field for
every tool in this list, artery included. Header and codec efficiency only
decide *which* tool squeezes more out of the same 30 queries/second budget.
