# Changelog

## 2.0.0 — 2027-01-01 (protocol v2)

Breaking protocol change: v1 clients/servers can never interoperate with v2
(the KDF binds the protocol version byte). Upgrade both ends together.

### Fixed (the v1 correctness disaster, found in a full code audit)

- Client now processes server ACKs — v1 wedged uplink after `window` packets
  (~3.8 KB) because ACKs were decrypted and dropped.
- Server no longer self-acks its own downlink from its receive base — v1
  freed unacked downlink packets one poll after sending, so any lost TXT reply
  was lost forever.
- Uplink budget math is exact (`config.uplink_budget`/`budget_chars`/
  `chars_to_payload`) and `push_qname` never drops payloads; configs that
  cannot fit are rejected at startup with the exact maximum (v1 silently
  destroyed payloads on QNAME overflow — the README's own example config was
  dead on arrival).
- HELLO_ACK rides the DATA band at `alloc_seq`; re-HELLO no longer desyncs
  windows, and HELLO_ACK/OPEN_OK nonce reuse is gone (OPEN results + PONG
  moved to dedicated control bands).
- EOF with an empty buffer is actually emitted (both directions) — half-closed
  connections and fd leaks are gone; receivers compute `eof_offset =
  off + payload.len()` so out-of-order EOF cannot strand bytes.
- Session recovery: watchdog re-HELLO with in-flight requeueing, implicit
  re-HELLO for unknown sessions, rcode≠NOERROR strikes the resolver instead of
  killing the session, mirror duplicates dedup by sequence.
- `max_sessions` is enforced (v1's cap was unreachable dead code); oldest
  eviction; session keys include key_id + domain (no cross-user cid clashes).
- Blocking dial/resolve bounded and documented; IP-literal targets skip DNS.
- Stream ids are recycled through a free-list (u16 wrap no longer reuses live
  ids); serial-number arithmetic handles u32 seq wrap; SACK covers
  base+1..base+64 (v1 covered 63); target headers buffer across pieces (long
  hostnames no longer OPEN_ERR); hard I/O errors close connections; backpressure
  caps stream buffers.

### Security hardening

- v2 KDF binds the protocol version (`artery/v2/{up,down} || 0x02 || cid`) —
  downgrade is impossible by construction.
- AAD binds `cid || seq` — captured ciphertexts cannot be re-slotted.
- Random per-query DNS ids; blind rcode injection no longer targets sessions.
- Replay watermark: live-session start time + per-(key_id, cid) LRU across GC.
- Per-source token bucket (`max_qps_per_src`) before any crypto; pre-filtering
  before key derivation; NXDOMAIN reflector bounded.
- Optional SOCKS5 user/pass auth; loud warning on non-loopback listeners.
- Server egress allow/block lists (`OPEN_ERR` reason 4).
- Prebuilt binary removed from the repository (releases only).

### Added

- DNS-over-TCP/53 transport on both ends (`tcp://` resolver entries,
  `listen_tcp`), with automatic UDP→TCP fallback per resolver (4 silent rounds)
  and reversion.
- AIMD congestion control honoring `window` (v1 ignored it) + `initial_window`
  slow start + 3-dup-ACK fast retransmit + configurable RTO clamps.
- Power-of-two padding (`pad_pow2`) and optional deflate compression
  (`compress`), both receiver-transparent via DATA flag bits.
- Aggregate mode (`mode: aggregate`) — window split across resolvers.
- Idle-poll backoff + ±30% timer jitter (no metronomic beacon during
  blackouts).
- `down_hint` negotiation (server honors the client's reply budget), EDNS-aware
  replies with compression-pointer answer names and TC truncation signaling.
- Multi-PSK servers (`psks` with names) + derived key_id framing.
- Scanner: rcode recorded, probe freshness via timestamp echo, binary-search
  MTU probe, human/`--csv` outputs, pass/fail exit code.
- CLI: `share` / `import` (`artery://` links), `check`, `update` (report-only),
  `version`, `--preset stealth|balanced|fast`, `--profile`, `--hud`, log
  levels.
- HTTP CONNECT proxy + PAC file (`http_listen`) next to SOCKS5.
- IPv6: v6 targets dialed from raw bytes, `[v6]:port` resolver/listen parsing,
  v6-only resolver lists bind a v6 socket.
- Packaging: CI (check+lint+test matrix), signed releases with SHA256SUMS,
  Dockerfile + compose, `scripts/install-server.sh`, docs (SECURITY, FAQ,
  TROUBLESHOOTING, CONTRIBUTING, ROADMAP, DEPLOY.fa).

### Docs

- PROTOCOL.md rewritten for v2 (framing, bands, flags, lifecycle, probes).
- READMEs rewritten; DEPLOY updated (multi-user, TCP, systemd client);
  COMPARISON refreshed and dated.
