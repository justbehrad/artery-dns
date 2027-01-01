# `artery admin` — loopback JSON control surface (Track D1)

The server can expose a **loopback-only, token-gated JSON control socket**
next to its DNS listeners. It is the seam the GUI track (Tauri desktop /
Android app) uses to drive a running server — see `gui/ROADMAP-GUI.md` — and
it is equally scriptable with `curl`/`nc`.

Enable it in `server.json`:

```json
{
  "admin_listen": "127.0.0.1:9053",
  "control_token": "REPLACE_WITH_output_of_artery_keygen"
}
```

Both keys default to `""` (surface off). `control_token` must be at least 16
characters when `admin_listen` is set (use `artery keygen` output); config
validation rejects a non-loopback `admin_listen` — the socket can reconfigure
the server, so it must never bind a routable interface.

## Wire protocol

- **Transport:** a plain TCP stream on `admin_listen`. **One connection at a
  time** — a second concurrent client is closed immediately.
- **Framing:** line-delimited JSON. One request object per line (`\n`
  terminated); every reply is one newline-terminated JSON object. A line
  larger than 64 KiB closes the connection (pre-auth buffering stays
  bounded). Unknown JSON fields in requests are ignored (forward-compatible).
- **Authentication:** every request carries the token —
  `{"token": "...", "op": "..."}`. The compare is constant-time
  (`std.Redacted`, the same primitive as the HTTP-proxy password). A wrong or
  missing token answers `{"ok":false,"error":"unauthorized"}` and the
  connection is **closed**.
- **Error policy:**
  - protocol-level failures — malformed JSON, non-UTF-8 line, bad token,
    unknown op — answer an error reply and **close** the connection; an
    unknown op costs nothing else (no state is touched);
  - op-level errors (duplicate psk name, unknown psk name, bad key) answer
    an error reply and **keep** the connection open.
- **Secrets never appear in any reply.** `psk.list` returns names only;
  `stats` returns key_ids and names.

## Ops

### `stats`

```sh
printf '{"token":"$TOKEN","op":"stats"}\n' | nc 127.0.0.1 9053
```

```json
{"sessions":2,"per_psk":[{"key_id":163,"psk_name":"alice","sessions":1,
  "up_bytes":48211,"down_bytes":128300},
  {"key_id":91,"psk_name":"default","sessions":1,
  "up_bytes":1024,"down_bytes":4096}],"uptime_s":3600}
```

- `sessions` — number of live tunnel sessions (exact).
- `per_psk` — one row per configured/runtime PSK in insertion order (config
  `psks`, then runtime additions; the legacy single `psk` is listed as
  `"default"`): live session count, `up_bytes` = tunnel replies sealed toward
  clients, `down_bytes` = upstream bytes relayed back. Two PSKs that collide
  on the one-byte key_id report the same session set in both rows.
- `uptime_s` — seconds since server start (saturating wall-clock math).

### `psk.list`

```sh
printf '{"token":"$TOKEN","op":"psk.list"}\n' | nc 127.0.0.1 9053
```

```json
{"ok":true,"names":["alice","bob","default"]}
```

Names only — never key material.

### `psk.add`

```sh
printf '{"token":"$TOKEN","op":"psk.add","name":"bob","psk":"<base64 of 32 bytes>"}\n' | nc 127.0.0.1 9053
```

- Replies `{"ok":true}` after the key is decoded (32 bytes enforced), its
  `key_id` derived (same KDF as the tunnel) and the PSK inserted into the
  live map. Future queries carrying that key_id authenticate immediately.
- **Duplicate names are rejected** (remove first): an accidental re-add must
  never silently swap a live key. Two PSKs may still share a colliding
  one-byte key_id — the server's row-fallback handles that.
- **Runtime-only:** the config file is NEVER rewritten. An added PSK lives
  until restart unless the operator persists it themselves.

### `psk.remove`

```sh
printf '{"token":"$TOKEN","op":"psk.remove","name":"bob"}\n' | nc 127.0.0.1 9053
```

- Replies `{"ok":true}` after the named entry and its matching PSK row are
  removed (rows match by raw key bytes, not the collidable key_id).
- **Semantics:** removal affects **future authentications only**. Sessions
  already established with the removed key keep their derived session keys
  and live until the client re-HELLOs (or the idle GC reaps them).

## Examples

```sh
TOKEN=$(jq -r .control_token server.json)
# stats, pretty-printed:
printf '{"token":"%s","op":"stats"}\n' "$TOKEN" | nc 127.0.0.1 9053 | jq .
# add a PSK at runtime:
printf '{"token":"%s","op":"psk.add","name":"bob","psk":"%s"}\n' \
  "$TOKEN" "$(artery keygen)" | nc 127.0.0.1 9053
# who is connected right now?
printf '{"token":"%s","op":"psk.list"}\n' "$TOKEN" | nc 127.0.0.1 9053
```

(`nc` closes its side after the reply arrives; the server closes idle control
connections only when the client goes away — keep one long-lived connection
if you are polling, e.g. from the GUI.)

## Security notes

- Loopback-only by validation; the listener additionally uses the same
  non-blocking, poll-integrated accept path as the DNS listeners (no extra
  threads).
- The token is checked **per request**, so a connection that authenticated
  once cannot smuggle later unauthenticated lines.
- Pre-auth line buffering is capped at 64 KiB per connection and the control
  client never shares rate buckets or session state with the DNS paths.
- Runtime `psk.add`/`psk.remove` are the ONLY state mutations the surface
  can perform; it cannot touch sessions, egress filters, or listener config.
