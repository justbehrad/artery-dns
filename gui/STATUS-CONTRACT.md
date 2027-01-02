# status.json: the contract between the engine and its GUIs

The **client** engine writes this file (`src/status.blood`, filled in by
`status_snapshot_of` in `src/client.blood`). `artery hud`, the desktop app
(`gui/desktop`) and anything else that wants to show a running tunnel read it.

Every GUI is a reader. None of them links the engine, and a GUI that is frozen or
gone never affects the tunnel.

## Writing

- Only when `status_json_path` is set in `client.json` (or `--status-json PATH`).
  The default is empty: no file, no writes.
- Every `status_json_interval_ms` (1000; 100 to 600000 allowed).
- Atomically: temp file, then rename. A reader sees the old or the new complete
  document, never half of one. A failed write is logged and tried again.

## Reading

Expect a missing file (not started yet), members you do not know (ignore them),
missing members (an older engine), and a file that is **out of date**: an engine
that was killed leaves its last one behind. `written_ms` tells; treat anything
older than a few intervals as "not running".

## Top level (version 2)

| Member | Type | Meaning |
|---|---|---|
| `version` | u64 | 2. Version 1 has the members marked ¹ |
| `est` ¹ | bool | the tunnel works right now (`state` is `online`) |
| `mode` ¹ | str | `failover`, `roundrobin`, `mirror` or `aggregate` |
| `domain` ¹ | str | the tunnel domain |
| `uptime_s` ¹ | u64 | seconds since the client started (monotonic clock) |
| `window` ¹ | u64 | packets that may be in flight towards the server now |
| `rates` ¹ | object | `up_bps`, `down_bps`: bytes of the last second |
| `samples` ¹ | array | the same for each of the last 120 seconds at most, newest last |
| `events` ¹ | array | the last 8 events at most, newest last |
| `resolvers` ¹ | array | one row per resolver, in the order of the config |
| `rules` ¹ | object | `default` (`tunnel` or `direct`) and `count` of the split rules |
| `listeners` ¹ | array | `kind` (`socks5`, `http`, `dns`) and `addr` |
| `psk_fingerprint` ¹ | str | 8 hex characters, see below; `""` = unavailable |
| `pid` ¹ | u64 | process id of the engine |
| `engine` | str | its version |
| `state` | str | `connecting` (no answer yet), `online`, `offline` (it worked, but nobody answers any more) |
| `silent_s` | u64 | how long the server has owed an answer; 0 = all is well |
| `rtt_ms` | u64 | smoothed round trip to the server |
| `written_ms` | u64 | when this was written, Unix time in milliseconds |
| `totals` | object | see below |

Rates, samples and the byte totals count what apps send and receive, without
protocol overhead.

### `totals`

`up_bytes`, `down_bytes`, `queries` (sent), `answers` (received), `retransmits`,
`streams` (app connections so far), `open_streams` (now), `sessions` (1 plus how
often the session had to be replaced).

### `events[]`

`kind`, `at_ns` (Unix time in nanoseconds), `age_s`. Kinds so far: `failover`,
`rehello`, `stream-open`, `stream-close`, `split-direct`, `dnsfwd`. More may come;
show unknown ones as they are.

### `resolvers[]`

| Member | Meaning |
|---|---|
| `addr` ¹ | the entry as configured |
| `rtt_ms` ¹ | its round trip; 0 = not measured |
| `tunnel_ok` ¹ | an answer from our own server came back through it |
| `alive` ¹ | may be used now: not resting after failures, not told to slow down |
| `rcode`, `max_query` ¹ | always 0 here (not measured); `artery scan` measures them |
| `transport` | `udp`, `tcp`, `tls` or `https`: how it is being reached now |
| `queries`, `answers` | sent to it, and real answers from our server through it |

## `psk_fingerprint`

```
fingerprint = lowercase_hex( BLAKE2b-512( raw 32 key bytes )[0..4] )
```

The only thing in the file that is derived from the key. It lets people compare
keys without showing them; it cannot be turned back into the key. The key itself
is never written here, never logged and never rendered by a GUI.

## Changing it

Only by adding members: no renames, no removals, no changed units. Raise
`version`, extend the table and say so in CHANGELOG.md.

## Scanning

GUIs do not parse the scan table. `artery scan --json` and `artery check --json`
print one object per line:

```json
{"done":1,"of":2,"addr":"1.1.1.1:53","reachable":true,"rtt_ms":41,"rcode":0,"tunnel_ok":true,"max_ping":119,"verdict":"works"}
{"finished":true,"of":2,"usable":1,"verdict":"works"}
```

`verdict` is one of `works`, `silent`, `no_answer`, `unreachable`, `wrong_key`,
`not_delegated`, `refused`, `forged` (what they mean: `src/scan.blood`). The one
in the last line explains a scan without a success. `addr` can go into
`resolvers` in `client.json` as it is.
