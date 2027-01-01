# Changelog

## Unreleased — second-pass audit wave (client/scan)

No wire-format change.

### Client hardening (second-pass audit N-fixes)

- **N-11 (High)** — HTTP proxy pre-auth UTF-8 trap: header lookup and Basic
  auth judge complete heads on RAW bytes (no fixed-offset str slices of
  attacker text); auth is checked only after `is_complete` (also fixes the
  split-segment 407+close bug).
- **N-12 (High)** — SOCKS5 now honors RFC 1929 when `socks_user`/`socks_pass`
  are configured (the subnegotiation helpers were dead code and a
  LAN-exposed listener was an open proxy); non-offering clients are refused.
- **N-13 (High)** — split-tunnel `domain_suffix_match` goes byte-wise (the
  server's A-04 fix ported); multibyte CONNECT hosts can no longer trap the
  client when `rules_file` is set.
- **N-14 (High)** — local listeners bound: 256-conn cap, pre-request idle
  sweep (60 s), relay-pair idle sweep (300 s), and BIND/UDP-ASSOCIATE are
  answered with reply code 7 and closed instead of hanging forever.
- **N-16 (Medium)** — the last raw elapsed-time subtraction (`on_ack` RTT
  sample) goes through the saturating `ns_since` helper.
- **N-19 (Low)** — HTTP CONNECT hosts > 255 bytes are rejected (the compact
  target header's 1-byte length would wrap mod 256).
- **N-20 (Low)** — `parse_response` caps answer-record parsing at 256 and
  skips empty TXT records before allocating (reply-controlled allocation
  storm bounded).
- **N-23 (Low)** — DoH reply path: absurd `Content-Length` values (> 65535)
  fail cleanly instead of trapping; close-delimited DoH bodies (no
  Content-Length) now dispatch at close_notify; chunked transfer coding is
  rejected explicitly.

### Scanner (first-pass audit O-04 / O-10)

- `artery scan` / `artery check` verify `https://` and `tls://` entries over
  their real transports (RFC 8484 GET / RFC 7766 framed DoT, same encrypted
  tunnel probe with timestamp-echo freshness); every result row carries a
  `transport` field (`udp`/`dot`/`doh`) in the table, CSV, and
  `resolvers.json` (the field defaults to `udp`, so old history files keep
  parsing). TLS rows keep the config entry verbatim, so `--save` history
  seeds balancer health for TLS resolvers too. TLS probing needs a CA bundle;
  without one TLS entries are reported unverified, never silently downgraded.

## 2.1.0 — 2027-01-02 (v2 protocol unchanged; big survivability + product release)

No wire-format change: 2.0 clients and 2.1 servers interoperate (byte-exact
interop vectors now freeze the v2 framing — see docs/PROTOCOL.md).

### Anti-filtering / transports

- **DoH + DoT client transports** (roadmap A4): resolver entries
  `https://host[:port][/path]` (RFC 8484) and `tls://host[:853]` (RFC 7858).
  TLS 1.3 via AWS-LC (audited) — layers are provided only for the client
  subcommand. LIVE-VERIFIED against cloudflare-dns.com:443 and 1.1.1.1:853
  (real rcode-0 answers); `scripts/doh_smoke.blood` reproduces the check.
  Honest limits: AWS-LC's ClientHello is a library fingerprint (no uTLS
  mimicry), SNI is plaintext, ECH unavailable — this defeats plain-UDP DNS
  blocking, not SNI-targeted blocking.
- **EDNS0 padding option** (roadmap A5, `edns_pad`, RFC 8467-style).
- **Pacing** (roadmap A1, `pacing`, default on): new uplink data is spread
  over the measured RTT (srtt/cwnd per packet) instead of bursting; watchdog
  and poll cadence keep their jitter.
- Retransmissions route to the **fastest healthy resolver** (roadmap A6);
  per-resolver **throughput accounting** (roadmap A2) feeds health scoring;
  `history_file` seeds balancer health from `artery scan --save resolvers.json`.

### Correctness (found by the new local e2e harness — tests/e2e/)

- **Server crashed at startup** for any real domain: the FNV domain-tag
  overflowed u64 (blood traps). Regression-tested; `tests/e2e/e2e.sh` found it
  in five minutes — the v2 server had never once run end-to-end.
- **The second tunnel stream usually broke**: stream-id recycling was unsound
  (client EOF pending/lost while the server kept the old life's state — its
  fresh bytes were dropped as stale retransmissions and the target never
  dialed). Stream ids are now strictly monotonic per session, and session
  reassembly self-heals a genuinely reincarnated id.
- `suffix_match` could trap slicing attacker-controlled UTF-8 CONNECT targets
  (authenticated remote DoS) — now byte-wise (ends_with + byte()).
- Wall-clock step backwards (NTP) would trap every elapsed-time subtraction
  and kill long-running tunnels — all sites go through a saturating helper.
- Unparseable HTTP-proxy requests busy-looped the event loop (CPU DoS);
  non-SOCKS bytes on the SOCKS port likewise — both answered and closed.

### Product (roadmap B1/B2/B3/B4/B5)

- **HTTP proxy listener actually works**: `http_listen` was never bound in
  v2 (dead feature). Now CONNECT + PAC + 405, split-tunnel aware — plus
  **plain-HTTP forward proxying** (absolute-URI GET/POST/HEAD, origin-form
  rewrite), which v2 shipped without.
- **Split tunneling** (`rules_file`): DOMAIN-SUFFIX / DOMAIN / IP-CIDR (v4+v6)
  rules with a default action; `direct` targets dial locally with a bounded
  poll-band relay (backpressure, half-close). Applied to SOCKS and HTTP.
- **Tunnel DNS forwarder** (`dns_listen` / `dns_forward`): a local UDP DNS
  listener relaying queries through the tunnel (RFC 7766 framing inside a
  stream, private query-id rewriting, 5 s reaping).
- **`artery setup`** interactive wizard (i18n-aware, unattended flags) writing
  server.json/client.json/systemd unit; `scan --save`; `check --timeout`;
  `share --qr` guidance (local-only QR — never paste PSK links into web QR
  sites); version 2.1.0.
- **HUD upgrade**: throughput bytes/s, sparkline, recent events ring.
- **i18n**: en/fa CLI strings, `--lang fa`, client `lang` field.
- **Keepalive**: control-band PINGs on idle polls (never wedge the window).
- **Downlink decoy hardening**: every TXT candidate is AEAD-tested, matching
  the scanner, so resolver-injected decoy records cannot starve the session.
- Packaging: `install-server.sh` hardening (idempotent, unattended, checksum
  verified), `install-termux.sh`, docs/GUIDE-FA.md (Persian user guide),
  docs/DOH.md, docs/FREE-INFRA.md (free-stack recipes, dated caveats).
- Tests: 133+ unit (fuzz/property for b32/dnsmsg/sess with fixed PRNG seeds),
  byte-exact v2 interop vectors, and the local e2e harness (8 live checks).

### CI

- Green for the first time in the repo's history: the lint gate ships with a
  documented blood-lint.json (the non-blocking-IO catch idiom was 70 of the
  107 pre-existing findings), windows uses the PowerShell installer, the
  toolchain is pinned (0.0.30) and package.lock is committed (reproducible
  dependency hashes). Release builds add SOURCE_DATE_EPOCH.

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
