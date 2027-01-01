#!/usr/bin/env python3
"""Tiny recursive-resolver stand-in for artery's local end-to-end test.

Listens on UDP, forwards every DNS query byte-for-byte to the artery server
(authoritative NS under test), and relays the reply back. One thread per
query so the client can pipeline. Test fixture only — NOT production code.
"""
import socket
import sys
import threading

LISTEN = ("127.0.0.1", 15353)
SERVER = ("127.0.0.1", 53530)


def handle(data, addr, up):
    try:
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        s.settimeout(6.0)
        s.sendto(data, SERVER)
        reply, _ = s.recvfrom(65535)
        s.close()
        up.sendto(reply, addr)
    except Exception as e:  # timeout or server down: drop, client retries
        print(f"forwarder: drop ({e})", file=sys.stderr, flush=True)


def main():
    up = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    up.bind(LISTEN)
    print(f"forwarder: {LISTEN[0]}:{LISTEN[1]} -> {SERVER[0]}:{SERVER[1]}", flush=True)
    while True:
        data, addr = up.recvfrom(65535)
        threading.Thread(target=handle, args=(data, addr, up), daemon=True).start()


if __name__ == "__main__":
    main()
