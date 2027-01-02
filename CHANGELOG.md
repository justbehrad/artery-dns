# Changelog

## Unreleased

- **Desktop GUI** (`gui/desktop/`): `artery-gui` — profiles, one-click
  connect/disconnect, live rates from `status.json`, resolver-scan button,
  Persian RTL + English, Windows system-proxy toggle with restore.
  Std-only Rust serving a loopback-only page with a per-launch token.
  Optional MasterDnsVPN sidecar profiles generate a hardened
  `client_config.toml` and spawn the user-supplied client; WhiteDNS is
  proprietary and nothing of it is used (`docs/EXTERNAL-ENGINES.md`).

- **Windows installer** (`installer/windows/`): `artery-windows-setup.exe` —
  per-user, no-admin install with `client.json` generation (existing config
  never overwritten), Start-Menu/Desktop shortcuts, autostart, optional
  system proxy, and an uninstaller that reverses all of it. Release builds
  embed the engine (single-file, offline); the bootstrapper build downloads
  the release asset and verifies SHA-256 fail-closed. `scripts/set-system-proxy.ps1`
  toggles the WinINET proxy by hand (PLAN-WINDOWS W4).
- **Server management wrapper** (`scripts/artery-server.sh`): install /
  update / start / stop / status / logs / doctor / client-config / keygen /
  uninstall in one command; `install-server.sh` now installs it to
  `/usr/local/bin/artery-server`, dry-run is fully offline, the config is
  created mode-600 from the first byte, and a service that fails to stay up
  fails the install loudly with journal lines.
- **`artery scan`/`check --config client.json`**: probe with the installed
  config instead of re-typing domain/PSK/resolvers (flags still override).
- **Release pipeline**: one combined `SHA256SUMS.txt` (per-leg uploads used
  to overwrite each other), Windows smoke test + installer build in the
  release job, `workflow_dispatch` dry-run of the whole pipeline, CI jobs
  for the installer and shell scripts.
- **Client crash family closed** (audit N-11/N-13/N-16/N-19/N-23a):
  byte-wise header/suffix compares (no `utf8_boundary` traps on hostile
  input), >255-byte CONNECT hosts refused, saturating RTT clock math, and
  DoH `Content-Length` bounded to a legal DNS message.

+ `examples/cdn/worker.js` — an RFC 8484 Worker on your own domain relaying
  `/dns-query` to the VPS over the existing RFC 7766 TCP-DNS path
  (`listen_tcp`). Server-side infra only; the client gains one ordinary
  `https://` resolver entry (L3, opt-in, additive).
  stateless PONG, and the padded DATA query frozen byte-exact in
  `src/wirevectors.blood` + PROTOCOL.md (same commit).
  ubuntu-latest for every push/PR.
  socks5.parse_request, httpproxy parse family, rules text/CIDR,
  dnsfwd framing, and dnsmsg replies seeded from real-capture shapes
  (pointer-answer TXT, TC truncation, NXDOMAIN decoys, padded queries),
  bit-flipped and truncated by a fixed-seed PRNG — 2200+ hostile inputs
  per run, none may trap.
  before any length guard on DOMAIN-atyp requests — a 4-byte request
  `05 01 00 03` trapped the parser (local DoS against the SOCKS
  listener). Now guarded and fuzz-anchored.
  `--tls-sni-override`, rides `artery://` share links): decoy SNI for
  `tls://`/`https://` resolver entries. The ClientHello presents the override
  (DNS name or bare IP literal — a literal sends NO SNI and verifies via
  iPAddress SANs), the dial target and DoH `Host:` header keep the REAL
  endpoint, and web-PKI validation runs against the override name. Resolved
  before any socket is opened; a malformed value is a loud startup error
  (`sni_override_ok`: RFC 9525-shaped names, strict whitespace rules, all-
  digit last labels refused, mirrored from `tls.ServerName.parse` so config
  validation is never looser than dial time). With the key unset, wire
  behavior is byte-identical to 2.1 (default-config identity tests).
  `tls.awslc` binding hard-wires SSL_VERIFY_PEER and exposes no verify bypass
  (an unknown JSON key would otherwise be silently ignored). Re-enable the
  design when upstream adds verify modes; the refusal message names the gap.
  certificate DER is not exposed by the TLS API (a SHA-256 pin cannot be
  evaluated), and the first ClientHello flight is generated into a private
  `Wire.tx` drained all-or-nothing (no partial flush). Exact upstream needs
  documented in docs/HYBRID-TRANSPORTS §2.1 API-check block.
- **Non-blocking upstream dials on the server** (roadmap C4, audit O-01, first
  half): upstream dials (`dial_target`) no longer block the event loop. The
  socket is created with `std.sys.Net.connect_start`; an `InProgress` dial
  parks in a bounded pending-dial queue (registered for writability,
  FIFO-ordered) and completes via `connect_finish` on the writable event. A
  dial that misses `dial_timeout_ms` (new knob, default 4000, validated
  100..60000) fails exactly like a refused connect: the app sees OPEN_ERR 2
  through the normal path. Data arriving while a dial runs is buffered on the
  pending dial (one dial per stream). The connect itself no longer stalls every
  app connection; the remaining stall is the blocking `std.sys.Dns.resolve`
  for a fresh domain target (no async resolver in std.sys — documented).
- New pure dial-queue policy module `src/dialq.blood` (deadline math,
  admission cap, FIFO expiry sweep) unit-tested in the VM engine; regression
  tests named for the O-01 symptom.
- **Per-source rate-limit flood resilience** (audit O-07): when the tracked
  source cap (65536) overflows, the server now evicts a small fixed batch of
  the OLDEST tracked sources instead of wiping every token bucket — one
  spoofed flood no longer resets everyone's budget.
- **Bounded outstanding RTT stamps** (audit O-08): per-resolver `sent_stamps`
  is capped at `window * 4` (oldest dropped), so a wedged congestion window
  with lost ACKs can no longer grow client memory unbounded.
- **GUI-0 — the status contract** (`status_json_path`, `status_json_interval_ms`):
  opt-in `status.json` v1 written by the client engine (schema frozen in
  `gui/STATUS-CONTRACT.md`): est/mode/domain/uptime/window, throughput rates +
  120-sample ring, 8-event ring, per-resolver health, split-tunnel rules
  summary, listeners, and an 8-hex `psk_fingerprint` (first 8 hex of unkeyed
  BLAKE2b over the raw PSK — never the PSK itself). Written atomically
  (`std.sys.Fs.write_atomic`) on the configured interval; a failed write is a
  logged warning, never a loop crash. Default is **off** — with the path unset
  the engine performs zero status writes. Flags: `--status-json PATH`,
  `--status-json-interval MS` (validated 100..600000, fails loudly at startup).
  Pure snapshot/derivation logic is VM-tested (roundtrip, caps, fingerprint,
  health derivations); the filesystem write is native-only per repo idiom.
- **GUI-1 — the TUI ships as `artery hud`**: the `gui/prototype` dashboard
  moved into the engine package (`src/hud_tui.blood`) as the full-screen
  `artery hud` subcommand; it renders the REAL status.json written by GUI-0
  (demo data removed; keyboard 1–4 / ↑↓ / r / p / q unchanged; `--hud`
  one-line mode untouched; `artery hud --snapshot N` renders one headless
  frame). New deep-arterial-red theme (EST badge red pulse, red
  bars/sparkline, dim gray text). Acceptance test: all four tabs rendered
  from a PSK-seeded snapshot must not contain the full PSK (native in CI;
  scrub/redaction logic additionally VM-tested). Honest gaps: the live
  failover-within-5 s e2e check needs a native run (no clang in the
  sandbox); screenshots not regenerated (prototype renders stay the design
  reference). Architecture documented in gui/README.md: engine module
  (package.blood gains tui/terminal/ui.tokens deps), prototype kept as the
  standalone teaching artifact.
- **GUI-2 — Windows distribution of the TUI (script + docs)**:
  `scripts/install-hud.ps1` — per-user, no-admin installer following
  PLAN-WINDOWS W3/W6/W7: SHA256 verification against the release's
  SHA256SUMS.txt (hard-fail on mismatch), binaries + client.json into
  `%LOCALAPPDATA%\Programs\artery`, Windows Terminal profile (idempotent,
  stable GUID), Start-Menu shortcut, optional `shell:startup` autostart of
  the headless client + HUD window; `docs/DEPLOY.md` gains the full
  "Windows in full" walkthrough (SmartScreen/hash verification,
  `status_json_path` wiring, reboot survival). Honest: the dashboard ships
  inside `artery.exe` (single entry), so the installer creates an
  `arteryhud.cmd` shim (preferring a future dedicated `arteryhud.exe`
  entry build when present); the script was NOT executed on a Windows VM
  (none available here) — first real VM pass is the outstanding acceptance.
No wire-format change: 2.x clients and the hardened server interoperate
byte-exactly.
- **N-01 (High)** per-source rate limiting (`max_qps_per_src`) is keyed by
  source IP, not ip:port — a fresh source port no longer mints a fresh token
  bucket, so a host is actually constrained (and the qps map stops growing
  per-connection).
- **N-02 (High)** `max_sessions` is enforced regardless of `log_level` (the
  eviction used to sit inside the info-log gate and silently disappear under
  `quiet`/`error`); only the log line is level-gated now.
- **N-03 (High)** IPv6 CONNECT targets dial their textual address instead of
  `0.0.0.0:port` (localhost SSRF), and the egress filter sees the real host
  instead of an empty string.
- **N-04 (High)** `listen_tcp` closes connections whose inbox exceeds
  2 + 65535 bytes (a legal DNS-over-TCP frame can never exceed that) and no
  longer severs frames that arrive split across TCP segments.
- **N-05 (Med)** key_id collisions (1-byte id, 1/256 per pair) fall back to
  the remaining PSK rows on AEAD-open failure — a colliding second PSK is no
  longer silently bricked; the fallback is logged once.
- **N-07 (Med)** each `listen_tcp` connection carries its own rate bucket;
  one abusive TCP client can no longer drain the shared quota of everyone
  (over-quota frames are dropped silently, like the UDP path).
- **`artery admin` loopback JSON control socket** (`admin_listen` +
  `control_token`, previously validated but unused): one connection at a
  time, line-delimited JSON, every request authenticated by the control
  token (constant-time compare). Ops: `stats` (live sessions, per-PSK
  session counts and byte counters, uptime), `psk.list` (names only — never
  secrets), `psk.add` (runtime-only; the config file is NOT rewritten) and
  `psk.remove` (future auths only; existing sessions live until they
  re-HELLO). Protocol-level errors (malformed JSON, bad token, unknown op)
  answer + close; op-level errors answer + keep the connection. Spec:
  docs/ADMIN.md. This socket is the control seam for the GUI track
  (gui/ROADMAP-GUI.md).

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
