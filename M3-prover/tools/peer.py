"""A minimal Grin peer client: handshake, then headers after a known header.

It asks ordinary Mainnet nodes for headers with the same message nodes use to
sync (GetHeaders, up to 512 per answer). Every header received must link to the
previous one and extend the header MMR. This is a transport check only.
Proving checks consensus in the guest. Publication also requires the native
M4 verifier for each continuation, including difficulty and PoW.
"""
import importlib.util
import ipaddress
from pathlib import Path
import secrets
import socket
import struct
import time

_spec = importlib.util.spec_from_file_location("model", Path(__file__).with_name("make-vectors.py"))
model = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(model)

PORT = 3414
MAX_HEADERS_FRAME = 512 * 1024
MAX_OTHER_FRAME = 16 * 1024 * 1024
SEEDS = (
    "mainnet-seed.grinnode.live",
    "grincoin.org",
    "main.gri.mw",
    "mainnet.grinffindor.org",
    "main-seed.grin.money",
    "mainnet.grin-coffee.com",
    "main.seed.grin.raubritter.org",
    "mainnet.fountainoffairfortune.it",
)
HELLO, SHAKE, PING, PONG, GET_HEADERS, HEADERS = 1, 2, 3, 4, 7, 9


def _exact(conn, count, deadline):
    data = bytearray()
    while len(data) < count:
        left = deadline - time.monotonic()
        if left <= 0:
            raise TimeoutError("peer deadline")
        conn.settimeout(left)
        chunk = conn.recv(min(count - len(data), 1 << 20))
        if not chunk:
            raise OSError("peer closed the connection")
        data.extend(chunk)
    return bytes(data)


def _send(conn, kind, payload):
    conn.sendall(b"a=" + struct.pack(">BQ", kind, len(payload)) + payload)


def _receive(conn, deadline, wanted, work, height):
    """The next message of the wanted kind; pings are answered, the rest skipped."""
    for _ in range(256):
        frame = _exact(conn, 11, deadline)
        kind, length = struct.unpack(">BQ", frame[2:])
        limit = MAX_HEADERS_FRAME if kind in (SHAKE, HEADERS) else MAX_OTHER_FRAME
        if frame[:2] != b"a=" or length > limit:
            raise ValueError("not a Mainnet frame")
        body = _exact(conn, length, deadline)
        if kind == PING:
            _send(conn, PONG, struct.pack(">QQ", work, height))
        elif kind == wanted:
            return body
    raise ValueError("the peer keeps sending other messages")


def _headers(body):
    # At the tip Grin replies with exactly a u16 zero. Keep the exact EOF
    # check below so neither a short frame nor a padded zero ends the stream.
    if len(body) < 2:
        raise ValueError("missing header count")
    count = int.from_bytes(body[:2], "big")
    if count > 512:
        raise ValueError("invalid header count")
    at = 2
    for _ in range(count):
        if len(body) - at < 247:
            raise ValueError("truncated header")
        bits = body[at + 246]
        if bits != 29 and not 31 <= bits <= 63:
            raise ValueError("invalid edge bits")
        size = 247 + (42 * bits + 7) // 8
        header = body[at:at + size]
        if len(header) != size:
            raise ValueError("truncated proof of work")
        at += size
        yield header
    if at != len(body):
        raise ValueError("trailing bytes after the headers")


def stream(ip, point, patience=60):
    """Yield the headers after `point` from one peer until it has no more.

    point: dict with genesis, height, total_work, header_hash (bytes) and peaks
    (list of bytes): the state right after the header to continue from.
    """
    agent = b"grin-history-proof header fetch"
    genesis = bytes(point["genesis"])
    height, work, tip = point["height"], point["total_work"], bytes(point["header_hash"])
    peaks = [bytes(peak) for peak in point["peaks"]]
    hello = (struct.pack(">IIQQ", 1_000, 0, secrets.randbits(64), work) + bytes(7) + b"\0"
             + socket.inet_aton(ip) + struct.pack(">H", PORT) + struct.pack(">Q", len(agent)) + agent + genesis)
    with socket.create_connection((ip, PORT), timeout=6) as conn:
        _send(conn, HELLO, hello)
        shake = _receive(conn, time.monotonic() + 20, SHAKE, work, height)
        if not 56 <= len(shake) <= 1_024 or shake[-32:] != genesis:
            raise ValueError("not a Grin Mainnet handshake")
        while True:
            _send(conn, GET_HEADERS, b"\x01" + tip)
            got = 0
            for header in _headers(_receive(conn, time.monotonic() + patience, HEADERS, work, height)):
                if model.number(header, 2) != height + 1 or header[18:50] != tip:
                    if got == 0 and model.number(header, 2) <= height:
                        continue                       # the peer answered from an older locator
                    raise ValueError("headers are not consecutive")
                model.append(header, peaks)            # checks the previous MMR root
                height += 1
                tip = model.header_id(header)
                work = model.number(header, 226)
                got += 1
                yield header
            if got == 0:
                return


def download(ip, point, _unused, count):
    """Exactly `count` headers after the point from one peer, or an error."""
    result = []
    for header in stream(ip, point):
        result.append(header)
        if len(result) == count:
            return result
    raise ValueError("the peer has fewer headers than asked")


def peers(extra=()):
    seen = set()
    for ip in extra:
        if ip not in seen:
            seen.add(ip)
            yield ip
    for seed in SEEDS:
        try:
            rows = socket.getaddrinfo(seed, PORT, socket.AF_INET, socket.SOCK_STREAM)
        except OSError:
            continue
        for row in rows[:3]:
            ip = row[4][0]
            if ip not in seen and ipaddress.ip_address(ip).is_global:
                seen.add(ip)
                yield ip


def publication_sources(preferred=()):
    """Round-robin DNS names. An address override cannot create another seed."""
    preferred = set(preferred)
    sources = []
    for seed in SEEDS:
        try:
            rows = socket.getaddrinfo(seed, PORT, socket.AF_INET, socket.SOCK_STREAM)
        except OSError:
            continue
        ips = list(dict.fromkeys(row[4][0] for row in rows
                                if ipaddress.ip_address(row[4][0]).is_global))
        secrets.SystemRandom().shuffle(ips)
        ips.sort(key=lambda ip: ip not in preferred)
        sources.append((seed, ips[:3]))
    for i in range(3):
        for seed, ips in sources:
            if len(ips) > i:
                yield seed, ips[i]
