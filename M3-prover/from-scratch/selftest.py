#!/usr/bin/env python3
"""Checks of the from-scratch tools that need no GPU, no node and no network.

usage: selftest.py

1. A node database is imitated from the first 4 100 Mainnet headers of this
   package (LMDB leaf pages in random order, with bare and with prefixed keys);
   step 1 must return exactly headers 1..4096.
2. A local imitation of a Grin peer serves the same headers, with a dropped
   connection, pings and unrelated messages; step 1b must return the same file.
3. Step 2 cuts them into four jobs; their inputs and journals must have the
   SHA-256 of the first four jobs of the original Mainnet run of 4 Dec 2026.
4. The queue script accepts the manifest.
5. The real Mainnet point of ../demo is taken apart and packed again by step 4;
   the result must be the same file. A context of another height is refused.
"""
from hashlib import blake2b, sha256
import importlib.util
import json
from pathlib import Path
import random
import runpy
import socket
import struct
import sys
import tempfile
import threading

HERE = Path(__file__).resolve().parent
PACKAGE = HERE.parents[1]
HEADERS = PACKAGE / "M2-programs/vectors-source/first-4100-headers.bin"
POINT = HERE.parent / "demo/GrinSight-Mainnet-4134220.gsz"
END_HASH = "00000137f2ee3fcf1f601ae96e3a7c2bcd97e1ee00231dc32086f13ded4e0700"
ORIGINAL_RUN = [   # (input, journal) SHA-256 of b0000..b0003, run of 4 Dec 2026
    ("14dcc9b6ce1398d109bd25e05ed07c28c8d0ca711376c1096955633cd1211def",
     "8b747583f4ae860fea6e20af646acd3e9e50bab78929b285612684b4dcb460ed"),
    ("eaee191766d51c5ff728e96ec5215f33d060652f707f62ef621010bd453100ab",
     "a25f8d1642563e09e0ba068dda26a8a3d53084b580616dba1806ec8a9753db25"),
    ("b8d7ad5abd80476aa19aef9398d8fc72d3d07a604ea9f084c764b8f9001f530c",
     "003370dae60f6a2fabea641e41a8d0cc6315b0bc752d8ba12da82bfd7f5ab5fc"),
    ("1c54f36463cd100afa442922fc42d76a757ec17e515b8331eb22bed916e9b23f",
     "ee0fbf9c1d72e5215635cb09eec65c97ae7368edc4ae2fe780d0a2dfd384c491")
]
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "tools"))


def run(script, *args):
    saved = sys.argv
    sys.argv = [script, *map(str, args)]
    try:
        runpy.run_path(str(HERE / script), run_name="__main__")
    finally:
        sys.argv = saved


def refused(script, *args):
    try:
        run(script, *args)
    except SystemExit as stop:
        return stop.code not in (None, 0)
    return False


def header_id(header):
    return blake2b(header[247:], digest_size=32).digest()


def fake_database(path, headers, prefix):
    order = list(range(len(headers)))
    random.Random(1).shuffle(order)
    pages, at = [bytes(4096)], 0
    while at < len(order):
        page, upper, slots = bytearray(4096), 4096, []
        while at < len(order):
            header = headers[order[at]]
            key = prefix + header_id(header)
            need = 8 + len(key) + len(header)
            need += need & 1
            if upper - need < 16 + 2 * (len(slots) + 1):
                break
            upper -= need
            struct.pack_into("<IHH", page, upper, len(header), 0, len(key))
            page[upper + 8:upper + 8 + len(key)] = key
            page[upper + 8 + len(key):upper + 8 + len(key) + len(header)] = header
            slots.append(upper)
            at += 1
        struct.pack_into("<QHHHH", page, 0, len(pages), 0, 2, 16 + 2 * len(slots), upper)
        for index, slot in enumerate(slots):
            struct.pack_into("<H", page, 16 + 2 * index, slot)
        pages.append(bytes(page))
        if len(pages) % 50 == 0:                       # a branch page, to be skipped
            other = bytearray(random.Random(len(pages)).randbytes(4096))
            struct.pack_into("<QHHHH", other, 0, len(pages), 0, 1, 16, 4096)
            pages.append(bytes(other))
    path.write_bytes(b"".join(pages))


def fake_peer(headers):
    index = {header_id(header): number for number, header in enumerate(headers)}
    server = socket.socket()
    server.bind(("127.0.0.1", 0))
    server.listen(5)

    def exact(conn, count):
        data = b""
        while len(data) < count:
            chunk = conn.recv(count - len(data))
            if not chunk:
                raise OSError
            data += chunk
        return data

    def message(conn, kind, body):
        conn.sendall(b"a=" + struct.pack(">BQ", kind, len(body)) + body)

    def serve(conn, answers):
        try:
            frame = exact(conn, 11)
            exact(conn, struct.unpack(">BQ", frame[2:])[1])
            message(conn, 2, bytes(60) + header_id(headers[0]))
            while True:
                frame = exact(conn, 11)
                kind, length = struct.unpack(">BQ", frame[2:])
                body = exact(conn, length)
                if kind != 7:
                    continue
                if answers == 0:
                    conn.close()
                    return
                answers -= 1
                after = index[body[1:33]]
                batch = headers[after + 1:after + 513]
                message(conn, 3, struct.pack(">QQ", 1, 1))
                message(conn, 8, b"unrelated" * 10)
                message(conn, 9, struct.pack(">H", len(batch)) + b"".join(batch))
        except OSError:
            pass

    def accept():
        first = True
        while True:
            conn, _ = server.accept()
            threading.Thread(target=serve, args=(conn, 3 if first else -1), daemon=True).start()
            first = False

    threading.Thread(target=accept, daemon=True).start()
    return server.getsockname()[1]


def main():
    data = HEADERS.read_bytes()
    headers, at = [], 0
    while at < len(data):
        length = int.from_bytes(data[at:at + 2], "big")
        headers.append(data[at + 2:at + 2 + length])
        at += 2 + length
    wanted = b"".join(len(h).to_bytes(2, "big") + h for h in headers[1:4097])
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        for name, prefix in (("bare", b""), ("prefixed", b"h:")):
            fake_database(work / f"{name}.mdb", headers, prefix)
            run("1-headers-from-node.py", work / f"{name}.mdb", 4096, END_HASH, work / f"{name}.bin")
            assert (work / f"{name}.bin").read_bytes() == wanted, name
        assert refused("1-headers-from-node.py", work / "bare.mdb", 4096, END_HASH[:-2] + "01", work / "no.bin")
        print("PASS 1  headers from an imitated node database, bare and prefixed keys; wrong hash refused")

        import peer
        peer.PORT = fake_peer(headers)
        peer.SEEDS = ()
        run("1b-headers-from-peers.py", 4096, END_HASH, work / "peers.bin", "127.0.0.1")
        assert (work / "peers.bin").read_bytes() == wanted
        assert refused("1b-headers-from-peers.py", 4000, END_HASH, work / "no2.bin", "127.0.0.1")
        print("PASS 2  headers from an imitated peer, with a dropped connection; wrong hash refused")

        run("2-prepare-batches.py", work / "bare.bin", work / "jobs")
        jobs = json.loads((work / "jobs/manifest.json").read_bytes())["jobs"]
        assert [(job["input_sha256"], job["journal_sha256"]) for job in jobs] == ORIGINAL_RUN
        print("PASS 3  four jobs equal the first four jobs of the original Mainnet run")

        spec = importlib.util.spec_from_file_location("queue", HERE.parent / "cluster/run-hf1-queue.py")
        queue = importlib.util.module_from_spec(spec)
        sys.modules["queue_script"] = queue
        spec.loader.exec_module(queue)
        read, _ = queue.read_manifest(work / "jobs/manifest.json")
        assert (len(read), read[0].first, read[-1].last) == (4, 1, 4096)
        print("PASS 4  the queue script accepts the manifest")

        point = POINT.read_bytes()
        length = int.from_bytes(point[8:12], "big")
        container, context = point[12:12 + length], point[12 + length:]
        (work / "journal").write_bytes(container[8:272])
        (work / "receipt").write_bytes(container[272:])
        (work / "context").write_bytes(context)
        run("4-pack-point.py", work / "journal", work / "receipt", work / "context", work / "point")
        assert (work / "point/GrinSight-Mainnet-4134220.gspoint").read_bytes() == point
        assert sha256(point).hexdigest().startswith("5ddc808e")
        (work / "journal-4096").write_bytes(bytes(152) + (work / "jobs/end.state").read_bytes())
        run("4-pack-point.py", work / "journal-4096", work / "receipt", work / "jobs/context.bin", work / "point")
        assert refused("4-pack-point.py", work / "journal", work / "receipt", work / "jobs/context.bin", work / "no")
        print("PASS 5  the Mainnet point is packed back byte for byte; a foreign context is refused")
    print("ALL PASS")


if __name__ == "__main__":
    main()
