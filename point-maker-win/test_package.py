"""Windows and Linux bundle rejection tests. No generation or network required."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import shutil

parser=argparse.ArgumentParser()
parser.add_argument("exe",type=Path)

a=parser.parse_args()
exe=a.exe.resolve()
windows=os.name=="nt"
root=Path(__file__).resolve().parents[1]
base=root/"M3-prover/demo/GrinSight-Mainnet-4134220.gsz"
raw=(root/"M3-prover/demo/mainnet-extension/headers-after-4134220-64.bin").read_bytes()

def sha(data):
    return hashlib.sha256(data).hexdigest()

def execute(folder,count,device,mode,code,point=None):
    args=[exe,"--json",folder,str(count),device,mode]
    if point is not None:
        args.append(point)
    task=subprocess.run(args,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=900)
    events=[json.loads(s) for s in task.stdout.splitlines() if s.strip()]
    assert task.returncode==code,(task.returncode,task.stdout[-1200:],task.stderr)
    return {e["event"]:e for e in events}

def reject(folder,case,data,expected_stage):
    folder.mkdir()
    f=folder/"Вход с пробелами.gspoint"
    f.write_bytes(data)
    ev=execute(folder,1,"cpu","live",1,f)
    assert (not windows or ev["finish"]["phase"]==expected_stage) and "saved" not in ev
    assert "fetch" not in ev and "batch" not in ev and "node" not in ev
    assert list(folder.iterdir())==[f] and f.read_bytes()==data
    print("PASS",case,flush=True)

with tempfile.TemporaryDirectory(prefix="maker-test-") as test:
    d=Path(test)
    for n in (0,65):
        assert not execute(d,n,"auto","local",64 if windows else 1).get("fetch")
    print("PASS count 0 and 65 rejected",flush=True)
    for n in (0,1,61,63,65,255,257):
        assert not execute(d,n,"cpu","live",64 if windows else 1,"--genesis").get("fetch")
    assert not execute(d,62,"invalid","live",64 if windows else 1,"--genesis").get("fetch")
    print("PASS invalid genesis heights and device rejected",flush=True)
    reject(d/"size","oversize",bytes(3*1024*1024+1),"input")
    reject(d/"empty","empty",b"","input")
    for case,idx in [("proof",30000),("context",-10)]:
        b=bytearray(base.read_bytes())
        b[idx]^=1
        reject(d/case,"damaged "+case,b,"checking")
    reject(d/"short","truncated",base.read_bytes()[:-1],"checking")


    candidate=d/"Copy of package"
    candidate.mkdir()
    for name in ("data","runtime"):
        shutil.copytree(exe.parent/name,candidate/name)
    shutil.copy2(exe,candidate/exe.name)
    exe=candidate/exe.name
    for name in ("data/batch.elf","runtime/cpu.exe" if windows else "runtime/point-worker","runtime/check.exe" if windows else "runtime/check"):
        test_file=candidate/name
        with test_file.open("ab") as stream:
            stream.write(b"corrupt")
        ev=execute(d,1,"cpu","live",1)
        assert (not windows or ev["finish"]["phase"]=="runtime") and "environment" not in ev and "fetch" not in ev
        shutil.copyfile(a.exe.resolve().parent/name,test_file)
        print("PASS refused changed",name)
    # Genesis must not accept the input from an extension when the mode is invalid.
    assert not execute(d,1,"cpu","live",64 if windows else 1,"--genesis").get("fetch")
