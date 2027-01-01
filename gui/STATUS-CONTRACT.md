# status.json — the GUI-0 status contract (v1, FROZEN)

> Owner: the **client** engine (`src/status.blood` + the wiring block in
> `src/client.blood`). Consumers: `artery hud` (`src/hud_tui.blood`), the
> future Windows tray (GUI-3) and Android wrapper (GUI-4).
> Roadmap: [ROADMAP-GUI.md](ROADMAP-GUI.md) §GUI-0. This file is the schema
> contract; the roadmap is the plan.

## The one big rule

Every GUI is a **client of the engine** through this contract. No GUI code
links the engine; a dead or frozen GUI must never take the tunnel down (the
engine runs headless and keeps writing status.json regardless).

## Who writes, who reads

- **Writer:** the artery **client** engine only, when `status_json_path` is
  set in `client.json` (or `--status-json PATH`). Default is `""` = **off** —
  with it unset the engine performs zero status writes (zero behavior change).
- **Write cadence:** `status_json_interval_ms` (default `1000`, validated to
  100..600000 when the path is set; startup fails loudly otherwise).
- **Write mechanism:** one `std.sys.Fs.write_atomic` call per tick (temp file
  + rename). A reader therefore sees either the previous or the new complete
  document — never a torn one. A failed write is a logged warning and the
  next interval retries; it never crashes the event loop.
- **Readers:** any local GUI, on its own poll interval. Consumers must
  tolerate: missing file (engine starting / status off), stale content
  (engine died — check `uptime_s`/`pid`), and additive future fields
  (unknown members are ignored, not errors).

## Schema v1 (frozen)

Top level — `version` is `1`; every field below is always present:

| Field | Type | Unit / values | Written from |
|---|---|---|---|
| `version` | u64 | `1` | constant (`artery.status.STATUS_VERSION`) |
| `est` | bool | session established? | client HELLO_ACK state |
| `mode` | str | `failover` \| `roundrobin` \| `mirror` \| `aggregate` | `mode` config |
| `domain` | str | tunnel domain | `domain` config |
| `uptime_s` | u64 | seconds since client start | wall clock with saturating subtraction — a backward NTP step freezes uptime instead of trapping (it is NOT a monotonic clock; verify wording when consuming) |
| `window` | u64 | packets | current AIMD congestion window (cwnd) |
| `rates` | object | bytes/second | newest per-second delta |
| `samples` | array | ≤ 120 entries | HUD throughput ring, **oldest first, newest last** |
| `events` | array | ≤ 8 entries | HUD event ring, **oldest first, newest last** |
| `resolvers` | array | 0..N rows | balancer health, pool order |
| `rules` | object | see below | split-tunnel summary |
| `listeners` | array | see below | bound local listeners |
| `psk_fingerprint` | str | **exactly 8 hex chars** or `""` | derived, see below |
| `pid` | u64 | OS process id | `std.os.current_pid()` |

### `rates`

`{"up_bps": u64, "down_bps": u64}` — the newest one-second byte deltas
(bytes per second). Both are `0` until the first full session second.

### `samples[]`

Up to 120 objects `{"up_bps": u64, "down_bps": u64}` — the same per-second
deltas as `rates`, one per second of history, oldest first, newest last.
Fewer than 120 entries early in a session; empty before the first second.

### `events[]`

Up to 8 objects `{"kind": str, "at_ns": u64, "age_s": u64}` — the newest
last. `kind` is an open set — today the writer emits `failover`, `rehello`,
`stream-open`, `stream-close`, `split-direct` and `dnsfwd` (NOT `est` — that
kind is reserved for a future "established" event and is not emitted by any
current writer; do not rely on it). Other known kinds:
`stream-close`, `split-direct`, `dnsfwd` (open set; consumers must render
unknown kinds generically). `at_ns` is the writer's monotonic-ish wall
timestamp; `age_s` is the writer's saturating age in seconds at snapshot
time (consumers should prefer `age_s` for display).

### `resolvers[]`

One row per configured resolver, pool order preserved:

| Field | Type | Meaning |
|---|---|---|
| `addr` | str | configured resolver entry (`ip`, `udp://…`, `tcp://…`, `tls://…`, `https://…`) |
| `rtt_ms` | u64 | measured round-trip (`0` = not yet measured) |
| `rcode` | u64 | last DNS rcode from this resolver; **`0` = NOERROR *or* not tracked by this writer** |
| `tunnel_ok` | bool | e2e probe streak healthy (`false` = probe kept failing ≥ 3 — demoted) |
| `max_query` | u64 | largest query payload the resolver accepts; **`0` = not measured at runtime** (`artery scan` is the authority) |
| `alive` | bool | pool-selectable right now (not in cooldown, not throttled) |

Honesty note (frozen with v1): the runtime writer currently always emits
`rcode = 0` and `max_query = 0` — the engine tracks bad-rcode *streaks*, not
raw rcodes, and only `artery scan` measures `max_query`. The fields exist so
scan-backed and future writers can fill them without a schema bump.

### `rules`

`{"default": "tunnel"|"direct", "count": u64}` — the split-tunnel default
action and the number of loaded rules. The ordered rule list itself is
**not** in status.json (keeps the file small); GUIs that need the list read
`rules_file` locally (as `artery hud` does).

### `listeners[]`

Objects `{"kind": "socks5"|"http"|"dns", "addr": "ip:port"}` — `socks5` is
always present; `http` / `dns` only when configured. All are loopback unless
the user explicitly bound them wider (the client warns about that on start).

### `psk_fingerprint` — the ONLY key-material-derived field

```
fingerprint = lowercase_hex( BLAKE2b( raw_psk_bytes )[0..4] )   # 8 hex chars
```

Unkeyed BLAKE2b (64-byte digest) over the **raw** (decoded, not base64) PSK
bytes; the first 4 digest bytes, lowercase-hex-encoded — exactly 8 hex chars.
It is stable per PSK, not reversible, and deliberately too short to be a
credential. It exists so a user can visually match the GUI to
`artery keygen`-issued keys across restarts. **The PSK itself (base64 or
raw) is never written to status.json, never rendered by any GUI, never
logged** (GUI-1's acceptance test greps the rendered frame; release blocker).

`""` means "unavailable" (hash failure — effectively impossible).

## Versioning policy

v1 is frozen at GUI-0 acceptance. Later revisions must be **additive only**:
new optional members (with defaults) at the top level or inside row objects;
no renames, no removals, no unit changes. Bump `version`, extend this table,
and note the diff in CHANGELOG.md. Consumers ignore unknown members.

## Test coverage (what keeps this contract honest)

- roundtrip: snapshot → JSON → decode → every field compared
  (`src/status.blood`, "status snapshot JSON roundtrips every field")
- fingerprint: 8 lowercase hex, stable, PSK-dependent, and never a substring
  of the base64 PSK text
- caps: samples ≤ 120, events ≤ 8, newest last
- derivations: alive/cooldown, tunnel_ok/probe streak, listener rows
- config: opt-in bounds fail loudly at startup (`status_json_interval_ms`
  100..600000 only when the path is set)
- writer: atomic write + read-back through the filesystem layer (native-only,
  repo idiom), failure returns false instead of trapping
- GUI-1: rendered TUI frames never contain the full PSK (native acceptance
  test in `src/hud_tui.blood`)
