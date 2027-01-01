# The Iranian resolver bank (`blackout` / `whitelist` presets)

A community-maintained bank of **754 recursive DNS resolvers** — mostly
Iranian ISP recursors that keep answering (forwarding) during blackouts,
plus a handful of foreign public fallbacks — embedded into the binary and
shipped as `examples/resolvers-ir.txt`. Provenance: project-owner-provided
list, in the same spirit as thefeed's resolver bank and
[net2share/ir-resolvers](https://github.com/net2share/ir-resolvers).

## Using it

```sh
# one command, no config file: fills resolvers from the embedded bank
artery client --preset blackout --domain t.yourdomain.com --psk <PSK>

# or as a plain text file (same data, editable)
artery client --domain t.yourdomain.com --psk <PSK> \
  --resolver-file examples/resolvers-ir.txt
```

| Preset | Resolvers | Mode | Tuned for |
|---|---|---|---|
| `blackout` | full bank (when user gave none) | `roundrobin` | rotation spreads probes/rate-limits across hundreds of entries while the balancer learns RTTs |
| `whitelist` | full bank (when user gave none) | `failover`, `query_payload 90`, 2 s timeouts | whitelisting ISPs: forwarders answer slowly and cap aggressively |
| `public` | the 5 foreign fallbacks in the bank | `mirror` (k=2) | ISP resolvers all filtered, international UDP still passes |
| `stealth` / `balanced` / `fast` | — | — | knob-only presets (unchanged) |

**Hard rules (already enforced in code):** a bank preset fills `resolvers`
only when the user configured none; an explicit `--resolvers` /
`--resolver-file` is never overridden. A dead bank entry is struck and
cooled by the pool like any other resolver — the bank can never take the
main path down.

## Scanning a bank this big

Sequential probing of 754 entries takes a while (dead ones eat the full
timeout). Use stride sampling to probe wide, cheaply:

```sh
artery scan --domain t.yourdomain.com --psk <PSK> \
  --resolver-file examples/resolvers-ir.txt --limit 40 --save ranked.json
```

`--limit N` samples evenly across the whole file (not just the head), so
every ISP in the bank gets represented. Then point the client at the
survivors: put the tunnel_ok entries from `ranked.json` into your
`resolvers` list (or re-scan them fully without `--limit`), and optionally
set `scan_interval_ms` on that *short* list for background re-checking
(keep it off for the full bank — a 754-entry background scan is heavy).

## Privacy & threat notes (honest)

- Tunnel queries through these resolvers are opaque base32 ciphertext under
  **your** delegated domain: the resolver learns "this user talks to
  `t.yourdomain.com` a lot", not what you fetch.
- The **plain scan probes** do reveal your tunnel domain to the resolver
  operators (one TXT query for a random name under your domain per
  resolver). If that matters, scan from a network/vantage you don't mind
  associating with the domain, or keep the tunnel domain boring and
  rotatable.
- A few entries are RFC1918 (10.x) carrier addresses — they only resolve
  from inside that carrier's own network and simply fail elsewhere; they
  are kept verbatim for users inside those networks.

## Keeping the bank fresh (thefeed-style, roadmap C-item)

The bank decays (ISPs renumber, resolvers get filtered). The refresh loop is
already mostly automatic — scan → `--save` → balancer strikes → round-robin
rotation. The next engineering step, adopted from thefeed's scanner: probe
CIDRs and **expand a working resolver's /24** (its neighbors usually belong
to the same ISP and usually work too), rank by latency, and fold survivors
back into the bank. Design sketch lives in `docs/ROADMAP.md` Track C.
