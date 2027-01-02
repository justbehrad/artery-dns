"""HTTP + raw TCP origin for the end-to-end tests.

HTTP:  GET /r/N     -> N pseudo-random bytes (seeded by N, so both ends can
                       compute the same checksum)
       POST /sha    -> sha256 and length of the body
       GET /host    -> the Host header the origin saw
TCP:   reads until the peer half-closes, then answers sha256 + length
"""

import asyncio
import hashlib
import random
import sys


def blob(n: int) -> bytes:
    return random.Random(n).randbytes(n)


async def http(reader, writer):
    try:
        while True:
            head = await reader.readuntil(b"\r\n\r\n")
            lines = head.decode("latin1").split("\r\n")
            method, path, _ = lines[0].split(" ")
            hdr = {}
            for line in lines[1:]:
                if ":" in line:
                    k, v = line.split(":", 1)
                    hdr[k.lower()] = v.strip()
            body = b""
            if "content-length" in hdr:
                body = await reader.readexactly(int(hdr["content-length"]))
            if path.startswith("/r/"):
                out = blob(int(path[3:]))
            elif path == "/sha":
                out = f"{hashlib.sha256(body).hexdigest()} {len(body)}\n".encode()
            elif path == "/host":
                out = (hdr.get("host", "?") + "\n").encode()
            else:
                out = b"hello from origin\n"
            close = hdr.get("connection", "").lower() == "close"
            print(method, path, len(body), flush=True)
            writer.write(
                b"HTTP/1.1 200 OK\r\nContent-Length: %d\r\nConnection: %s\r\n\r\n"
                % (len(out), b"close" if close else b"keep-alive")
            )
            if method != "HEAD":
                writer.write(out)
            await writer.drain()
            if close:
                break
    except (asyncio.IncompleteReadError, ConnectionError):
        pass
    writer.close()


async def until_eof(reader, writer):
    h, n = hashlib.sha256(), 0
    while True:
        chunk = await reader.read(65536)
        if not chunk:
            break
        h.update(chunk)
        n += len(chunk)
    try:
        writer.write(f"{h.hexdigest()} {n}\n".encode())
        await writer.drain()
        writer.close()
    except ConnectionError:
        pass


async def main():
    host, http_port, raw_port = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    a = await asyncio.start_server(http, host, http_port, limit=1 << 22)
    b = await asyncio.start_server(until_eof, host, raw_port)
    await asyncio.gather(a.serve_forever(), b.serve_forever())


if __name__ == "__main__":
    asyncio.run(main())
