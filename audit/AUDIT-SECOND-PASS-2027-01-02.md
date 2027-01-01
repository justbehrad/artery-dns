# Second-pass audit — independent review (2027-01-02)

> **این فایل چیست؟** یک بازبینی مستقل دوم از کل پروژه (بعد از `docs/AUDIT.md` که
> بازبینی اولِ integration بود). این گزارش هیچ چیزی در `docs/` را تغییر نمی‌دهد —
> فقط در `audit/` زندگی می‌کند تا با کار جاریِ بقیهٔ مشارکت‌کننده‌ها تداخل نکند.
>
> **TL;DR فارسی:** پایه‌ی پروژه سالم است — `blood check` سبز، `blood lint` خروجی ۰،
> تفرس‌های e2e و interop واقعی‌اند، و ۴ یافتهٔ شناخته‌شده (O-01, O-02, O-07, O-08)
> دوباره تأیید شدند. اما این گذر دوم **۲۵ یافتهٔ جدید** پیدا کرد؛ مهم‌ترین‌ها:
> دور زدن rate-limit با تغییر پورت منبع (N-01)، خاموش‌شدن سقف نشست‌ها با
> `log_level: quiet/error` (N-02)، SSRF لوکال‌هاست برای تارگت‌های IPv6 (N-03)،
> بی‌اثر بودن کامل `socks_user/socks_pass` روی لیسنر SOCKS5 (N-05)، و دو خانواده
> کرشِ `utf8_boundary` در مسیر HTTP/SOCKS کلاینت و `rules.blood` (N-04, N-06).
> هیچ‌کدام wire protocol را نمی‌شکنند؛ همه با فیکس‌های کوچک و قابل‌تست قابل بستن‌اند.
> اولویت‌بندی فیکس: بخش ۶.

> **به‌روزرسانی وضعیت — موج ۲ (`03cb312`) و بعد از آن:** فیکس‌های O-01/O-07/O-08
> در wave PR #1 و فیکس‌های سمت سرورِ N-01، N-02، N-03، N-04، N-05 و N-07 در
> موج ۲ راستی‌آزمایی شدند (سند کامل اعتبارسنجی: کامیت‌های همین روز). رگرسیونِ
> dial که موج ۲ در merge برگردانده بود دوباره فیکس شد (`c1ccda5`). گذر سومِ
> audit روی کد موج ۲ یافته‌های H-1…H-8 و K-1…K-8 را داد که در کامیت
> «wave-2 audit fixes» رفع شدند (H-1 پردازش دوبارهٔ فریم‌های TCP، K-1 کرش
> utf8_boundary در HUD، K-2 نمایش قدیمی‌ترین رویدادها و …). همچنان باز:
> N-06 (فیلتر egress برای IP literal)، N-08…N-23 سمت کلاینت، و موارد Low
> باقی‌ماندهٔ H/K که در سند audit مکمل ثبت شده‌اند.

---

## 1. Scope and method

- **Baseline:** commit `27672d8` (v2.1.0 + resolver-bank presets), branch `main`.
- Full read of every module (`~14.6k` lines of `.blood`), split across two
  independent deep-review passes plus a toolchain/infrastructure pass:
  - pass A: `client.blood`, `sess.blood`, `wire.blood`, `wirevectors.blood`,
    `cryptoutil.blood` (with call-site verification into `socks5`, `httpproxy`,
    `dnsmsg`, `config`, `server`, `dnsfwd`)
  - pass B: `server.blood`, `dotransport.blood`, `dnsmsg.blood`, `b32.blood`,
    `dnstransport.blood`, `balancer.blood`
  - pass C (this file's author): `socks5.blood`, `httpproxy.blood`,
    `rules.blood`, `hud.blood`, `log.blood`, plus CI/release workflows,
    `Dockerfile`, `docker-compose.yml`, `package.blood`, `blood-lint.json`,
    `scripts/`, `tests/e2e/`, `examples/`.
- Dynamic checks performed for this audit (Linux x86-64, Blood 0.0.30 + Clang 19):
  - `blood check` → **ok**
  - `blood lint` → **exit 0** (72 advice-level findings, none gate-blocking;
    see N-25)
  - `blood test` (native) — result recorded in §3
  - `tests/e2e/e2e.sh` was **not** re-run in this pass (needs the built
    engine binary; AWS-LC build deps not present in the audit sandbox) — the
    harness itself was reviewed line-by-line instead (§4).
- Language-laws checklist applied everywhere: overflow traps, `utf8_boundary`,
  `bounds_check`, unchecked `Option` unwraps, linear-fd ownership, service
  wiring.

## 2. Relation to docs/AUDIT.md (first pass)

`docs/AUDIT.md` (A-01…A-13 fixed, O-01…O-13 open) was treated as ground truth
about *what the team already knows*. This pass **re-verified a sample** of the
open findings with exact line evidence and found what is below. Nothing in
this report contradicts the first pass; several first-pass claims got *stronger*
(e.g. O-01 is confirmed on two independent legs; O-07 is worse because of
N-01).

| ID (first pass) | Verdict | Evidence |
|---|---|---|
| O-01 blocking dials freeze the loop | **CONFIRMED** (both legs) | `client.blood:1711` (`tcp_send` → `Net.connect`), `client.blood:2239` (`dial_into`) + blocking system-resolver lookup `client.blood:2218`; called from the pump (`:252`, `:295`) and `process_socks`/`process_http` (`:2133`, `:2353`, `:2382`) |
| O-02 unknown key_id NXDOMAIN cost | **CONFIRMED** | `server.blood:779-791` → `answer_foreign` (`:835-841`) runs on every miss — and is *unbounded per host* because of N-01 |
| O-07 qps map wipe >65536 sources | **CONFIRMED** | `server.blood:720-723` replaces the whole Map |
| O-08 `sent_stamps` unbounded | **CONFIRMED** | pushed per send/retransmit (`client.blood:240-243`, `289-292`), popped one-per-reply only (`:1449-1451`); no cap anywhere |

## 3. Toolchain/CI status observed during this audit

| Check | Result |
|---|---|
| `blood check` @ `27672d8` | ok |
| `blood lint` | exit 0; 72 advice findings (`needless_clone` in CLI arg plumbing, `unmarked_copy` in `dotransport`, 1 `unused_needs` in `scripts/doh_smoke.blood`) — advice is non-blocking by config; CONTRIBUTING's "new ones in your diff = fix them" is a review convention, not a gate |
| `blood test` (native, 0.0.30 + clang 19) | see run below |
| `package.lock` | committed and pinned to toolchain 0.0.30 (reproducible-deps claim holds) |
| CI matrices | `.github/workflows/ci.yml` runs check+lint+test on ubuntu/macos/windows; release workflow builds 3-platform artifacts + SHA256SUMS, `SOURCE_DATE_EPOCH` set — matches the claims in README/docs |

> **N-25 — Info — lint policy drift.** CONTRIBUTING says "`blood lint` warnings
> block CI" while the current gate passes with 72 *advice* findings on `main`.
> Either say "warnings block, advice doesn't" in CONTRIBUTING, or wire advice
> into the gate — today the sentence is half-true and a new contributor will
> burn time on it. (Docs fix, no code.)

## 4. e2e harness review (static)

`tests/e2e/e2e.sh` + `tests/e2e/forwarder.py` really do exercise the full
pipeline (fake recursive resolver → server → origin; SOCKS5, HTTP CONNECT,
plain-HTTP forward, 52 KB multi-packet transfer, share roundtrip). Two gaps
worth filing (not bugs):

- **N-24 — Info — e2e has no hostile-input cases.** All inputs are
  well-formed. A 20-line addition (a SOCKS greeting with a non-UTF-8 byte, an
  HTTP head with a multibyte header name, a CONNECT to an IPv6 literal) would
  have caught N-03/N-04/N-05/N-06 pre-release. Cheap, high value.
- The harness asserts on stdout text only; a `--fuzz` mode feeding the
  property-test corpora into the live listeners would close the same gap
  harder (matches first-pass O-items' "fuzz the parsers" spirit).

## 5. New findings (N-xx)

Severity scale: **Critical** = remote unauth crash/compromise · **High** =
auth'd or LAN crash / security property broken / resource exhaustion ·
**Medium** = wrong behavior, availability loss, filter bypass · **Low** =
hygiene, latent · **Info** = docs/consistency.

### Server side

| ID | Sev | Where | Finding → fix |
|---|---|---|---|
| **N-01** | **High** | `server.blood:724`, `addr_key` `:742-744` | **Per-source rate limit is keyed by ip:port, not IP.** `addr_key` = `show(SocketAddr)` which includes the port, so every new source port gets a fresh token bucket → `max_qps_per_src` never constrains a host; also drives the map to the O-07 wipe threshold orders of magnitude faster. Fix: key on `SocketAddr.ip()` (the std exposes `.ip()`/`.text()`; unused today). Regression test: two queries, same IP, different ports, assert the second is throttled. |
| **N-02** | **High** | `server.blood:1172-1175` (`evict_oldest`) | **`max_sessions` enforcement is gated on the log level.** `sess_drop(...)` sits inside `if artery.log.enabled("info", cfg.log_level)` — with `log_level: "quiet"/"error"` the cap silently disappears → unauthenticated session growth (memory/fd exhaustion; idle GC only reaps *idle* sessions). Fix: make `sess_drop` unconditional; gate only the log line. Regression: max_sessions=2, log_level=error, open 3 sessions, assert the oldest was dropped. |
| **N-03** | **High** | `socks5.blood:255-264` + `server.blood:1403-1406` | **IPv6 CONNECT targets dial `0.0.0.0:port` (localhost SSRF).** `decode_target` returns `host: ""` with the address only in `t.v6`; `server.blood` never reads `.v6` → `IpAddr.parse("")` fails → `stub_ip()` = `0.0.0.0` → server dials *itself* on the client's port, and `target_allowed("")` bypasses the egress filter entirely. Authenticated clients only — but that's the threat model. Fix: format `t.v6` textually (or add a raw-bytes dial path) and run it through `target_allowed`. Also the reason every IPv6 CONNECT is simply broken today. |
| **N-04** | **High** | `server.blood:635` + peel loop `:660-680` | **`listen_tcp` inbox grows unboundedly for an unauthenticated client.** Up to 65535 bytes are appended per poll event; the peel loop only consumes when a full frame completes; nothing caps `inbox.len()` and every read refreshes `last_ns`, so the 30 s GC never reaps it → one dribbling TCP client OOMs the server (cap is 256 such conns). Fix: close when `inbox.len() > 2 + 65535` (a legal DNS-over-TCP frame can never exceed that). |
| N-05 | Medium | `server.blood:779-791` vs `cryptoutil.blood:68-70` | **key_id collision promise unimplemented.** First matching PSK row wins; on AEAD-open failure there is no fallback to other rows with the same 1-byte id, despite the doc comment promising it — a colliding second PSK is silently bricked (all its queries → NXDOMAIN, no signal). Fix: iterate remaining rows on `open_up` failure; log once. |
| N-06 | Medium | `server.blood:1239-1254` (`target_allowed`) | **IP-literal targets bypass the domain-suffix egress filter in blocklist mode.** `blocked_targets` matches suffixes only; a v4 literal for a blocked host dials fine (whitelist mode fail-closes literals; blocklist mode does not). Fix: add optional `ip-cidr` entries to the filter and match literals against them (v4 dotted quad, v6 from `t.v6` — also fixes half of N-03). |
| N-07 | Medium | `server.blood:677` | **All `listen_tcp` clients share one rate bucket** keyed on `zero_addr()` — one abusive TCP client drains the shared bucket and everyone's TCP queries are silently dropped (and the aggregate TCP rate is capped at `max_qps_per_src` regardless of client count). Fix: rate-limit per TCP connection (or real peer id from `accept`). |
| N-08 | Low | `server.blood:1005-1033`, `WATERMARK_CAP 512` | Replay of a captured DATA query is possible once its cid's watermark entry is LRU-evicted (open_up succeeds — genuine ciphertext — session recreated, head re-dialed; ~1.1 KB answer can be aimed at a spoofed source). Bound the risk by keeping the watermark in the session-index map or raising the cap; field data first (needs >512 live cids per window to matter). |
| N-09 | Low | `server.blood:1270-1285` | Per-stream `pending` head fragments linger for streams that never complete; an auth'd client can spray 65536 half-open sids (~17 MB/session) until eviction. Fix: bound `pending.len()` (evict oldest with OPEN_ERR). |
| N-10 | Low | `dnsmsg.blood:218-240` + `config.blood:352` | Near-limit `down_payload` (65000) + long QNAME can exceed the 65507 UDP ceiling → every max-size reply fails EMSGSIZE silently (`send_to` swallows, `server.blood:862`) and big transfers wedge invisibly. Fix: clamp the effective reply budget to `min(edns_limit, 65507 - qname - overhead)` and log TC decisions. |

### Client side

| ID | Sev | Where | Finding → fix |
|---|---|---|---|
| **N-11** | **High** | `client.blood:2290-2291` + `httpproxy.blood:72/76/98` | **Pre-auth UTF-8 boundary trap in the HTTP proxy auth path.** `proxy_auth_ok` runs on *every* read event before the completeness check; `header_value` lossy-decodes and byte-slices attacker-supplied text at fixed offsets (`line[0..want.len()]`, `v[0..6]`) → a `Proxy-Authorization:` value whose byte 6 lands mid-U+FFFD traps `utf8_boundary` → the client **process dies**. Reachable exactly when `socks_user/pass` is set (LAN exposure). Fix: locate/compare headers on raw bytes (like `header_end` does), and judge auth only after `is_complete` (also fixes the split-segment 407+close bug). Regression: replay the exact bytes above in a test. |
| **N-12** | **High** | `client.blood:2104-2105` | **SOCKS5 auth is dead code — the listener is always no-auth.** The greeting is always answered method 0x00; `build_method_reply_auth`/`greeting_offers_auth`/`parse_auth`/`build_auth_reply` have zero callers. With `socks_listen` on a LAN address and credentials set, it is still an open proxy (A-10's exact defect, fixed for HTTP only; `main.blood` even *warns* when credentials are missing — implying they work). Fix: honor the RFC 1929 subnegotiation when creds are configured; refuse non-offering clients. |
| **N-13** | **High** | `rules.blood:113-128` (`domain_suffix_match`) | **The A-04 bug class is still alive in the client's split-tunnel rules.** The server got the byte-wise `suffix_match` fix; the client reimplementation still slices (`h[h.len()-s.len()..]`, the 1-byte dot check) → a CONNECT host containing a multibyte char straddling the slice boundary traps `utf8_boundary` → client dies whenever `rules_file` is configured. Fix: port the server's byte-wise compare (or share one helper). Regression: `domain_suffix_match("x\u{FFFD}x.com", "x.com")` must be `false`, not a trap. |
| **N-14** | **High** | `client.blood:1852-1868`, `2109-2145`, `2564-2624` | **No connection cap, no idle timeout; BIND/UDP-ASSOC conns hang forever.** `accept_one` pushes unconditionally (no analog of the server's `TCP_CLIENT_CAP`); a BIND/UDP-ASSOC request (or an unfinished greeting) sends nothing and is never closed, holding an fd + 64 KB inbox forever; `socks5.request_cmd` — written exactly to answer those — is dead code; DirectPairs have no idle timeout. Fix: answer unsupported commands with code 7 + close, cap concurrent conns, add an idle timeout. |
| **N-15** | Medium | `sess.blood:144-151`, `client.blood:322-327`, `2767-2789` | **Stream-id exhaustion is permanent, and dnsfwd burns an id per query even when rejected.** `alloc_id` never recycles (`ids.free` written by `release_id` but never read; no epoch rotation despite the comment) → after 65535 total streams the client refuses all new CONNECTs until restart; `dnsfwd_query` allocates *before* the pending-table insert, so a full/deduped table still consumes an id (`dns_listen` is a plain spoofable UDP socket → any LAN host can accelerate exhaustion). Also latent: `gc_finished_streams` + `dnsfwd_delivery.close_stream` can double-release an id — harmless while the free list is dead, but consuming it later re-introduces A-02. Fix: consume `ids.free` or rotate the epoch on re-HELLO; allocate after the insert; assert single-release. |
| **N-16** | Medium | `sess.blood:749` | **One raw elapsed-time subtraction survives in `on_ack`** (`(now_ns - first) / 1e6`) — every other site uses the saturating `sess.ns_since` (A-06); this one traps if the wall clock steps backwards between queueing and the ACK → client dies. Fix: `ns_since`. |
| **N-17** | Low | `client.blood:443-445`, `312-316`, `497-503` | The re-HELLO sequence guard can never rewind `next_seq`: once `SEQ_REHELLO_GUARD` (0x7F000000) is hit, every pump pass fires another HELLO (~50 extra q/s forever) and DATA seqs climb into the control band → AEAD nonce reuse (DATA vs ACK/PONG/BYE). ~2.1e9 seqs / ~430 GB uplink away — years at tunnel rates. Fix: fresh epoch on re-HELLO (the protocol's recv-window resync already supports it). |
| **N-18** | Low | `client.blood:590-635` | `Conn.outbox` is the one unbounded buffer left: the client ACKs server data immediately regardless of app consumption, so an app that stops reading grows the outbox → OOM. Fix: cap at `window * 4` (matches first-pass O-08's shape) and stop ACKing unconsumed data. |
| **N-19** | Low | `client.blood:2414-2443` + `socks5.blood:223` | HTTP CONNECT hosts > 255 bytes pass through as `ATYP_DOMAIN`; `encode_target`'s length byte wraps mod 256 → the server decodes a short garbage host and treats the tail as stream payload (desync + wrong dial). SOCKS path is safe (≤255 by construction). Fix: reject hosts > 255 in `target_from_http`. |
| **N-20** | Low | `dnsmsg.blood:153-182` | `parse_response` allocates one Vec per answer record with no cap on the reply-controlled `ancount` (≤65535), including zero-length rdata → ~720 KB hostile reply = ~65k allocations, replayed for every datagram in `drain_udp`. Fix: cap `an` (e.g. 256) / skip empty non-TXT records before allocating. |
| N-21 | Info | `client.blood:546-548` | Client never handles downlink PING or BYE (latent: the v2 server never sends either). Add the guard before the protocol grows them. |
| N-22 | Info | `config.blood:322-376` | No upper bounds in `validate_client` (`window`, `poll_ms`, `rto_max_ms`, …) → absurd operator configs trap at multiply sites (`client.blood:723/686/447/1919`, `sess.blood:878`). Fail loudly in validation instead. |

### Shared / infra

| ID | Sev | Where | Finding → fix |
|---|---|---|---|
| N-23 | Low | `G-5/G-6` merged — see below | **DoH reply path:** (a) `dotransport.blood:347/940/966` — an attacker-controlled `Content-Length: 18446744073709551615` (legal u64) traps `head_len + body_len` on the next `reply_state` → client dies (TLS peer = the resolver endpoint, so "authenticated" attacker); fix: reject Content-Length > 65535 or use saturating math. (b) `dotransport.blood:944-948/440-451/765-769` — close-delimited DoH bodies can never dispatch: `reply_state` always returns `Waiting` without Content-Length, `conn_peer_closed` is dead code, and `Ended` is treated as `tls_fail` even with a complete body buffered → resolvers behind fronting proxies that omit Content-Length starve the pool. Fix: consult `conn_peer_closed` after `Ended` and dispatch the buffered body; reject/decode `Transfer-Encoding: chunked` explicitly. |
| N-24 | Info | `tests/e2e/e2e.sh` | e2e has zero hostile-input cases (see §4). |
| N-25 | Info | `docs/CONTRIBUTING.md` vs `blood-lint.json` | Lint-policy drift: "warnings block CI" but 72 advice findings pass on main. Clarify the sentence or gate advice. |

## 6. Suggested fix order (impact-per-line, wire-safe)

1. **One-line state fixes:** N-01 (key on IP), N-02 (unconditional `sess_drop`),
   N-04 (inbox cap), N-16 (`ns_since`), N-19 (length check). All small, all
   regression-testable, none touch the wire.
2. **Auth correctness:** N-12 (SOCKS RFC 1929), N-11 (raw-byte header compare +
   auth-after-complete). These are the two that matter for LAN-exposed
   listeners.
3. **Crash family:** N-13 (port A-04's byte-wise suffix match to `rules`),
   N-23a (Content-Length bound). Then N-23b (close-delimited DoH).
4. **Resource bounds:** N-14 (conn cap/timeout/answer BIND), N-15 (id recycle),
   N-18 (outbox cap), N-20 (`ancount` cap), N-09 (`pending` cap), N-10
   (reply-budget clamp).
5. **Filter/egress:** N-03 + N-06 together (v6 dial + literal-IP filter rules),
   N-07 (per-conn TCP bucket), N-05 (key_id row fallback).
6. **Hygiene:** N-17, N-21, N-22, N-08, N-24, N-25.

House rules apply unchanged: every fix ships with a regression test; wire
changes (none of the above require one) would need PROTOCOL.md + vector
regeneration in the same commit; `blood check && blood lint && blood test
--engine vm` green; e2e for anything touching `client.blood`/`server.blood`/
`sess.blood`.

## 7. What is solid (verified, not assumed)

- **AEAD slot binding is real:** nonce = dir‖cid‖seq, AAD = cid‖seq
  (`cryptoutil.blood:79-105`); `handle_query` rejects `d.seq != seq`
  (`server.blood:828`); stale DATA dropped by RFC-1982 windows
  (`sess.blood:598-604`); OOO stash capped (4096); mirror dup control ring
  capped (64).
- **DNS wire parsing is trap-free by construction:** `skip_name` treats
  pointers as a 2-byte skip (no decompression bombs/cycles); every read
  bounds-checked with `Malformed`; fuzz/property tests over truncation +
  bit-flips exist (`dnsmsg.blood:431-522`).
- **The A-04 fix is real and tested** on the server (`server.blood:1215-1236`)
  — which is exactly why its survival in `rules.blood` (N-13) is easy to miss.
- **HELLO freshness math is underflow-safe** (`server.blood:963` guards the
  subtraction; `sess.ns_since` saturates at the checked call sites).
- **Bounded resources where they exist:** TCP accept cap with over-cap close,
  token refill clamped, TXT payload clamped to 65000 with honest TC signaling,
  dotransport inbox cap 262144, balancer never returns an empty pick.
- **fd hygiene on teardown is disciplined** in the client (deregistration on
  every path, error-streak hard close, A-07 fix intact).
- **PSK handling is conservative:** per-direction per-cid keys, version bound
  into the KDF, keys wiped at shutdown, password compare via `std.Redacted`
  where it exists.

## 8. Honesty limits of this audit

- Static review + language-law reasoning; only `check`/`lint`/`test` were
  executed in this pass — the live e2e and DoH/DoT smokes were reviewed, not
  re-run (no AWS-LC build deps in the audit sandbox).
- No formal crypto review (unchanged from first pass O-13): AES-256-GCM +
  BLAKE2b via `std.crypto`, TLS via AWS-LC — library-level quality, unaudited.
- The two deep-review passes were performed by independent automated reviewers
  and then line-verified by the integrator of this report; a human reviewer
  should still own the merge of fixes. Severity labels assume the documented
  threat model (PSK-authenticated clients; LAN for the local listeners).
