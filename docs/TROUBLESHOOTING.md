# Troubleshooting

Symptom → cause → fix. Run `artery check` first — it tells you which layer
breaks.

## Nothing gets `tunnel=yes` in the scan

1. **DNS delegation broken.** `dig +short NS t.yourdomain.com` must return
   your NS; `dig +short A ns.yourdomain.com` must return the VPS IP. Also
   test with a public resolver: `dig @1.1.1.1 t.yourdomain.com NS`.
2. **Server not reachable on UDP/53.** `dig @<VPS-IP> t.yourdomain.com TXT`
   must answer NXDOMAIN. If not: firewall/security-group, or `systemd-resolved`
   holding port 53 (see FAQ).
3. **PSK mismatch / domain typo.** The same base64 PSK on both sides; the
   domain in configs must be exactly the delegated one (lowercase).
4. **Server running an old binary.** v1 and v2 can never interoperate (the
   protocol version is bound into the key derivation). Both ends must be v2.

## Works locally, dies after a few minutes

- **Idle session GC (3 min).** The client sends keepalives; if you are behind
  a NAT that drops UDP mappings, raise nothing — the client re-HELLOs
  automatically, but if the *upstream app* idles, closing/reopening the app's
  connection is expected behavior.
- **Server restarted while the client stayed up.** v2 recovers by itself
  (implicit re-HELLO). If you see endless silence: check the server log, then
  restart the client.

## Connects but throughput collapses after seconds

- **`query_payload` above the domain budget.** v1 trimmed payloads silently;
  v2 refuses to start. If you edited configs by hand, re-run `artery scan`
  and set `query_payload` ≤ smallest `max_query`.
- **Resolver rate limits.** Lower `window` (16), raise `poll_ms`, try
  `mode: roundrobin` or `aggregate`, and add more resolvers.
- **UDP path throttled.** Add a `tcp://` resolver or enable server
  `listen_tcp` — the client falls back automatically after 4 silent rounds.

## Client says "query_payload exceeds the N-byte budget"

The domain is too long for the payload you asked. Fix: smaller
`query_payload`, or a shorter tunnel subdomain (`t.`). The message prints the
exact maximum for your domain — that number is authoritative (it accounts for
base32 expansion, label splits, key_id/seq/tag framing and the 253-byte QNAME
limit).

## Website X breaks through the tunnel

Some sites block datacenter IPs. That is the exit VPS's reputation, not the
tunnel. Change the VPS or front the exit with something the site accepts.

## `tunnel_ok` everywhere but browsing fails

- **Proxy not actually used.** `curl --socks5-hostname 127.0.0.1:1080 …` is
  the ground truth; browsers often keep direct connections for local domains.
- **SOCKS captured by another VPN** (VPN-in-VPN): make sure only artery owns
  the proxy settings.

## Scan: plain probe ok but e2e fails on the same resolver

That resolver answers DNS but does not forward your delegation (whitelist /
interception signature). Drop it from the list — or leave it in with
`scan_interval_ms` set and let the client demote it automatically.

## Server log floods with foreign_seen

Random internet scanners hitting your NS — normal. `max_qps_per_src` bounds
the noise; NXDOMAIN blending is intentional.

## Split tunneling: a site that should go direct still uses the tunnel

Rules live in `rules_file` (see `examples/rules.json`). Decision order:
first matching rule wins, otherwise the file's `default` action (default:
`tunnel`). Kinds: `domain-suffix` (label-boundary match, like the server's
egress filter), `domain` (exact host), `ip-cidr` (`a.b.c.d/nn`, `x::y/nn`).

- **ip-cidr rules never match domain CONNECTs.** The client refuses to
  resolve names through the (possibly poisoned) local resolver just to make
  a routing decision, so CIDR rules only apply to IP-literal targets.
  Browsers send names — write domain rules for those.
- **Direct dials use the system resolver and are blocking** for the connect
  RTT (same documented limitation as the server's upstream dials). If a
  censor poisons the name locally, keep it on the default (tunnel) action.
- **A broken rules file never black-holes traffic**: unreadable or invalid
  JSON means everything tunnels; individual rules with unknown kinds or
  actions are dropped (the startup log prints how many rules loaded).

## The local DNS forwarder (dns_listen) answers nothing

`dns_listen` binds a plain UDP DNS socket (e.g. `127.0.0.1:5353`) that
forwards every query through the tunnel to `dns_forward` over TCP/53.

- Point resolv.conf / the OS stub at it: `dig @127.0.0.1 -p 5353 example.com`.
- Queries unanswered after 5 s are dropped and their tunnel stream closed —
  during a blackout that means the tunnel itself is down; check the SOCKS
  path first.
- One query = one tunnel stream + one upstream TCP dial on the server, so
  the forwarder caps in-flight queries (burst beyond that is dropped; stub
  resolvers retry). High-volume resolvers should keep using the SOCKS path.
- `dns_forward` must parse as `host:port` (default `1.1.1.1:53`); a bad
  value disables the forwarder loudly at startup instead of guessing.
