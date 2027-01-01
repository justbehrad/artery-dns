# FAQ

**Why is it so slow?**
Every DNS tunnel is bottlenecked by resolver rate limits, not by code.
Expect a few KB/s to a few dozen KB/s per resolver. `mode: aggregate`
spreads the congestion window across resolvers; `compress: true` helps
HTTP-ish downloads. It is for messaging and light browsing when everything
else is dead — not for video.

**Is this a VPN?**
No. It is a local SOCKS5/HTTP proxy that carries TCP through DNS. Apps must
be pointed at it (or use the PAC). System-wide TUN mode is on the roadmap.

**My ISP whitelists resolvers. Does it still work?**
Often yes — whitelisted local resolvers usually still *forward* delegations
to your authoritative NS. That is exactly what the scanner measures: run
`artery scan` with your ISP's resolvers in the list and look for
`tunnel=yes`. If the e2e probe fails while plain DNS works, that resolver is
being intercepted — the client's background re-scan (`scan_interval_ms`)
demotes such resolvers automatically.

**Can the server be blocked?**
Yes — if the censor blocks your NS's IP or your delegated subdomain.
Mitigations: keep the delegation short and boring-looking, rotate the
subdomain, run a second NS on a different VPS, keep the `tcp://` transport
alive, and use the scanner to find which path still reaches you.

**Does it hide me from my ISP?**
No. See docs/SECURITY.md — it restores access; it does not make you
anonymous.

**`bind: address in use` on port 53?**
systemd-resolved listens on 127.0.0.53:53 on many distros. Disable the stub
(`/etc/systemd/resolved.conf` → `DNSStubListener=no`, then restart
systemd-resolved) or bind artery to your external IP instead of 0.0.0.0.

**Where is the Windows/macOS binary?**
GitHub Releases (CI builds them). Nothing is stored in the repository
itself; verify the SHA256SUMS entry.

**Can I use Cloudflare's nameservers for the tunnel?**
No — the tunnel needs an *authoritative* nameserver you control (the VPS
running `artery server`). Cloudflare free DNS is fine as the *parent* zone
that holds the NS delegation.

**What does the client refuse at startup?**
Bad domains/PSKs/resolvers, `query_payload` exceeding the domain's exact
QNAME budget (it prints the maximum), non-loopback SOCKS without auth
(warning), and malformed addresses. The v1 tool silently degraded in these
cases — v2 fails loudly instead.

**How do several people share one server?**
Add named entries to `psks` in server.json and hand each user their own key
(via `artery share` links). Sessions are isolated per key; you can revoke a
user by removing their entry.

**Is the tunnel encrypted?**
Yes — AES-256-GCM end-to-end between client and your server. But the
*metadata* (sizes/timing) is visible; see docs/SECURITY.md.
