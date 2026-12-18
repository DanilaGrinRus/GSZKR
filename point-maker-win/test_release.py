"""Offline 0.4.7 acceptance. Pass the kit folder and a migrated .gsz from evidence."""
import argparse
import importlib.util
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def check_sources():
    dirs = ["M4-verifier/Source/chain/history-verify", "M5-kernel-proof/Source/verify",
            "M6-rangeproof-proof/Source/verify", "M5-kernel-proof/Source/host",
            "M6-rangeproof-proof/Source/host", "M2-programs/Source/header-proof-bench/host"]
    assert len({(ROOT / d / "src/succinct.rs").read_bytes() for d in dirs}) == 1
    spec = importlib.util.spec_from_file_location("engine", ROOT / "point-maker/engine.py")
    engine = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(engine)
    assert len(engine.TOOLS) == 6
    for name in engine.TOOLS:
        assert hashlib.sha256((ROOT / "M3-prover" / name).read_bytes()).hexdigest() == engine.PINS[name]
    print("PASS identical decoders and all six tool pins")


def run(kit, evidence):
    def invoke(exe, *args, ok=True, data=None):
        binary = kit / "runtime" / (exe + (".exe" if os.name == "nt" else ""))
        p = subprocess.run([binary, *args], input=data, capture_output=True, timeout=45)
        assert p.returncode == (0 if ok else 1), (exe, args, p.returncode, p.stderr[:200], p.stdout[:200])
        return p.stdout

    worker = "cpu" if os.name == "nt" else "point-worker"
    for stem in (kit / "data/node/base", evidence):
        invoke(worker, "--node", "check", stem)
        for ext, exe in [(".gsz", "verify"), (".gskpoint", "verify-kernels"), (".gsrpoint", "verify-ranges")]:
            src = stem.with_suffix(ext)
            assert invoke(exe, src).startswith(b"VALID")
            buf = src.read_bytes()
            size = int.from_bytes(buf[8:12], "big")
            container = buf[12:12 + size]
            with tempfile.TemporaryDirectory() as tmp:
                path = Path(tmp) / "receipt"
                path.write_bytes(container)
                assert invoke(exe, path).startswith(b"VALID")
                for incomplete in (container[:-1], container + b"\x00"):
                    path.write_bytes(incomplete)
                    invoke(exe, path, ok=False)
            print("PASS", src.name, "point, receipt, truncation and exact EOF")
    invoke("verify-kernels", kit / "data/base62.gskpoint")
    demo = ROOT / "M3-prover/demo"
    point = demo / "GrinSight-Mainnet-4134220.gsz"
    follow = (demo / "mainnet-extension/headers-after-4134220-64.bin").read_bytes()
    assert invoke("verify", point, "--follow", "64", data=follow).strip() == b"VALID continuation 4134284 2379609486936406"
    invoke("verify", point, "--follow", "64", data=follow[:-1], ok=False)
    invoke("verify", point, "--follow", "63", data=follow, ok=False)
    print("PASS native continuation, count, truncation and EOF")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("kit", type=Path)
    parser.add_argument("point", type=Path)
    a = parser.parse_args()
    check_sources()
    run(a.kit.resolve(), a.point.resolve())
