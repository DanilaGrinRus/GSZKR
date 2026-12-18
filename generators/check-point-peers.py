"""RFC 96 section 6.4 publication check. Requires a local M4 verifier.

Usage: python3 check-point-peers.py POINT [preferred DNS-discovered IP ...]
Set GSZKR_VERIFY to the built grin-history-verify executable. Additional IPs
only prioritize DNS results. Different seed names and /24s improve diversity
without guaranteeing independent network operators or the global best fork.
"""
import ipaddress
import subprocess
import tempfile
import sys
import importlib.util
import os
from pathlib import Path
import struct
import sys

TOOLS = Path(__file__).resolve().parent.parent / "M3-prover" / "tools"


def load(name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), TOOLS / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def publish(source, preferred):
    need, depth, tries = (int(os.environ.get(k, d)) for k, d in
                          (("NEED", 3), ("DEPTH", 5100), ("TRIES", 12)))
    if not (3 <= need <= 8 and 5100 <= depth <= 100_000 and need <= tries <= 32):
        raise ValueError("minimum 3 sources, 5100 headers; maximum 32 attempts")
    exe = os.environ.get("GSZKR_VERIFY", "grin-history-verify")
    peer, ep = load("peer"), load("extend-point")
    # Every subprocess sees the same bounded, private copy.
    with source.open("rb") as f:
        raw = f.read(3 * 1024 * 1024 + 1)
    if len(raw) > 3 * 1024 * 1024 or not raw.startswith(b"GRINPT1\0"):
        raise ValueError("expected a bounded Mainnet point")
    with tempfile.TemporaryDirectory() as d:
        pointfile = Path(d) / "point.gsz"
        pointfile.write_bytes(raw)
        subprocess.run([exe, pointfile], check=True, timeout=60)
        journal, _, peaks, frames = ep.read_point(raw)
        for header in frames:
            ep.model.append(header, peaks)
        tip = frames[-1]
        if ep.model.summary(frames[-62:], peaks) != journal[-112:]:
            raise ValueError("context mismatch")
        point = {"genesis": journal[48:80], "height": ep.model.number(tip, 2),
                 "total_work": ep.model.number(tip, 226), "header_hash": ep.model.header_id(tip),
                 "peaks": list(peaks)}
        seeds, prefixes, seen = set(), set(), set()
        for seed, ip in peer.publication_sources(preferred):
            prefix = ipaddress.ip_network(ip + "/24", strict=False)
            if ip in seen or seed in seeds or prefix in prefixes:
                continue
            if len(seen) >= tries:
                break
            seen.add(ip)
            try:
                headers = peer.download(ip, point, None, depth)
                payload = b"".join(struct.pack(">H", len(h)) + h for h in headers)
                result = subprocess.run([exe, pointfile, "--follow", str(depth)],
                                        input=payload, stdout=subprocess.PIPE,
                                        timeout=240, check=True)
                expected = "VALID continuation {} {}".format(
                    point["height"] + depth, ep.model.number(headers[-1], 226))
                if result.stdout.decode().strip() != expected:
                    raise ValueError("verifier did not confirm the continuation")
            except (OSError, ValueError, struct.error, subprocess.SubprocessError) as e:
                print(seed, ip, "rejected", e)
                continue
            print(seed, ip, expected)
            seeds.add(seed)
            prefixes.add(prefix)
            if len(seeds) == need:
                print("PASS", need, "seed names and network prefixes")
                return
        raise ValueError("insufficient independent validated continuations")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    try:
        publish(Path(sys.argv[1]), sys.argv[2:])
    except (OSError, ValueError, subprocess.SubprocessError) as e:
        raise SystemExit("FAIL: " + str(e))
