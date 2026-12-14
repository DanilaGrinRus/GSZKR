"""No proving. Run with a package directory and optionally --network."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(sys.argv[1]).resolve()
exe = root/("GSZKR-Point-Maker.exe" if os.name=="nt" else "GSZKR-Point-Maker")
with tempfile.TemporaryDirectory() as tmp:
    out = Path(tmp)/"no points"
    def run(action,scope="headers+kernels",ok=False):
        p = subprocess.run([exe,"--json",out,action,"cpu","local","--scope="+scope],
                           capture_output=True,timeout=65)
        rows = [json.loads(s) for s in p.stdout.splitlines() if s.startswith(b"{")]
        assert (p.returncode==0)==ok,(action,p.returncode,rows)
        assert not out.exists()
        assert not any(e["event"] in ("fetch","batch","saved","kernel_batch") for e in rows)
        print("PASS",scope,action)
        return rows

    for value in ("-1","0","61","62","999999999999999999999","abc",""):
        run("--height="+value)
    for mode in ("headers","kernels"):
        run("--height=257",mode)
    if "--network" in sys.argv:
        rows = run("tip",ok=True)
        tip, = [r for r in rows if r["event"]=="tip"]
        mid = tip["height"]
        samples = tip["samples"]
        assert tip["peers"]==len(samples)>=3
        assert sorted(samples)[len(samples)//2]==mid==tip["target"]+5100
        assert sum(abs(x-mid)<=3 for x in samples)>=max(3,len(samples)//2+1)
        bad = run("--height=999999999")
        assert any(e["event"]=="failure" and e["stage"]=="target" and
                   "above reported" in e["detail"] for e in bad),bad
        print("Mainnet",mid,"recommended",mid-5100)
