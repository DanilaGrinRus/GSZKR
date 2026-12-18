"""Optional online integration test for a single Mainnet block on Windows CUDA.
Provide a Windows kit and the 4149903 directory from the public evidence.
Proof service binds to loopback only. Existing Grin peers supply public block data.
"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading

from test_boundary import A_HASH, V2, be, call, outputs, require, sha, subtree


def run(kit, source, work):
    worker = kit.resolve()/"runtime"/"cuda.exe"
    shutil.copytree(source, work/"4149903")
    n = 9444543
    old = work/"4149903"/"GrinSight-Mainnet-4149903.gsrpoint"
    cmd = [worker, "--node", "run", "cuda", work, "127.0.0.1:0", "4149904"]
    with subprocess.Popen(cmd, stdout=subprocess.PIPE, encoding="utf8") as proc:
        timer = threading.Timer(480, proc.terminate)
        timer.start()
        try:
            for line in proc.stdout:
                msg = json.loads(line)
                kind = msg["event"]
                msg.pop("folder", None)
                print(json.dumps(msg, ensure_ascii=False), flush=True)
                if kind == "verified" and msg["height"] == 4149903:
                    require(msg["leaves"] == n, "initial count")
                    ctx = sha(b"GSZKR/Mainnet/M6-boundary/1" + be(4149903)
                              + bytes.fromhex(msg["hash"]) + sha(old.read_bytes())
                              + be(4152240) + A_HASH + be(9447394))
                    args = ctx + be(n) + (be(n-1)+be(n+1))*2
                if kind == "serving":
                    require(msg["height"] == 4149903 and msg["boundary"], "initial generation")
                    ip, port = msg["listen"].split(":")
                    addr = (ip, int(port))
                    previous = call(addr, V2+b"\x01")[8:40]
                    stale = V2+b"\x62"+previous+args
                    require(len(stale) == 111 and not call(addr, stale), "premature witness")
                    print("PASS no right sibling before the update", flush=True)
                if kind == "published":
                    require(msg["height"] == 4149904 and msg["serving"], "new generation")
                    current = call(addr, V2+b"\x01")[8:40]
                    require(current != previous and not call(addr, stale), "old catalog")
                    req = V2+b"\x62"+current+args
                    rows = outputs((work/"4149904"/"changes.bin").read_bytes())
                    witness = b"".join(subtree(rows, j, n, 1) for j in range(2))
                    require(call(addr, req) == V2+b"\xe2"+sha(req)+witness, "updated witness")
                    print("PASS same listener, old ID declined, newly completed sibling", sha(witness).hex())
                    return
                if kind in ("retrying", "failure"):
                    break
            raise RuntimeError("no new generation")
        finally:
            timer.cancel()
            proc.terminate()
            proc.wait(timeout=10)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("kit", type=Path)
    ap.add_argument("generation_directory", type=Path)
    ap.add_argument("--work", type=Path)
    args = ap.parse_args()
    with tempfile.TemporaryDirectory() as td:
        run(args.kit, args.generation_directory, args.work or Path(td))
