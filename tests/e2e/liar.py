"""Useless resolvers for the end-to-end tests: one port per kind of uselessness.

usage: liar.py IP PORT:KIND...   KIND: txt (forged answer), nx (NXDOMAIN),
                                 refused, silent
"""

import selectors
import socket
import sys

RCODE = {"txt": 0, "nx": 3, "refused": 5}
FORGED = b"\xc0\x0c\x00\x10\x00\x01\x00\x00\x00\x3c\x00\x0b\x0aforged-txt"


def answer(query, kind):
    end = 12
    while query[end]:
        end += 1 + query[end]
    question = query[12 : end + 5]
    counts = b"\0\1\0\1\0\0\0\0" if kind == "txt" else b"\0\1\0\0\0\0\0\0"
    flags = bytes([0x81, 0x80 | RCODE[kind]])
    return query[:2] + flags + counts + question + (FORGED if kind == "txt" else b"")


sel = selectors.DefaultSelector()
for spec in sys.argv[2:]:
    port, kind = spec.split(":")
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind((sys.argv[1], int(port)))
    sel.register(s, selectors.EVENT_READ, kind)
while True:
    for event, _ in sel.select():
        query, peer = event.fileobj.recvfrom(4096)
        if event.data != "silent":
            event.fileobj.sendto(answer(query, event.data), peer)
