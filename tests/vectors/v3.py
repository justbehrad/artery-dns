#!/usr/bin/env python3
"""Reference vectors for the Artery wire protocol v3, computed without any Artery code.

    pip install cryptography
    python3 tests/vectors/v3.py

Prints every vector that src/wirevectors.blood freezes. Inputs: PSK = 32 bytes of 0xAB,
session id (cid) = 01 02 03 04 05, tunnel domain t.example.com. See docs/PROTOCOL.md.
"""
import base64
import hashlib
import struct

from cryptography.hazmat.primitives.ciphers.aead import AESGCM

PSK, CID, DOMAIN = b"\xab" * 32, bytes([1, 2, 3, 4, 5]), "t.example.com"
VERSION, UP, DOWN = 3, 1, 2


def blake2b(data):
    return hashlib.blake2b(data, key=PSK, digest_size=32).digest()


KEYS = {UP: blake2b(b"artery/v3/up" + bytes([VERSION]) + CID), DOWN: blake2b(b"artery/v3/down" + bytes([VERSION]) + CID)}
KEY_ID = blake2b(b"artery/v3/keyid")[0]


def seal(direction, seq, plain):
    nonce = bytes([direction]) + CID + struct.pack(">I", seq) + b"\0\0"
    return AESGCM(KEYS[direction]).encrypt(nonce, plain, CID + struct.pack(">I", seq))


def mask(header, sealed):
    return bytes(h ^ t for h, t in zip(header, sealed[-16:])) + sealed


def query_name(seq, plain):
    text = base64.b32encode(mask(CID + bytes([KEY_ID]) + struct.pack(">I", seq), seal(UP, seq, plain))).decode().rstrip("=").lower()
    return ".".join([text[i:i + 63] for i in range(0, len(text), 63)] + [DOMAIN])


def txt_record(seq, plain):
    return mask(struct.pack(">I", seq), seal(DOWN, seq, plain))


HELLO = bytes([3, VERSION]) + struct.pack(">QBH", 1700000000000, 1, 1232)
ACK = bytes([2]) + struct.pack(">IQ", 5, 0x0F)
ACK_PAUSED = ACK + struct.pack(">HH", 7, 500)
BYE = bytes([9]) + struct.pack(">H", 4242)
# DATA: kind, stream, offset, flags (PADDED), "hi", zeros, pad length; 32 bytes in all.
DATA = bytes([1]) + struct.pack(">HIB", 7, 0, 2) + b"hi" + b"\0" * 21 + bytes([21])
OPEN_ERR = bytes([8]) + struct.pack(">HB", 3, 4)
HELLO_ACK = bytes([4]) + struct.pack(">QB", 1700000000123, 0)
CLOCK_ACK = bytes([4]) + struct.pack(">QBQ", 1700000000000, 1, 1700000000123)
PONG = bytes([6]) + b"\x09" * 16
RESET = bytes([10])

print("KEY_ID_HEX        ", bytes([KEY_ID]).hex())
for name, seq, plain in [("HELLO", 1, HELLO), ("ACK", 0x80000001, ACK), ("ACK_PAUSED", 0x80000002, ACK_PAUSED), ("BYE", 0x80000003, BYE), ("DATA", 2, DATA)]:
    print(f"{name + '_PLAIN':18}", plain.hex())
    print(f"{name + '_NAME':18}", query_name(seq, plain))
for name, seq, plain in [("HELLO_ACK", 41, HELLO_ACK), ("OPEN_ERR", 0x80000001, OPEN_ERR), ("PONG", 0xB0000001, PONG), ("CLOCK_ACK", 0xB0000002, CLOCK_ACK), ("RESET", 0xB0000003, RESET)]:
    print(f"{name + '_PLAIN':18}", plain.hex())
    print(f"{name + '_TXT':18}", txt_record(seq, plain).hex())
