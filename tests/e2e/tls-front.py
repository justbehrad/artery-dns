"""DNS-over-TLS and DNS-over-HTTPS (HTTP/1.1) in front of a plain resolver, for the
end-to-end tests.

usage: tls-front.py LISTEN_IP DOT_PORT DOH_PORT RESOLVER_IP RESOLVER_PORT CERT KEY
"""

import asyncio
import ssl
import struct
import sys

ip, dot_port, doh_port, up_ip, up_port, cert, key = sys.argv[1:]
connections = 0


class Once(asyncio.DatagramProtocol):
    def __init__(self, reply):
        self.reply = reply

    def datagram_received(self, data, addr):
        if not self.reply.done():
            self.reply.set_result(data)


async def resolve(query):
    loop = asyncio.get_running_loop()
    reply = loop.create_future()
    transport, _ = await loop.create_datagram_endpoint(
        lambda: Once(reply), remote_addr=(up_ip, int(up_port))
    )
    try:
        transport.sendto(query)
        return await asyncio.wait_for(reply, 4)
    except asyncio.TimeoutError:
        return None
    finally:
        transport.close()


def count(kind):
    global connections
    connections += 1
    print(f"{kind} connection {connections}", flush=True)


async def dot(reader, writer):
    count("dot")
    lock = asyncio.Lock()

    async def one(query):
        reply = await resolve(query)
        if reply:
            async with lock:
                writer.write(struct.pack(">H", len(reply)) + reply)

    try:
        while True:
            (n,) = struct.unpack(">H", await reader.readexactly(2))
            asyncio.create_task(one(await reader.readexactly(n)))
    except (asyncio.IncompleteReadError, ConnectionError, ssl.SSLError):
        writer.close()


async def doh(reader, writer):
    count("doh")
    try:
        while True:
            head = (await reader.readuntil(b"\r\n\r\n")).decode().split("\r\n")
            fields = {}
            for line in head[1:]:
                if ":" in line:
                    k, v = line.split(":", 1)
                    fields[k.lower()] = v.strip()
            body = await reader.readexactly(int(fields.get("content-length", 0)))
            good = head[0] == "POST /dns-query HTTP/1.1"
            good = good and fields.get("content-type") == "application/dns-message"
            reply = await resolve(body) if good else None
            status = b"200 OK" if reply else b"400 Bad Request" if not good else b"504 Timeout"
            writer.write(
                b"HTTP/1.1 %s\r\nContent-Type: application/dns-message\r\nContent-Length: %d\r\n\r\n"
                % (status, len(reply or b""))
                + (reply or b"")
            )
            await writer.drain()
    except (asyncio.IncompleteReadError, ConnectionError, ssl.SSLError):
        writer.close()


async def main():
    ctx = ssl.create_default_context(ssl.Purpose.CLIENT_AUTH)
    ctx.load_cert_chain(cert, key)
    a = await asyncio.start_server(dot, ip, int(dot_port), ssl=ctx)
    b = await asyncio.start_server(doh, ip, int(doh_port), ssl=ctx, limit=1 << 20)
    await asyncio.gather(a.serve_forever(), b.serve_forever())


asyncio.run(main())
