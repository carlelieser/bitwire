#!/usr/bin/env python3
"""Reads the running engine's state for QA evidence: `rpc.py METHOD [JSON params]` prints the result as JSON.

Speaks the engine's API (ARCHITECTURE: length-prefixed JSON-RPC 2.0 over the per-user socket) with the session
token from the data folder. Read-scoped methods only; QA never drives the app through this.
"""
import json
import os
import socket
import struct
import sys

DATA = os.path.expanduser("~/.local/share/bitwire")
READ_ONLY = ("job.get", "job.list", "job.counts", "settings.get", "queue.list")


def frame(message):
    body = json.dumps(message).encode()
    return struct.pack(">I", len(body)) + body


def read_exactly(conn, count):
    data = b""
    while len(data) < count:
        chunk = conn.recv(count - len(data))
        if not chunk:
            raise ConnectionError("engine closed the connection")
        data += chunk
    return data


UNREACHABLE = 3


def call(conn, ident, method, params):
    conn.sendall(frame({"jsonrpc": "2.0", "id": ident, "method": method, "params": params}))
    while True:
        (length,) = struct.unpack(">I", read_exactly(conn, 4))
        reply = json.loads(read_exactly(conn, length))
        if reply.get("id") != ident:
            continue
        if "error" in reply:
            raise RuntimeError(json.dumps(reply["error"]))
        return reply["result"]


def unreachable(reason):
    print(f"engine unreachable: {reason}", file=sys.stderr)
    sys.exit(UNREACHABLE)


def main():
    method = sys.argv[1]
    if method not in READ_ONLY:
        raise SystemExit(f"{method} is not a read-only method")
    params = json.loads(sys.argv[2]) if len(sys.argv) > 2 else {}
    try:
        kind, _, path = open(os.path.join(DATA, "rpc.endpoint")).read().strip().partition(" ")
        token = open(os.path.join(DATA, "rpc.token")).read().strip()
    except FileNotFoundError:
        unreachable("no rpc.endpoint")
    if kind != "socket":
        raise SystemExit(f"unsupported endpoint {kind}")
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as conn:
        try:
            conn.connect(path)
        except (ConnectionRefusedError, FileNotFoundError) as error:
            unreachable(str(error))
        hello = {"token": token, "client": {"name": "qa-harness", "version": "1"}, "versions": [1]}
        call(conn, 1, "api.hello", hello)
        print(json.dumps(call(conn, 2, method, params), indent=1, ensure_ascii=False))


main()
