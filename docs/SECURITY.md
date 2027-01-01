# Security notes (v2)

## What artery protects

- **Availability**, not anonymity. Artery keeps a transport alive when the
  censor kills everything else. It does not hide *that* you are using it from
  a local observer, and it does not protect you from the VPS operator (you).
- **Payload confidentiality & integrity**: AES-256-GCM with keys derived from
  a 32-byte PSK and a fresh per-session 5-byte cid. The nonce is
  `dir || cid || seq`; the AAD binds `cid || seq`, so captured ciphertexts
  cannot be re-slotted, and the KDF binds the protocol version (`artery/v2`)
  so downgrade to v1 is impossible by construction.
- **Replay bounds**: HELLO freshness (±120 s, server clock), a replay
  watermark rejecting any HELLO/first-DATA not newer than what a (key_id,
  cid) pair has already achieved, and per-session sequence monotonicity. A
  captured HELLO is worthless after one newer HELLO or the 120 s window.
- **Session isolation**: sessions are keyed by `(key_id, tunnel domain, cid)`;
  multi-user servers isolate users, and PSK rotation is additive.

## What artery does NOT protect

- **Traffic analysis.** Query sizes, timing, and the number of queries are
  visible to the resolver and anyone on-path. `pad_pow2` (default on) folds
  sizes into power-of-two buckets; idle backoff and jitter soften timing —
  both shrink but do not eliminate this surface.
- **Active probing of your NS.** The endpoint answers NXDOMAIN like a quiet
  authoritative server and silently drops invalid tunnel traffic, but a
  censor that suspects your domain can still confirm reachability by any
  means. Rotating the delegated subdomain is the practical mitigation.
- **The client machine.** Artery is a local SOCKS5/HTTP proxy. A non-loopback
  listener without `socks_user`/`socks_pass` is an open proxy for your LAN —
  the client warns loudly at startup in that configuration.
- **Server compromise.** The PSK (or `psks` table) on the server decrypts all
  sessions; protect the server like the key it holds.

## Known gaps (honest)

- The crypto is `std.crypto` (AES-256-GCM, BLAKE2b) and the implementation is
  **unaudited**, like pre-1.0 Blood itself. Treat it as access technology,
  not a privacy boundary.
- The scanner's plain probe and the server's NXDOMAIN behavior are ordinary
  DNS — good for blending in, no cryptographic cover for the *existence* of
  the tunnel.
- `scripts/install-server.sh` and the Dockerfile fetch binaries over HTTPS
  without a signature check beyond SHA256SUMS; pin a release hash if your
  threat model includes hostile middleboxes.
- The `update` command only *reports* newer releases; it never downloads or
  executes anything (a censorware tool must not have a silent self-updater).

- The DoH/DoT transports (A4) terminate TLS with the `tls.awslc` backend:
  AWS-LC itself is an audited library, but this Blood binding is early and
  **unaudited**, and the ClientHello it emits is a normal *library*
  fingerprint — not browser-like (no uTLS mimicry exists in Blood's TLS), so
  resolvers reached this way are distinguishable by TLS fingerprinting, and
  SNI (and any DoH URL path) remains visible plaintext to any on-path
  observer. ECH is not available. See docs/DOH.md for the full threat-model
  discussion.

- The C2 SNI knobs (docs/HYBRID-TRANSPORTS §2) trade one visibility for
  another, and each states its risk: `tls_sni_override` replaces the
  plaintext SNI with a decoy of your choosing — the on-path observer then
  sees the DECOY domain instead of the resolver's, but you have chosen to
  appear as that domain (a censor that blocks or actively probes it takes the
  transport down with it), and certificate verification still runs against
  the override name, so it only pairs with servers whose cert covers it.
  `tls_insecure` does NOT exist functionally: the current `tls.awslc` binding
  always enforces web-PKI verification, so the key is refused loudly at
  startup — a future verify bypass, when upstream ships one, must repeat the
  §2.1 warning (it trades availability for a MITM-shaped risk, though the
  tunnel payload stays PSK-AEAD protected regardless). No `tls_pin` yet: the
  TLS API does not expose the peer certificate, so a fingerprint pin cannot
  be enforced (an empty roots store is a hard failure, never a skip).

## Reporting

See SECURITY contact in the repository README / issue tracker. Please include
the artery version (`artery version`) and, for protocol issues, a packet
capture *without* your PSK.
