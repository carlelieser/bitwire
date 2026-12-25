#!/usr/bin/env python3
"""Small servers the proxy scenarios (QA-PRX) run inside the guest, each logging one line per request to a file.

  proxies.py http PORT LOG                 an HTTP proxy: absolute-form requests and CONNECT tunnels
  proxies.py socks PORT LOG [NAME=ADDR]    a SOCKS5 proxy with no sign-in; NAME=ADDR is a name only it can resolve
  proxies.py socks-refuse PORT LOG CODE    a SOCKS5 proxy that answers every request with the reply CODE
  proxies.py web PORT LOG TARGET           a web server on loopback: /local.bin is a file, /hop redirects to TARGET

They are run as root, so the engine's own connections (the person's user) can be counted apart from theirs.
"""
import socket
import sys
import threading

LOCAL_BODY = b"qa-local-file\n" * 200


def note(log, line):
    with open(log, "a", encoding="utf-8") as out:
        out.write(line + "\n")


def read_head(conn):
    data = b""
    while b"\r\n\r\n" not in data:
        chunk = conn.recv(4096)
        if not chunk:
            return None
        data += chunk
    return data


def read_exact(conn, count):
    data = b""
    while len(data) < count:
        chunk = conn.recv(count - len(data))
        if not chunk:
            raise ConnectionError("closed early")
        data += chunk
    return data


def pump(source, sink):
    try:
        while True:
            chunk = source.recv(65536)
            if not chunk:
                break
            sink.sendall(chunk)
    except OSError:
        pass
    finally:
        for end in (source, sink):
            try:
                end.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass


def tunnel(client, upstream):
    threading.Thread(target=pump, args=(upstream, client), daemon=True).start()
    pump(client, upstream)


def http_proxy(client, log):
    head = read_head(client)
    if head is None:
        return
    first, _, rest = head.partition(b"\r\n")
    method, target, _version = first.decode("latin-1").split(" ", 2)
    note(log, f"{method} {target}")
    if method == "CONNECT":
        host, _, port = target.rpartition(":")
        upstream = socket.create_connection((host.strip("[]"), int(port)), timeout=20)
        client.sendall(b"HTTP/1.1 200 Connection established\r\n\r\n")
        return tunnel(client, upstream)
    if not target.startswith("http://"):
        note(log, "REFUSED not in absolute form")
        return client.sendall(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
    authority, _, path = target[len("http://"):].partition("/")
    host, _, port = authority.partition(":")
    upstream = socket.create_connection((host, int(port or 80)), timeout=20)
    lines = [line for line in rest.split(b"\r\n") if line and not line.lower().startswith((b"connection:", b"proxy-connection:"))]
    upstream.sendall(f"{method} /{path} HTTP/1.1\r\n".encode("latin-1") + b"\r\n".join(lines) + b"\r\nConnection: close\r\n\r\n")
    pump(upstream, client)


def socks_request(client):
    """Reads the greeting and the request; returns (address type, host, port)."""
    version, count = read_exact(client, 2)
    read_exact(client, count)
    client.sendall(b"\x05\x00")
    _version, _command, _reserved, kind = read_exact(client, 4)
    if kind == 1:
        host = socket.inet_ntoa(read_exact(client, 4))
    elif kind == 3:
        host = read_exact(client, read_exact(client, 1)[0]).decode("ascii")
    else:
        host = socket.inet_ntop(socket.AF_INET6, read_exact(client, 16))
    return kind, host, int.from_bytes(read_exact(client, 2), "big")


def socks_proxy(client, log, names):
    kind, host, port = socks_request(client)
    note(log, f"SOCKS5 address-type {kind} ({'a name' if kind == 3 else 'an address'}) {host}:{port}")
    upstream = socket.create_connection((names.get(host, host), port), timeout=20)
    client.sendall(b"\x05\x00\x00\x01" + bytes(6))
    tunnel(client, upstream)


def socks_refuse(client, log, code):
    kind, host, port = socks_request(client)
    note(log, f"SOCKS5 address-type {kind} {host}:{port} answered with reply {code}")
    client.sendall(bytes([5, code, 0, 1]) + bytes(6))


def web(client, log, target):
    head = read_head(client)
    if head is None:
        return
    method, path, _version = head.split(b"\r\n", 1)[0].decode("latin-1").split(" ", 2)
    note(log, f"{method} {path}")
    if path == "/hop":
        return client.sendall(f"HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".encode())
    body = b"" if method == "HEAD" else LOCAL_BODY
    client.sendall(f"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {len(LOCAL_BODY)}\r\nConnection: close\r\n\r\n".encode() + body)


def serve(port, handler):
    listener = socket.socket()
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    listener.bind(("127.0.0.1", port))
    listener.listen(64)

    def handle(client):
        try:
            handler(client)
        except (OSError, ValueError, ConnectionError):
            pass
        finally:
            client.close()

    while True:
        client, _peer = listener.accept()
        threading.Thread(target=handle, args=(client,), daemon=True).start()


def main():
    kind, port, log = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    extra = sys.argv[4:]
    if kind == "http":
        serve(port, lambda client: http_proxy(client, log))
    elif kind == "socks":
        names = dict(entry.split("=", 1) for entry in extra)
        serve(port, lambda client: socks_proxy(client, log, names))
    elif kind == "socks-refuse":
        serve(port, lambda client: socks_refuse(client, log, int(extra[0])))
    elif kind == "web":
        serve(port, lambda client: web(client, log, extra[0]))
    else:
        sys.exit(f"unknown kind {kind}")


if __name__ == "__main__":
    main()
