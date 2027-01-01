/**
 * artery — CDN-fronted authoritative endpoint (roadmap C3, HYBRID-TRANSPORTS §3).
 *
 * Deploy this Worker on YOUR OWN domain (e.g. dns.yourdomain.com), never on
 * workers.dev (commonly blocked). The artery client sees it as one ordinary
 * `https://` resolver entry — nothing else changes on the client, and the
 * plain UDP/53 path stays untouched (additive, never destructive).
 *
 *   browser/app ──► artery client ──► https://dns.yourdomain.com/dns-query
 *                                        │  (this Worker, RFC 8484)
 *                                        ▼
 *                                   artery server on your VPS (TCP/5353,
 *                                   RFC 7766 framed DNS — `listen_tcp`)
 *
 * Behavior contract (mirrors what artery's DoH client expects):
 * - GET /dns-query?dns=<base64url>  (RFC 8484 §4.1) and POST with
 *   `content-type: application/dns-message` (§4.2) are accepted; anything
 *   else → 405. artery's client only ever sends GET.
 * - Every well-formed DNS query is answered with 200 + the wire reply
 *   (`content-type: application/dns-message`, exact `Content-Length`).
 *   Errors ride the DNS rcode, NOT HTTP status — a 5xx here tells artery's
 *   client the exchange failed and it strikes this resolver (graceful).
 * - `cache-control: no-store` on every reply: a CDN-cached GET would replay
 *   a stale TXT reply into the ARQ and corrupt the tunnel. Do not remove it.
 * - Optional shared-secret gate (`?k=<SHARED_SECRET>` secret): the tunnel
 *   itself is PSK-authenticated so foreign/garbage queries are just answered
 *   NXDOMAIN by the server, but this bounds open-relay abuse of your Worker
 *   quota. Keep it set when you publish the entry publicly.
 *
 * Honest costs/risks (DEPLOY.md §8): CDN ToS (proxying non-HTTP-origin
 * traffic may violate some plans — read them), +1 hop of latency, and the
 * day the CDN enforces SNI-based routing. This fronts YOUR OWN domain —
 * classic domain fronting (SNI=a.com, Host=b.com) is dead at the big CDNs
 * and is not what this recipe does.
 */

import { connect } from "cloudflare:sockets";

const MAX_DNS_MESSAGE = 65535;
const READ_CEILING = 4 + MAX_DNS_MESSAGE; // reply prefix + message sanity bound

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (url.pathname !== "/dns-query") {
      return new Response("not found\n", { status: 404 });
    }

    // Optional abuse gate. Set WRANGLER secret: wrangler secret put SHARED_SECRET
    const secret = env.SHARED_SECRET;
    if (secret && url.searchParams.get("k") !== secret) {
      return new Response("forbidden\n", { status: 403 });
    }

    let query;
    if (request.method === "GET") {
      const dns = url.searchParams.get("dns");
      if (!dns) {
        return new Response("missing dns parameter\n", { status: 400 });
      }
      query = base64urlDecode(dns);
      if (query === null) {
        return new Response("malformed dns parameter\n", { status: 400 });
      }
    } else if (request.method === "POST") {
      const ct = (request.headers.get("content-type") || "").toLowerCase();
      if (!ct.includes("application/dns-message")) {
        return new Response("unsupported media type\n", { status: 415 });
      }
      query = new Uint8Array(await request.arrayBuffer());
    } else {
      return new Response("method not allowed\n", {
        status: 405,
        headers: { allow: "GET, POST" },
      });
    }

    // A DNS message is at least a 12-byte header; artery's tunnel queries are
    // small (a few hundred bytes). Anything absurd is refused without dialing.
    if (query.length < 12 || query.length > MAX_DNS_MESSAGE) {
      return new Response("bad dns message\n", { status: 400 });
    }

    let reply;
    try {
      reply = await relayToVps(query);
    } catch (e) {
      // Dial refused / upstream dead → tell the client this exchange failed.
      // artery strikes the resolver and rotates; the pool degrades gracefully.
      return new Response("upstream unreachable\n", { status: 502 });
    }
    if (reply === null || reply.length < 12) {
      return new Response("upstream protocol error\n", { status: 502 });
    }

    return new Response(reply, {
      status: 200,
      headers: {
        "content-type": "application/dns-message",
        "cache-control": "no-store",
      },
    });
  },
};

/**
 * One DNS exchange over TCP to the artery server (RFC 7766): 2-byte BE
 * length prefix, one query, one reply. One Worker invocation = one
 * connection, mirroring artery's one-exchange-per-connection DoH contract.
 */
async function relayToVps(query) {
  const sock = connect({
    hostname: env.VPS_HOST,
    port: Number(env.VPS_PORT || 5353),
  });

  const framed = new Uint8Array(query.length + 2);
  framed[0] = (query.length >> 8) & 0xff;
  framed[1] = query.length & 0xff;
  framed.set(query, 2);

  const writer = sock.writable.getWriter();
  await writer.write(framed);
  writer.releaseLock();

  const reader = sock.readable.getReader();
  const chunks = [];
  let total = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    chunks.push(value);
    total += value.length;
    if (total > READ_CEILING) break;
  }
  reader.releaseLock();
  // Best effort close; the server answers one reply per query and closes.
  try { sock.close(); } catch (e) { /* already closed */ }

  const buf = new Uint8Array(total);
  let off = 0;
  for (const c of chunks) {
    buf.set(c, off);
    off += c.length;
  }
  if (buf.length < 2) return null;
  const rlen = (buf[0] << 8) | buf[1];
  if (2 + rlen > buf.length) return null;
  return buf.slice(2, 2 + rlen);
}

/** RFC 4648 §5 base64url, tolerant of stripped '=' padding (RFC 8484 §6). */
function base64urlDecode(s) {
  let t = s.replace(/-/g, "+").replace(/_/g, "/");
  while (t.length % 4 !== 0) t += "=";
  try {
    const bin = atob(t);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  } catch (e) {
    return null;
  }
}
