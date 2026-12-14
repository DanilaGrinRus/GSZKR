"""Offline package checks for both platforms. No proving, no network or wallets."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

root = Path(sys.argv[1]).resolve()
launcher = root / ("GSZKR-Point-Maker.exe" if os.name == "nt" else "GSZKR-Point-Maker")
kernel = root / "data/base62.gskpoint"
history = root / "data/base62.gspoint"

def run(folder, scope, case, success, point=None):
    args = [launcher, "--json", folder/"no-output", "check", "cpu", "local", "--scope="+scope]
    if point:
        args.append(point)
    proc = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=45)
    events = [json.loads(s) for s in proc.stdout.splitlines() if s.startswith(b"{")]
    assert events, (case,proc.stderr)
    names = [ev["event"] for ev in events]
    assert not ({"fetch","headers","batch","kernel_input","saved","node_waiting","node_successor"} & set(names))
    assert not (folder/"no-output").exists()
    assert proc.returncode == (0 if success else 1), (case,proc.returncode,events)
    assert ("kernel_verified" in names) == (success and scope!="headers")
    if success and scope!="kernels":
        node = events[names.index("node_started")]
        proof = events[names.index("node_proof")]
        assert node["height"] == proof["height"] == (4134220 if scope=="headers" and not point else 62)
        assert node["peers"] == 0 and node["hash"] == proof["hash"]
        assert events[names.index("node_done")]["status"] == "offline"
        assert "node_successor" not in names and "node_waiting" not in names
    if scope=="kernels" or not success:
        assert "node_started" not in names
    if success and scope!="headers":
        ev = events[names.index("kernel_verified")]
        assert ev["height"] == 62 and ev["count"] == 63
        assert ev["paired"] == (scope=="headers+kernels")
        assert ev["root"] == "79d1fd3745a12f961ec294d9f5c6fdf6c18762fe4efbe76b3b4ca8b493688754"
    print("PASS",case)

with TemporaryDirectory(prefix="GSZKR validation ") as tmp:
    d = Path(tmp)
    hp = d/"input point.gspoint"
    kp = d/"input point.gskpoint"
    shutil.copyfile(history,hp)
    shutil.copyfile(kernel,kp)
    run(d,"headers","built-in header point",True)
    run(d,"headers","custom header point",True,hp)
    run(d,"headers","kernel passed as history",False,kp)
    run(d,"kernels","built-in kernel point",True)
    run(d,"headers+kernels","built-in pair",True)
    run(d,"headers+kernels","custom pair",True,hp)
    raw = kernel.read_bytes()
    for name,off in [("tag",1),("image",28),("root",173),("excess",205),("receipt",10000),("peaks",-1)]:
        bad = bytearray(raw)
        bad[off] ^= 1
        kp.write_bytes(bad)
        run(d,"headers+kernels","changed "+name,False,hp)
    length = int.from_bytes(raw[8:12],"big")
    kp.write_bytes(raw[:8]+(length+1).to_bytes(4,"big")+raw[12:12+length]+b"\0"+raw[12+length:])
    run(d,"kernels","trailing receipt byte",False,kp)
    kp.write_bytes(raw[:-1])
    run(d,"kernels","truncated file",False,kp)
    kp.unlink()
    run(d,"headers+kernels","missing sibling",False,hp)
    shutil.copyfile(kernel,kp)
    shutil.copyfile(root/"data/GrinSight-Mainnet-4134220.gsz",hp)
    run(d,"headers+kernels","two valid points at different heights",False,hp)
    run(d,"kernels","valid kernel point independent of history",True,kp)
    bad = bytearray(history.read_bytes())
    bad[-12] ^= 1
    hp.write_bytes(bad)
    run(d,"headers+kernels","changed header context",False,hp)
    run(d,"headers","changed header context",False,hp)
    hp.write_bytes(history.read_bytes()[:-1])
    run(d,"headers","truncated history",False,hp)
