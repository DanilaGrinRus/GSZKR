"""GSZKR v2 cut witness. Offline test using public Mainnet generation 4149904.
Supply a kit and the .gsz next to its producer changes.bin / changes.sha256.
Only opens loopback sockets. No wallets, proving, discovery or live Grin peers.
"""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import tempfile
import threading

V2 = b"GSZK\x02\x01"
N = 9444505
PAIR = (N-1, N+1)
SKIP = (N, N)
R_HASH = bytes.fromhex("0002ffdfdaa5798397117efe944ec90325cbe38b6ef62806868ccf02bea6ec1f")
A_HASH = bytes.fromhex("0001b635b9c6e633818277537e9b5d2170a319dd9ab420580e2238df5c16a7df")


def sha(raw):
    return hashlib.sha256(raw).digest()


def be(i):
    return i.to_bytes(8, "big")


def require(cond, why):
    if not cond:
        raise ValueError(why)


def call(addr, req):
    body = bytearray()
    with socket.create_connection(addr, timeout=10) as s:
        s.sendall(req)
        s.shutdown(socket.SHUT_WR)
        while True:
            try:
                part = s.recv(2048)
            except ConnectionResetError:
                if not body:
                    return b""
                raise
            if not part:
                return bytes(body)
            body.extend(part)
            require(len(body) <= 1767, "size")


@contextlib.contextmanager
def serve(worker, stem, indexed):
    with subprocess.Popen([worker, "--node", "serve", "127.0.0.1:0", stem],
                          stdout=subprocess.PIPE, encoding="utf8") as proc:
        drain = None
        try:
            for line in proc.stdout:
                ev = json.loads(line)
                if ev["event"] == "serving":
                    break
            else:
                raise RuntimeError("server failed")
            require(ev["boundary"] is indexed, ev)
            ip, port = ev["listen"].split(":")
            # Drain sent events during the query sweep, including on Windows
            # where a small redirected stdout pipe would otherwise fill up.
            def discard_events():
                for _ in proc.stdout:
                    pass

            drain = threading.Thread(target=discard_events, daemon=True)
            drain.start()
            yield (ip, int(port))
        finally:
            if proc.poll() is None:
                proc.terminate()
            proc.wait(timeout=10)
            if drain is not None:
                drain.join(timeout=5)


def outputs(raw):
    k = 0
    items = {}
    while k < len(raw):
        ins, outs = struct.unpack_from(">II", raw, k)
        k += 8 + 33*ins
        for _ in range(outs):
            row = raw[k:k+710]
            require(len(row) == 710 and row[0] == 0, "record")
            items[N+len(items)] = (row[1:35], be(675)+row[35:])
            k += 710
    require(k == len(raw) and len(items) == 39, "expected 4149904")
    return items


def subtree(items, tree, i, width):
    if width == 1:
        payload = items[i][tree]
    else:
        half = width//2
        payload = subtree(items, tree, i, half) + subtree(items, tree, i+half, half)
    pos = 2*i - i.bit_count() + 2*width - 2
    return hashlib.blake2b(be(pos)+payload, digest_size=32).digest()


def reject_bad_frames(worker, req, resp, cat, ctx):
    # Supply a valid catalog, then a mismatched, short, or oversized reply.
    for bad in (resp[:-1], resp+b"x", resp[:7]+bytes(32)+resp[39:]):
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            listener.settimeout(10)
            cmd = [worker, "--node", "boundary", "%s:%d" % listener.getsockname(),
                   *map(str, (N, *PAIR, *PAIR)), ctx.hex()]
            with subprocess.Popen(cmd, stdout=subprocess.PIPE) as child:
                try:
                    for expected, reply in [(V2+b"\x01", cat), (req, bad)]:
                        with listener.accept()[0] as conn:
                            conn.settimeout(5)
                            with conn.makefile("rb") as stream:
                                require(stream.read(len(expected)) == expected, "request framing")
                            conn.sendall(reply)
                    out, _ = child.communicate(timeout=10)
                    require(child.returncode != 0 and b"boundary_candidate" not in out, "false success")
                finally:
                    if child.poll() is None:
                        child.terminate()
    print("PASS diagnostic requester declines truncated, trailing and wrong-context replies")


def check(worker, src, ctx, save):
    rows = outputs((src.parent/"changes.bin").read_bytes())
    with serve(worker, src, True) as addr:
        cat = call(addr, V2+b"\x01")
        require(len(cat) == 224 and cat[8:40] == sha(V2+cat[40:]), "catalog")
        head = V2 + b"\x62" + cat[8:40] + ctx

        def query(n, a, b):
            req = head + struct.pack(">5Q", n, *a, *b)
            reply = call(addr, req)
            expected = bytearray()
            i = n
            while i < max(a[1], b[1]):
                w = i & -i
                for tree, bounds in enumerate([a, b]):
                    if i < bounds[1]:
                        expected.extend(subtree(rows, tree, i, w))
                i += w
            require(reply == V2+b"\xe2"+sha(req)+expected, (n, a, b, reply.hex()))
            return req, reply

        req, resp = query(N, PAIR, PAIR)
        payload = resp[39:]
        print("PASS 64-byte suffix, response", len(resp), "sha256", sha(payload).hex())
        if save:
            save.mkdir(exist_ok=True, parents=True)
            for name, raw in (("request", req), ("response", resp), ("witness-64", payload),
                              ("catalog", cat)):
                (save/(name+".bin")).write_bytes(raw)
        query(N, PAIR, SKIP)
        query(N, SKIP, PAIR)
        query(N, PAIR, (N//16*16, N//16*16+16))
        query(N, (N//32*32, N//32*32+32), PAIR)
        # Earlier anchor and an interval spanning the four-output block.
        for n in range(N, N+39):
            for w in (2, 4, 8, 16, 32, 64):
                l = n//w*w
                if l < n and l+w <= N+39:
                    query(n, (l,l+w), (l,l+w))
        for bad in [req[:-1], req[:7]+bytes(32)+req[39:], req[:39]+bytes(32)+req[71:],
                    req[:4]+b"\x01"+req[5:], head+struct.pack(">5Q", N, *SKIP, *SKIP),
                    head+struct.pack(">5Q", N, N-1, N+2, *PAIR),
                    head+struct.pack(">5Q", N, N-1, (1<<64)-1, *PAIR),
                    head+struct.pack(">5Q", N, 0, 1<<27, *PAIR),
                    head+struct.pack(">5Q", N-2, N-3,N-1,N-3,N-1)]:
            require(not call(addr, bad), "invalid cut accepted")
        require(call(addr, req) == resp, "unstable response")
        print("PASS symmetric, asymmetric, single-tree, multi-output, 9 unavailable/invalid requests")
        result = subprocess.run([worker, "--node", "boundary", "%s:%d" % addr,
                                *map(str, (N, *PAIR, *PAIR)), ctx.hex()],
                                check=True, capture_output=True, timeout=30)
        msg = json.loads(result.stdout.splitlines()[-1])
        require(msg["hashes"] == payload.hex() and msg["verified"] is False, msg)
        print("PASS diagnostic requester returns candidate only", msg["source_height"])
    reject_bad_frames(worker, req, resp, cat, ctx)
    with serve(worker, src, True) as addr:
        require(call(addr, req) == resp, "restart")
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp)/src.name
        for ext in (".gsz", ".gskpoint", ".gsk51", ".gsrpoint"):
            shutil.copyfile(src.with_suffix(ext), copy.with_suffix(ext))
        for damage in (None, 20, 100):
            if damage is not None:
                data = bytearray((src.parent/"changes.bin").read_bytes())
                data[damage] ^= 1
                (copy.parent/"changes.bin").write_bytes(data)
                (copy.parent/"changes.sha256").write_text(sha(data).hex(), encoding="ascii")
            with serve(worker, copy, False) as addr:
                require(call(addr, V2+b"\x01") == cat and not call(addr, req), "index isolation")
    print("PASS restart, no delta, damaged output or range proof with updated file checksum")


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("kit", type=Path)
    ap.add_argument("generation", type=Path)
    ap.add_argument("--save", type=Path)
    ap.add_argument("--cuda", action="store_true")
    args = ap.parse_args()
    exe = ("cuda.exe" if args.cuda else "cpu.exe") if os.name == "nt" else "point-worker"
    m6 = (args.kit/"data/node/base.gsrpoint").read_bytes()
    context = sha(b"GSZKR/Mainnet/M6-boundary/1" + be(4149868) + R_HASH + sha(m6)
                  + be(4152240) + A_HASH + be(9447394))
    check(args.kit.resolve()/"runtime"/exe, args.generation.resolve(), context, args.save)
