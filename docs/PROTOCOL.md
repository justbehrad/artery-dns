# Artery wire protocol v2

This document specifies the on-the-wire format so independent implementations
can interoperate. Everything here is implemented in `src/wire.blood`,
`src/cryptoutil.blood` and `src/sess.blood`.

**What changed from v1** (v1 and v2 can never interoperate — the KDF binds the
protocol version byte):

- Uplink framing carries a `key_id` byte (multi-PSK servers).
- The KDF binds `0x02`; the AAD binds the sequence number (`cid || seq`).
- HELLO_ACK rides the DATA band at the sender's next sequence (no more window
  desync on re-HELLO); OPEN results, ACKs and PONGs use a dedicated control
  band; BYE carries the stream id in its payload.
- The SACK mask covers `base+1 .. base+64` (v1 covered only 63 slots).
- DATA flags gained PADDED (power-of-two size shaping) and COMPRESSED (raw
  deflate) bits.
- Servers honor the client's `down_hint`, advertise EDNS limits, set TC on
  truncation, and answer unknown-session DATA with an implicit re-HELLO.
- TCP/53 is a first-class transport (`tcp://` resolver entries, `listen_tcp`).

## Transport

Tunnel datagrams ride in standard DNS messages from the client to recursive
resolvers, which forward them to the authoritative nameserver (the VPS):

- **Uplink** (client → server): a TXT query. The QNAME is
  `<cid-label>.<payload-labels...>.<tunnel-domain>` where
  - `cid-label` = base32 of a 5-byte session id (8 chars, RFC 4648),
  - `payload-labels` = base32 of the framed payload, split at 63 chars,
  - QNAME wire budget: 253 bytes total. The client computes the exact per-domain
    plaintext budget at startup (`artery.config.uplink_budget`) and refuses
    configs whose `query_payload` cannot fit — payloads are never trimmed.
  The question type is TXT, class IN, EDNS0 OPT record advertising `edns_size`.
  The query id is random per query (blind off-path injection of forged rcodes
  cannot target a session).
- **Downlink** (server → client): the TXT answer rdata carries raw bytes
  (no base32 — the reply path keeps its full 8 bits per byte), split into
  strings of at most 255 bytes. Every query gets exactly one reply, and every
  reply carries exactly one datagram: a resolver forwards the first reply and
  drops the rest.

### The server as a name server

Recursive resolvers check a reply before they pass it on. `src/dnsauth.blood`
implements what they check; `tests/e2e/real-resolver.sh` proves it against
Unbound and BIND.

- The question section repeats the query's question byte for byte, letter case
  included (resolvers randomise the case, "DNS 0x20"). The answer's owner name
  is a compression pointer to it.
- `AA` is set, `RA` is clear, `RD` and the opcode are copied. A query with an
  OPT record gets a reply with one.
- The whole reply fits `min(edns_size, the query's advertised UDP size)`, or 512
  bytes for a query without EDNS0, or 65535 over TCP. DATA datagrams are sized
  for the longest possible question, so a retransmission fits any later query
  from the same kind of requester. They are never cut: a shortened datagram does
  not decrypt. If one still cannot fit, the reply is empty with `TC` set and the
  resolver repeats the query over TCP.
- Queries for the tunnel domain itself: `NS` (when `ns_host` is configured) and
  `SOA` are answered, everything else is NOERROR without data. NXDOMAIN at the
  apex would tell a resolver that no name below it exists either (RFC 8020).
- Names below the tunnel domain that are not a valid datagram: NXDOMAIN with the
  SOA. This is also what QNAME-minimising resolvers see for their shortened
  question, after which they ask for the full name.
- Names outside the tunnel domain: REFUSED.

### Transports per resolver

Resolver entries: `udp://ip:port` (default), `tcp://ip:port`, or bare
`ip[:port]` (UDP). TCP framing is RFC 7766 (2-byte big-endian length prefix).
A client that sees 4 consecutive silent timeouts on a UDP resolver
automatically tries the same resolver over TCP/53 and remembers the working
transport (reverting after 4 TCP failures). Servers open a TCP listener when
`listen_tcp` is set; TCP conns idle > 30 s are collected.

TLS transports (A4) ride the same DNS messages inside TLS 1.3:

- `https://host[:port][/path]` — **DoH** (RFC 8484). Default port 443, path
  `/dns-query`. One GET per exchange: `GET <path>?dns=<base64url(query wire)>`
  with `Host`, `Accept: application/dns-message`, `Connection: close` (ALPN
  `http/1.1`). The reply must answer HTTP 200; the DNS message is the
  Content-Length-bounded body, or read-to-end when no Content-Length is
  present. There is no base32/base64 around the tunnel payload beyond the
  `?dns=` parameter encoding — the same wire bytes as the UDP path.
- `tls://host[:port]` — **DoT** (RFC 7858). Default port 853. RFC 7766
  framing inside TLS, one query per connection, closed after the reply
  (RFC 9150: no ALPN offer).
- Both resolve the entry's hostname once at startup; SNI always carries the
  hostname (never the IP), certificate chains are validated against the OS
  trust store, and startup fails loudly when a TLS resolver is configured
  without a usable trust store. A failed or timed-out TLS exchange strikes
  the resolver exactly like a UDP timeout, so pool rotation is uniform.

## Framing

Framed uplink payload (after base32):

```
u8   key_id            — cryptoutil.key_id(psk): selects the PSK row
u32  seq      (BE)     — also the AEAD nonce input
bytes blob           — ciphertext || 16-byte GCM tag
```

Downlink TXT rdata has the same shape minus `key_id`.

The decrypted `blob` is one **datagram**:

```
u8   kind
u32  seq             (BE)
DATA       u16 stream_id, u32 offset, u8 flags, bytes payload
HELLO      u8 version=2, u64 ts_ms (BE), u8 flags, u16 down_hint (BE)
HELLO_ACK  u64 ts_ms (BE), u8 flags
ACK        u32 base (BE), u64 mask (BE)
OPEN_OK / OPEN_ERR   u16 stream_id (BE), u8 reason
PING / PONG          bytes echo payload
BYE        u16 stream_id (BE)
```

Kinds: `1=DATA 2=ACK 3=HELLO 4=HELLO_ACK 5=PING 6=PONG 7=OPEN_OK 8=OPEN_ERR
9=BYE`. DATA flags: bit0 = EOF, bit1 = PADDED, bit2 = COMPRESSED. OPEN_ERR
reasons: 1 dial fail, 2 bad target, 3 unsupported, 4 egress blocked, 5 stream
limit.

## Sequence spaces

- **DATA band** (`1, 2, 3, ...`): HELLO and every DATA packet (and scanner
  MTU PINGs). The receiver keeps a window (`next_seq` + 64-bit SACK mask),
  senders retransmit on RTO, and HELLO consumes a DATA sequence number.
- **Control band** (`0x80000001, 0x80000002, ...`): ACK, PONG, OPEN results —
  fire-and-forget, never windowed. Client keepalive PINGs also ride this band
  (`sess.make_ctrl_ping`) so they can never wedge the window.
- **PONG band** (`0xB0000000 | counter`): stateless PONGs use a per-cid
  counter LRU so the same nonce is never reused for different plaintexts.
  PONG matching is by echoed payload, never by seq.
- **HELLO_ACK** rides the DATA band at the sender's next `alloc_seq` — so a
  client that resets its receive window to `hello_ack.seq + 1` stays
  consistent BOTH on fresh sessions and on re-HELLO over a surviving session.
- All sequence comparisons use RFC-1982 serial-number arithmetic; a client
  nearing the control band (seq ≥ 0x7F000000) forces a fresh re-HELLO.

## Crypto

One pre-shared key (32 bytes, `artery keygen`) and a per-session random 5-byte
`cid` derive two direction keys with keyed BLAKE2b:

```
k_up   = BLAKE2b-512(key = psk, data = "artery/v2/up"   || 0x02 || cid, 32 bytes)
k_down = BLAKE2b-512(key = psk, data = "artery/v2/down" || 0x02 || cid, 32 bytes)
```

Every datagram is sealed with AES-256-GCM:

```
nonce = dir(1B) || cid(5B) || seq(4B, BE) || 00 00     (12 bytes)
aad   = cid(5B) || seq(4B, BE)                         (9 bytes)
```

The AAD binds each ciphertext to the exact QNAME slot AND the framing
sequence, so relabeling or re-slotting a captured packet fails the tag even
before replay checks. The GCM tag makes forged/hijacked answers detectable.

**key_id** = `BLAKE2b-256(key = psk, data = "artery/v2/keyid")[0]` — derived
independently on both sides; no id configuration is needed. Servers keep a
table of configured PSKs (`psks` entries plus the legacy `psk`), select the
row by the framing key_id, and key sessions by `(key_id, domain, cid)` — two
tunnel domains and two PSKs can share a cid without colliding.

## Reliability

- Streams are byte-pipes: the sender fragments stream bytes into DATA packets
  no larger than the negotiated uplink MTU (client) / reply budget (server).
- The receiver ACKs with `base` (every DATA seq below it is received) plus a
  64-bit `mask` covering `base+1 .. base+64` (bit i ↔ base+1+i).
- RTT is sampled per-resolver from first-try packets; RTO =
  `clamp(srtt + 4·rttvar, rto_min_ms, rto_max_ms)`, doubled per
  retransmission. A third duplicate ACK fast-retransmits the base packet.
- **Congestion control**: AIMD — the window grows toward `window` per clean
  RTT from `initial_window`, and halves (floor `initial_window`) on RTO loss.
  Both ends honor their configured `window` (v1 ignored it).
- **Backpressure**: app-side reads pause while a stream's buffer exceeds
  `window × mtu × 2`, resuming at half.
- **EOF**: a DATA flag; a stream whose buffer is empty but whose EOF is
  pending emits ONE zero-payload EOF packet. Receivers set `eof_offset =
  off + payload.len()` — an out-of-order EOF packet can never strand bytes.
- **4 GiB per stream**: byte counters are 64-bit; crossing the limit completes
  the stream gracefully (documented limit).
- Idle poll backs off (2 s → 5 s → … → `idle_backoff_max_ms`) and all timers
  carry ±30% jitter — a client during a blackout does not beep on a fixed
  schedule.

## Session lifecycle

1. Client picks a random `cid`, derives keys, sends `HELLO` (DATA band,
   `ts_ms = now`, `down_hint` = max TXT payload it can parse).
2. Server validates version == 2 and freshness (`0 ≤ now − ts < 120 s`), and
   the **replay watermark**: a HELLO not newer than the live session's start
   (or the watermark LRU of GC'd sessions) is silently dropped. Accepted
   HELLOs create/refresh the session; re-HELLOs requeue unacked downlink so
   nothing is lost, then reply `HELLO_ACK`.
3. A datagram that decrypts cleanly for an UNKNOWN session is treated as an
   **implicit re-HELLO**: the session is recreated, `HELLO_ACK` is sent, and
   the DATA is processed — a client survives a server restart or GC without
   waiting for the watchdog. (DATA only: it is the only kind safely anchored
   to the watermark. Rejected traffic gets silence, not NXDOMAIN.)
4. The client opens a stream per SOCKS5/HTTP CONNECT: the first bytes are the
   compact target header (`1B atyp, addr, u16 port`). With `upstream=direct`
   the server dials the target (IPv4/IPv6/domain; domain resolution and
   connect are bounded, IP-literal targets skip DNS), answers `OPEN_OK` /
   `OPEN_ERR` (egress-filtered targets answer reason 4), and relays.
5. Either side sends `BYE` (payload = stream id) to close; idle sessions are
   GC'd after 180 s; `max_sessions` is enforced with oldest-eviction.
6. `max_qps_per_src` token-buckets each source before any crypto runs.

## Padding & compression (sender-side, receiver-transparent)

- **PADDED** (flag bit 1, config `pad_pow2`, default on): the plaintext
  (12-byte DATA header + payload) is grown with zeros to the next
  power-of-two size (32, 64, 128 … capped by the MTU), with the pad length in
  the last plaintext byte. Already-pow2 and non-fitting datagrams are skipped.
  Query sizes collapse into pow2 buckets, blunting size fingerprinting.
- **COMPRESSED** (flag bit 2, config `compress`, default off): payloads ≥ 48 B
  are raw-deflate'd when it actually saves bytes. Receivers inflate before
  reassembly. Compression runs before padding (the padded size stays pow2).

## Scanner probes

`artery scan` uses the same protocol with three probes:

1. **plain** — a TXT query for a random name; the NS answers NXDOMAIN. The
   scanner records the rcode (any valid reply = reachable).
2. **e2e** — an encrypted probe HELLO (flags bit 0): the server replies
   `HELLO_ACK` **echoing the client's `ts_ms`** and creating no session. The
   scanner verifies AEAD-open + the exact timestamp echo — a captured reply
   replay cannot satisfy it (freshness without trusting any clock).
3. **mtu** — stateless PINGs with binary-searched payloads (24 → budget); the
   largest echoed size is the per-query budget (`max_ping` / `max_query` in
   the scan output — `query_payload` must stay at or below it).

## Interop test vectors

These byte-exact vectors freeze protocol v2 so an independent implementation
can verify its framing and crypto offline — no server, no network. They are
asserted in `src/wirevectors.blood` ("v2 interop vectors" tests).

Fixed inputs:

- **psk** = 32 bytes of `0xAB`
  (`abababababababababababababababababababababababababababababababab`)
- **cid** = `0102030405`
- HELLO **ts_ms** = `1700000000000` (probe flag, `down_hint` = 1232)

| # | Value | Hex / text |
|---|-------|------------|
| 1 | `key_id(psk)` | `13` |
| 2 | `nonce(DIR_UP, cid, seq = 1)` | `010102030405000000010000` |
| 3 | `seal_up` of `encode(make_hello(seq = 1, ts_ms, HELLO_FLAG_PROBE, 1232))` at seq 1 | `c05645ffdb943ba3a7518c57f31b0afef13e7b6d9cba6c1664ef684d54f94ed41f` |
| 4 | `seal_up` of `encode(make_ack(seq = 0x80000001, base = 5, mask = 0x0F))` at seq `0x80000001` | `b04878dac91ba4fa24b052f416067d8e54ff106ef3c8cea05543ef7eaff3e04254` |
| 5 | base32 (lowercase RFC 4648) of the framed uplink `key_id ‖ seq(4 BE) ‖ blob` carrying vector 3 | `cmaaaaabyblel763sq52hj2rrrl7ggyk73yt463nts5gyfte55ue2vhzj3kb6` |
| 6 | `seal_up` of `encode(sess.make_bye(seq = 0x80000002, stream = 4242))` at seq `0x80000002` — plaintext `09 ‖ 80000002 ‖ 1092` (the stream id rides in the payload; decode zeroes the stream field for non-DATA kinds) | `38946a28385af0aa88bdcc9bbf3db8bf18e3dd6eea32e7` |
| 7 | `seal_down` of `encode(wire.make_open_result(KIND_OPEN_ERR, stream = 3, REASON_EGRESS_BLOCKED))` at the one-shot downlink seq `0` — plaintext `08 ‖ 00000000 ‖ 0003 ‖ 04` | `5aa557620aa147c929ef1d681f7ef37920a9f970ac0e2dbf` |
| 8 | `seal_down` of the stateless PONG reply — `encode` of `{kind = KIND_PONG, seq = 0xC0000001, offset = 16, payload = 09×16}` (pong counter band `0xC0000000`; offset is not on the wire for non-DATA kinds) — plaintext `06 ‖ C0000001 ‖ 09×16` | `4857b849fcddc41f7c90a536fb022454baedd45fef2c2b9bddda7265ec7c0de5be62e81540` |
| 9 | `seal_up` of the padded DATA query — `sess.maybe_pad({KIND_DATA, seq = 2, stream = 7, payload = "hi"}, 1100)`: 32-byte plaintext `01 ‖ 00000002 ‖ 0007 ‖ 00000000 ‖ 02 ‖ 6869 ‖ 00×17 ‖ 11` (flags carry DATA_FLAG_PADDED; last payload byte = pad length 17) | `371efd055e63240f149f09de0820c7617469e88c600c144dd04d146b8e9780bb8971c23ea8db0a29f53263133ad06ea1` |
| 9b | base32 of the framed uplink `key_id ‖ seq(4 BE = 2) ‖ blob` carrying vector 9 | `cmaaaaacg4pp2bk6mmsa6fe7bhpaqighmf2gt2emmagbitoqjukgxduxqc5ys4och2unwcrj6uzggez22bxkc` |

Checklist for a new implementation:

1. `key_id` = BLAKE2b-256(key = psk, data = `"artery/v2/keyid"`)[0] → `0x13`.
2. Uplink nonce = `01 ‖ 0102030405 ‖ 00000001 ‖ 0000` (vector 2); seal the
   17-byte hello plaintext (vector 3) with AES-256-GCM under
   `k_up = BLAKE2b-512(key = psk, data = "artery/v2/up" ‖ 02 ‖ cid)[..32]`,
   AAD = `010203040500000001`. You must produce exactly vector 3's
   ciphertext+tag, and opening it must return the plaintext
   `02 ‖ 000001a4d5bf0700 ‖ 01 ‖ 04d0` (version, ts, flags, down_hint).
3. Sealing/opening vector 4 exercises the control band: nonce
   `01 ‖ cid ‖ 80000001 ‖ 0000`, plaintext
   `02 ‖ 80000001 ‖ 00000005 ‖ 000000000000000f` (kind, seq, base, mask).
   Opening under a different seq must fail the tag (AAD binding).
4. Vector 5 is `base32(13 ‖ 00000001 ‖ <vector-3 bytes>)`.
5. Vectors 6–8 freeze the remaining control-plane frames: BYE (uplink
   control band, stream in payload), the OPEN_ERR one-shot downlink (seq 0,
   `02 ‖ cid ‖ 00000000 ‖ 0000` nonce) and the stateless PONG (downlink
   pong counter band `0xC0000000`, `02 ‖ cid ‖ C0000001 ‖ 0000`). Each must
   open under its exact seq only and fail the tag elsewhere.
6. Vectors 9/9b freeze the padded-query shape: maybe_pad grows a 14-byte
   datagram to the 32-byte minimum plaintext, sets DATA_FLAG_PADDED and
   appends the pad-length byte; the framed base32 is what actually rides in
   the QNAME.

How to regenerate: delete the expected-value asserts (or point them at a
sentinel) in `src/wirevectors.blood`, then run
`blood test --engine vm -k "v2 interop" -k GENERATOR` — the crypto runs in the
VM, so the vectors can be recomputed without a native toolchain. The vectors
were generated from this implementation on Blood 0.0.30 (std.crypto) and are
part of the v2 contract: any change here is a protocol change.
