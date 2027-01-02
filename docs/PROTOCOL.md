# Artery wire protocol v3

The on-the-wire format, for independent implementations and for reading the code.
Implemented in `src/frame.blood` (what travels in DNS), `src/wire.blood` (datagrams),
`src/cryptoutil.blood` (keys, AEAD), `src/sess.blood` (reliability),
`src/server_session.blood` and `src/client_session.blood` (the two ends).

**Versions do not mix.** The version byte is part of the key derivation, so a v2
client and a v3 server cannot even read each other's packets. Update both ends.

What changed from v2:

- Query names carry one run of base32 (no separate session label), nothing in front of
  the ciphertext is recognisable any more, and a poll fits one label.
- The plaintext no longer repeats the sequence number (4 bytes saved per packet).
- A session exists only because of a HELLO. Anything else for an unknown session is
  answered with RESET, and the client starts a new session at once.
- Retransmissions repeat the sealed bytes exactly, under a different query name.
- ACKs can pause single streams (flow control).
- The server answers a query at once if it has anything to say, otherwise it holds the
  query for a moment (long polling), and it repeats its answer when a resolver repeats
  the question.

## In DNS

Tunnel datagrams travel in ordinary DNS messages from the client to recursive resolvers,
which pass them on to the authoritative server of the tunnel domain.

**Uplink** (client → server): a `TXT` query, class `IN`, with an EDNS0 OPT record and a
random id. Its name is

```
bytes = (cid(5) | key_id(1) | seq(4, BE))  XOR  tag[0..10]
        | ciphertext | tag(16)
name  = base32(bytes), lowercase RFC 4648 without padding, in labels of 63 characters,
        followed by the tunnel domain
```

Base32 decoding ignores case: resolvers randomise it (DNS 0x20). At most 253 bytes of the
255 a name may have are used, so the largest plaintext is
`floor(chars * 5 / 8) - 26`, where `chars` is the largest number with
`chars + ceil(chars / 63) <= 253 - len(domain in wire format)`. That is 120 bytes for
`t.example.com`.

**A repeated datagram** keeps its bytes (same nonce, so it must) but gets another name: a
first label of one character, the base32 digit of `n - 1` for the n-th repeat (n = 1..32),
and the other labels rotated left by `n`. A resolver that is still busy with the first
query would otherwise answer the second one from it. Names reach 255 bytes this way.

**Downlink** (server → client): the TXT record holds

```
(seq(4, BE) XOR tag[0..4]) | ciphertext | tag(16)
```

as raw bytes, split into strings of up to 255. Every query gets exactly one answer with
exactly one datagram: a resolver forwards the first answer and drops the rest. The client
must try every TXT record it gets; some resolvers add their own.

The XOR with the tag is not encryption. It removes the constant prefix and the counter
that would otherwise mark every packet of a session.

An ACK without paused streams comes to 39 bytes, exactly one label of 63 characters. That
matters with resolvers that minimise names (RFC 9156): BIND, for one, asks for the last
label on its own first if there is more than one, which costs another round trip.

### The server as a name server

Recursive resolvers check a reply before they pass it on. `src/dnsauth.blood`
implements what they check; `tests/e2e/real-resolver.sh` proves it against
Unbound and BIND.

- The question section repeats the query's question byte for byte, letter case
  included. The answer's owner name is a compression pointer to it.
- `AA` is set, `RA` is clear, `RD` and the opcode are copied. A query with an
  OPT record gets a reply with one.
- The whole reply fits `min(edns_size, the query's advertised UDP size)`, or 512
  bytes for a query without EDNS0, or 65535 over TCP. New DATA is cut to fit. A
  datagram that has to be repeated and does not fit waits for a query with more
  room; after six misfits the reply is empty with `TC` set and the resolver
  repeats the query over TCP.
- Queries for the tunnel domain itself: `NS` (when `ns_host` is configured) and
  `SOA` are answered, everything else is NOERROR without data. NXDOMAIN at the
  apex would tell a resolver that no name below it exists either (RFC 8020).
- Names below the tunnel domain that are not a valid datagram: NXDOMAIN with the
  SOA. This is also what QNAME-minimising resolvers see for their shortened
  question, after which they ask for the full name.
- Names outside the tunnel domain: REFUSED.
- **The same question again** within 3 seconds gets the same answer, bit for bit. A
  resolver asks again when our answer got lost or took too long; a fresh answer would
  leave a hole where the lost one was.
- **Holding.** A UDP query that finds nothing to say waits up to `hold` for something. The
  next query of the session, new data, or the deadline ends the wait. `hold` starts at
  200 ms and moves between 20 and 500 ms: shorter when a resolver repeats its question
  meanwhile, slowly longer while none does.

### Resolvers

Entries: `udp://ip:port` or bare `ip[:port]`, `tcp://ip:port` (RFC 7766 framing),
`tls://host[:port]` (DoT, RFC 7858, default port 853) and `https://host[:port][/path]`
(DoH, RFC 8484, default `/dns-query`; `POST` with `application/dns-message` over
HTTP/1.1). A UDP resolver that stays silent is tried over TCP, and the client remembers
what works. TCP, DoT and DoH connections stay open and are reused. TLS certificates are
checked against the system's trust store; without one the client refuses to start.

## Datagrams

```
u8   kind
DATA       u16 stream, u32 offset, u8 flags, payload
ACK        u32 base, u64 mask, then u16 per paused stream
HELLO      u8 version = 3, u64 ts_ms, u8 flags (bit 0 = PROBE), u16 down_hint
HELLO_ACK  u64 ts_ms, u8 flags (bit 0 = CLOCK), with CLOCK also u64 server_ms
PING/PONG  echo payload
OPEN_ERR   u16 stream, u8 reason
BYE        u16 stream
RESET      (empty)
```

All numbers are big-endian. Kinds: `1 DATA, 2 ACK, 3 HELLO, 4 HELLO_ACK, 5 PING, 6 PONG,
7 (reserved, was OPEN_OK), 8 OPEN_ERR, 9 BYE, 10 RESET`. DATA flags: bit 0 EOF, bit 1
PADDED, bit 2 COMPRESSED. Reasons: 1 dial failed, 2 bad target, 3 unsupported, 4 egress
blocked, 5 too many streams.

## Keys

One pre-shared key (32 bytes, `artery keygen`) and the random 5-byte session id `cid`:

```
k_up   = BLAKE2b(key = psk, data = "artery/v3/up"   | 0x03 | cid, 32 bytes)
k_down = BLAKE2b(key = psk, data = "artery/v3/down" | 0x03 | cid, 32 bytes)
key_id = BLAKE2b(key = psk, data = "artery/v3/keyid", 32 bytes)[0]
```

Every datagram is sealed with AES-256-GCM:

```
nonce = dir(1) | cid(5) | seq(4, BE) | 00 00        dir: 1 up, 2 down
aad   = cid(5) | seq(4, BE)
```

`key_id` lets a server with several PSKs pick the right one; if two share it, the server
tries each. Sessions are keyed by `(key_id, domain, cid)`.

**A (key, nonce) pair is never used for two different plaintexts.** The keys depend only
on the PSK and the `cid`, so each side must never reuse a sequence number with a `cid`:

- The client draws a new random `cid` for every session.
- The server may forget a session (restart, idle, evicted) and meet the same `cid` again.
  It therefore starts both of its bands at a point derived from the wall clock in
  milliseconds, and the counter for answers without a session likewise.
- A retransmission seals the very same bytes.

## Sequence numbers

| Band | Used for |
|---|---|
| `1 .. 0x7EFFFFFF` | DATA, the opening HELLO, HELLO_ACK. Acknowledged and repeated |
| `0x80000000 ..` | ACK, PING, BYE, OPEN_ERR, a HELLO on a live session. Sent once, never windowed |
| `0xB0000000 ..` | everything the server says without a session: PONG, RESET, HELLO_ACK with CLOCK |

Comparisons use serial number arithmetic (RFC 1982). A side that runs out of numbers ends
the session; the client opens another one.

## Opening a session

1. The client sends HELLO in the DATA band, to several resolvers at once, with a new
   timestamp every time (so no cache can answer it), 1, 2, then every 3 seconds.
2. The server checks the version and that `ts_ms` is within 120 seconds of its own clock.
   Otherwise, and for every HELLO with PROBE, it creates nothing and answers HELLO_ACK
   with CLOCK: the echoed `ts_ms` and its own time. A client whose clock is wrong corrects
   for it and tries again; the scanner uses the same answer as proof that the path works.
3. A HELLO for a session that is gone, not newer than the last one seen for that `cid`, is
   a replay or very late: RESET.
4. Otherwise the session is created, or found, and answered with HELLO_ACK. Its `ts_ms` is
   the session's creation time and identifies it: the client that sees another value later
   knows that the server lost its session. All HELLOs of a session get the same answer.
5. HELLO_ACK takes the first slot of the server's DATA band; the client's receive window
   starts after it.

Any other datagram for an unknown session is answered with RESET. The client then opens a
new session and moves the streams into it of which nothing has been acknowledged; the
others are closed.

Idle sessions are dropped after 10 minutes, and the least recently used one goes when
`max_sessions` is reached.

## Reliability

- The receiver stores a DATA packet in its stream the moment it arrives, in order or not,
  and only then acknowledges it. `base` is the first slot it has not seen, bit `i` of
  `mask` stands for slot `base + 1 + i`. A lost packet delays only its own stream.
- The sender keeps at most `window` packets in flight (64 at most) and never gets more
  than 64 slots ahead of the oldest unacknowledged one.
- A packet is lost when one that was sent clearly later (a quarter of the round trip, or
  twice its variation) has arrived, or when the timeout
  `clamp(srtt + 4 * rttvar, rto_min_ms, rto_max_ms)` is over; the timeout doubles per try
  up to `rto_max_ms`.
- Congestion window: slow start from `initial_window` to `window`. Once per round trip
  with loss it shrinks, to 7/8 while less than 30 % is lost and to a half beyond.
- EOF is a flag on the packet that empties the stream, or on an empty one. It has a stream
  offset like any other byte position, so it can arrive in any order.
- Stream ids are used once per session; both ends remember the finished ones and ignore
  whatever still arrives for them. A stream carries at most 4 GB per direction.
- **Flow control.** When more than a certain amount waits for a stream's reader, its id is
  listed in every ACK until the reader has caught up. The peer sends nothing for listed
  streams. Each ACK carries the whole list, so the newest one (by sequence number) counts
  and losing one does no harm.

What one query brings back, in this order: an ACK that is due (two packets, or one for
40 ms), a control datagram, a lost packet, new stream data (streams take turns), an ACK.

## Streams

The client opens a stream per SOCKS5 or HTTP connection by sending on it. The first bytes
name the target: `u8 atyp`, the address (`1`: 4 bytes, `3`: length and name, `4`: 16 bytes),
`u16 port`. With `upstream = "direct"` the server resolves the name, checks the address
(`allow_targets`, `blocked_targets`, private addresses only with `allow_private_targets`) and
connects, trying the addresses in turn. Bytes that arrive meanwhile wait.

If that fails the client gets OPEN_ERR with the reason, and EOF on the stream, which
unlike OPEN_ERR is repeated until it arrives. EOF from the server means that the target has
closed. EOF from the client is passed on as a half-close once everything before it is out.
BYE ends a stream in both directions; the client sends it when an app goes away. It is not
acknowledged, so it is sent three times, and again if data still comes in for the stream.

## Padding and compression

- **PADDED** (`pad_pow2`, on by default): the plaintext (8-byte header and payload) grows
  with zeros to the next power of two, 32 at least, if that fits. The last byte is the
  number of zeros before it.
- **COMPRESSED** (`compress`, off by default): payloads from 48 bytes on are deflated when
  that saves anything. Compression comes before padding.

Both happen once, when the packet is made, never on a retransmission.

## Scanner probes

1. A random name below the domain. Any valid answer shows that the resolver answers.
2. HELLO with PROBE. HELLO_ACK with CLOCK must decrypt and echo the exact timestamp; a
   recorded answer cannot.
3. PINGs of growing size, answered without a session. The largest one that comes back is
   the plaintext this path carries per query.

## Test vectors

Computed by `tests/vectors/v3.py`, a second implementation in Python that shares no code
with this one, and asserted in `src/wirevectors.blood`. PSK = 32 bytes of `0xAB`, `cid` =
`0102030405`, domain `t.example.com`, hence `key_id` = `8a`. The first line
of each pair is the plaintext, the second what travels in DNS.

| Datagram | seq | Content | Bytes |
|---|---|---|---|
| HELLO | `1` | version 3, ts_ms 1700000000000, PROBE, down_hint 1232 | `03030000018bcfe568000104d0` |
|  |  | name / TXT | `dluqtfrwobmj3ewno67zscjv2figyryzey5pmg7lbkjdh6sytwjmypnlhmrio7q.t.example.com` |
| ACK | `0x80000001` | base 5, mask 0x0F | `0200000005000000000000000f` |
|  |  | name / TXT | `hrpfg54hh3z4pecgayaeawjjwwcw4tm5abrdupk4kbzyfndty6ieo225otc7wmi.t.example.com` |
| ACK | `0x80000002` | the same, streams 7 and 500 paused | `0200000005000000000000000f000701f4` |
|  |  | name / TXT | `cla5nl5msazc42rolr74dteoykbhl2yycaarn5nwtegrhq6vvourvmroniwe7er.22lfgw.t.example.com` |
| BYE | `0x80000003` | stream 4242 | `091092` |
|  |  | name / TXT | `6na6tsakrgcmy6l3ugk4b4sd5lga6ayezr4xq4allm4fp6a.t.example.com` |
| DATA | `2` | stream 7, offset 0, "hi" padded to 32 bytes | `0100070000000002686900000000000000000000000000000000000000000015` |
|  |  | name / TXT | `kb743rcycr5ehj6rfxsjs3rd3uyrnpravknyv46fhealvljxrhdtqmnbbqachyv.6yxhfc7ooyboz46sdu7j6zpi2p2gik.t.example.com` |
| HELLO_ACK | `41` | created at 1700000000123 | `040000018bcfe5687b00` |
|  |  | name / TXT | `30f301da33d998ecf1518acdbd4630f301f3fd1fa5d194436929433d0053` |
| OPEN_ERR | `0x80000001` | stream 3, reason 4 | `08000304` |
|  |  | name / TXT | `a8cc263a1f3e9e8b28cc263b9acd5a1258264064c538600e` |
| PONG | `0xB0000001` | 16 bytes of 0x09 | `0609090909090909090909090909090909` |
|  |  | name / TXT | `2df76481536c7ee30886e7d0e7510b0160ace2b1e59df76480da6d760ba70730710552108f` |
| HELLO_ACK + CLOCK | `0xB0000002` | echo 1700000000000, server time 1700000000123 | `040000018bcfe56800010000018bcfe5687b` |
|  |  | name / TXT | `ae9ce83f20a096ee38ec2ff0e59cc4eb7e8316b5bc301e9ce83d192353b94b5efb45e74ee9f0` |
| RESET | `0xB0000003` |  | `0a` |
|  |  | name / TXT | `2bac46cd349bac46cee30a6aa18321c4df52286e2d` |
