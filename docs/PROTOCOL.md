# Artery wire protocol v1

This document specifies the on-the-wire format so independent implementations
can interoperate. Everything here is implemented in `src/wire.blood`,
`src/cryptoutil.blood` and `src/sess.blood`.

## Transport

Tunnel datagrams ride in standard DNS messages over UDP (port 53 through
recursive resolvers to the authoritative NS):

- **Uplink** (client → server): a TXT query. The QNAME is
  `<cid-label>.<payload-labels...>.<tunnel-domain>` where
  - `cid-label` = base32 of a 5-byte session id (8 chars, lowercase RFC 4648),
  - `payload-labels` = base32 of the framed payload, split at 63 chars,
  - QNAME wire budget: 253 bytes (client shrinks `query_payload` to fit).
  The question type is TXT, class IN, with an EDNS0 OPT record (1232).
- **Downlink** (server → client): the TXT answer rdata carries raw bytes
  (no base32 — the reply path keeps its full 8 bits per byte): a 4-byte
  big-endian sequence prefix followed by the ciphertext.

Non-tunnel queries and undecryptable payloads get a plain NXDOMAIN response,
so the endpoint looks like a normal authoritative name server.

## Framing

Framed uplink payload (inside the QNAME, after base32):

```
u32  seq      (BE)   — also the AEAD nonce input
bytes blob           — ciphertext || 16-byte GCM tag
```

Downlink TXT rdata has exactly the same shape.

The decrypted `blob` is one **datagram**:

```
u8   kind
u32  seq             (BE)
DATA       u16 stream_id, u32 offset, u8 flags, bytes payload
HELLO      u8 version=1, u64 ts_ms (BE), u8 flags, u16 down_hint (BE)
HELLO_ACK  u64 ts_ms (BE), u8 flags
ACK        u32 base (BE), u64 mask (BE)
OPEN_OK / OPEN_ERR   u16 stream_id (BE), u8 reason
PING / PONG          bytes echo payload
BYE        (empty)
```

Kinds: `1=DATA 2=ACK 3=HELLO 4=HELLO_ACK 5=PING 6=PONG 7=OPEN_OK 8=OPEN_ERR 9=BYE`.
DATA flag bit 0 = EOF (end of that stream's uplink direction).

## Sequence spaces

Two independent 32-bit numbering spaces per direction:

- **DATA space** (`1, 2, 3, ...`): HELLO and every DATA/PING packet. The
  receiver keeps a window (`next_seq` + 64-bit SACK mask) over these, and the
  sender retransmits them on RTO. HELLO consumes a DATA sequence number;
  the peer's receive window starts at `hello_seq + 1`.
- **Control space** (`0x80000001, 0x80000002, ...`): ACK, PONG, OPEN results —
  fire-and-forget datagrams that never enter the window. The high bit keeps
  control nonces from ever colliding with DATA nonces.

HELLO_ACK always carries sequence `0`; the client starts its receive window at
`0 + 1`.

## Crypto

One pre-shared key (32 bytes, `artery keygen`) and a per-session random 5-byte
`cid` derive two direction keys with keyed BLAKE2b:

```
k_up   = BLAKE2b-512(key = psk, data = "artery/v1/up"   || cid, 32 bytes)
k_down = BLAKE2b-512(key = psk, data = "artery/v1/down" || cid, 32 bytes)
```

Every datagram is sealed with AES-256-GCM:

```
nonce = dir(1B) || cid(5B) || seq(4B, BE) || 00 00     (12 bytes)
aad   = cid                                            (binds ciphertext to QNAME)
```

The client encrypts uplink with `k_up`/`DIR_UP=1`, the server answers with
`k_down`/`DIR_DOWN=2`. Because the nonce is `(dir, cid, seq)` and each
direction's sequence spaces never repeat under one key, no nonce is ever
reused. The GCM tag is what makes forged/hijacked answers detectable.

HELLO freshness: the server checks `0 <= now_ms - ts_ms < 120_000` and drops
re-handshakes whose timestamp is not newer than the session's current start
time. Clients re-HELLO automatically when they see a non-NOERROR rcode or
total silence past the watchdog limit.

## Reliability

- Streams are byte-pipes: the sender fragments stream bytes into DATA packets
  no larger than the negotiated uplink MTU (client) / `down_payload` (server).
- The receiver ACKs with `base` (every DATA seq below it is received) plus a
  64-bit `mask` for seqs `base+1 .. base+64`; packets are reassembled per
  stream by offset and delivered contiguously.
- RTT is sampled from first-try packets under `ack_base`; RTO =
  `clamp(srtt + 4·rttvar, 100, 3000) ms`, doubled per retransmission attempt
  (capped at ×16), floor 300 ms before the first sample.
- An in-flight window (default 32) bounds outstanding packets — this, not an
  explicit pacer, is what respects resolver rate limits.
- EOF is a DATA flag; a stream closes once both directions have drained.

## Session lifecycle

1. Client picks random `cid`, derives keys, sends `HELLO` (seq in DATA space,
   `ts_ms = now`, `down_hint` = max TXT payload it can parse).
2. Server verifies freshness, creates/refreshes the session, replies
   `HELLO_ACK` (`ts_ms` = server clock) — the client's proof that the *real*
   server answered through *this* resolver.
3. The client opens a stream per SOCKS5 CONNECT: the first bytes of the stream
   are a compact target header (`1B atyp, addr, u16 port` — domain/IPv4/IPv6),
   followed by raw app bytes. With `upstream=direct` the server dials that
   target (resolving domains remotely) and answers `OPEN_OK`/`OPEN_ERR`.
4. Either side may send `BYE` for a stream; idle sessions are garbage-collected
   after 180 s, and the server caps concurrent sessions (oldest evicted).

## Scanner probes

`artery scan` uses the same protocol with two special behaviors:

- `HELLO` with flags bit 0 set is a **probe**: the server replies `HELLO_ACK`
  but creates no session. The scanner verifies the AEAD-open + freshness of
  the reply — end-to-end proof that this resolver reaches your server.
- `PING` is answered **statelessly** (echo PONG) even without a session, which
  is how the scanner measures the per-resolver uplink MTU (60 → 105 → 150 …
  byte payloads until the echo stops).
