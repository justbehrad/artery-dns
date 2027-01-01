# Artery vs. the tools it learned from

Artery exists because four good tools each solved a different *part* of the
"DNS when everything is dead" problem. This page is an honest technical
comparison — what each does well, and what artery does differently.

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

## What artery takes from each

| Idea | From | In artery |
|---|---|---|
| End-to-end verified resolver probe ("is *my server* reachable *through this resolver*?") | SlipNet's Prism mode | `scan` does an encrypted probe-HELLO and verifies the AEAD-open + timestamp freshness of the HELLO_ACK — no HMAC side-channel needed, the tunnel itself is the proof |
| Mirror / send-everywhere | Slipstream's parallel routing, SlipNet's Soar | `mode: mirror` with `mirror_k`, duplicates dropped server-side by sequence, first reply wins |
| Tiny uplink headers + adaptive routing + health strikes | MasterDnsVPN | 10-byte DATA header (+4 B seq prefix), strike counters, cooldown, latency-preferred selection |
| Hardened basics: MTU probing, session survival across resolver outages, documented wire format | VayDNS | encrypted PING/echo MTU probe per resolver, watchdog re-HELLO, `docs/PROTOCOL.md` written for other implementers |

## Where artery differs technically

- **Language.** Artery is the first tunnel written in
  [Blood](https://blood-lang.org): linear ownership (no data races by
  construction), typed effects (`needs { std.sys.Net }` — the compiler knows
  which functions touch sockets), AES-256-GCM with hardware acceleration, and
  a single ~1 MB static binary. It is also a demonstration of the language on
  a real systems task.
- **Downlink path.** Server→client payloads ride as raw ciphertext inside TXT
  rdata — no base32 on the reply path, so ~60 % more payload per response
  than QNAME-only encodings on the direction that carries most bytes.
- **Uplink header.** DATA packets cost 10 bytes of plaintext header + 4-byte
  seq prefix + 16-byte GCM tag. MasterDnsVPN's 5–7 B headers skip
  per-stream reassembly; artery keeps offset-based reassembly (robust under
  heavy loss) at 14 B total framing.
- **Control/data sequence split.** ACKs/PONGs use a separate 0x80000000+
  sequence space so control traffic can never punch holes in the receiver's
  DATA window (a failure mode that stalls naive ARQ tunnels), and control
  nonces can never collide with DATA nonces.
- **Stateless server probes.** PING is answered without a session (echo
  PONG), so MTU probing works even when the session was garbage-collected —
  useful for scanners and for clients recovering from a server restart.

## What the others still do better

- **SlipNet** is a full client *platform* (Android VPN app, protocol
  multiplexer, SSH/Tor/NaiveProxy chaining, GUI). Artery is one protocol done
  end-to-end with a CLI — pair it with your favorite SOCKS-capable app.
- **Slipstream's** QUIC multipath gives proper congestion control and 0-RTT
  resumption; artery's ARQ is deliberately simpler and loss-heavier but has
  smaller per-packet framing over the QNAME bottleneck.
- **VayDNS** ships DoH/DoT transports and uTLS fingerprint camouflage; artery
  is UDP-first (DNS-over-TCP transport is on the roadmap) and makes no
  attempt to look like anything other than DNS.
- **MasterDnsVPN** has more operational polish (Docker, Termux builds,
  Telegram channel, huge user base). Artery is new — treat v1 as a working
  core, not a battle-tested product.

## Fair numbers

All tunnels are bottlenecked by resolver rate limits, not by header size:
expect single-digit KB/s to a few dozen KB/s per resolver in the field for
every tool in this list, artery included. Header and codec efficiency only
decide *which* tool squeezes more out of the same 30 queries/second budget.
