"""One local Grin history proof. Run as python3 -I -B engine.py N auto|cuda|cpu bundled|custom|genesis."""
import ctypes
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import platform
import re
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import time
import zipfile

START = time.monotonic()
JOB = Path.cwd()
IMAGE = "8a6b7979c2d26e891a41c7fed254e5785f6421e21c406496266e7b4e7c277cf7"
BASE = "demo/GrinSight-Mainnet-4134220.gsz"
GENESIS = "M2-programs/Source/research-genesis-receipt/guest/src/mainnet-genesis.bin"
STATE = "M2-programs/Source/header-proof-bench/guest/src/history-genesis-state.bin"
GENESIS_HASH = "40adad0aec27797b48840aa9e00472015c21baea118ce7a2ff1a82c0f8f5bf82"
# Only endpoint hashes from the independent M2 test vector. No downloadable
# header or proof is substituted for any part of the requested history.
ANCHORS = {
    62: "00000aae555da4eab5a955eaf4b9ac3ca9bd9daccdaad018db2c623b0d9b2215",
    64: "0000259dfbf81efb2a8af86e4bc2f7f4b4fd49567e1fbcaa43cf2a83a09cae29",
    80: "000012384fbf6aa2046e1e7b85021ed82081a7e3744891b9b6d7ea83a5b85db3",
    96: "00000ab61a8daf2c84f69b9260d12fc14c6a60d16750438440f9787353863c99",
    128:"000022c62104fb7e787c8c2bf17d0f122574cc70f84ace0b9510773b40630932",
    256:"00001487b438da8f1d6db287b4bdeff1b2d972f851133dd9edc152cc93d0d134",
}
PINS = {
    "tools/make-vectors.py": "b27ba6dd38c10724892594d3a4352f9ef7afa340343503b5d0a8d05d8e7b1da5",
    "tools/extend-point.py": "2a6494945240aeade5448968d4b8fff28d271553d7712b12af7a753b543112ec",
    "tools/peer.py": "6f878c65fa0cadc6f33f143509619b037c4e66c42cc8940be888bd5c7ad49a0e",
    "from-scratch/2-prepare-batches.py": "1b2ac09361147d977ef4a036423cc597878ec5c8129693d9375934a1afb4907a",
    "from-scratch/common.py": "8cdd6adec9d546802c67cef922ff32ed0a297e23fb0304f83875c78702e27380",
    "from-scratch/4-pack-point.py": "5f107525fa65526971a8f03fa77bfbaf88c6d07ea1a7560191217cf8b4cdef82",

    GENESIS:"af180438aa09aa4071e84ea8428eec07d439ea0354e712874ba22b403e9616aa",
    STATE:"2196ec5231e3a3c3a46b874404050d651426f8086cf608cbaa5a7e3bfbc5eed5",
    "extend":"94eef028494ee902129bc17477c1cd51fdb1bddd16b59a7e1f39859c649b9b7e",
    "batch.elf":"c1b91cdc63dfe5bc7a4996203ea7d6147303801a9066d6838680c65a672b4fed",
    "join.elf":"fd34beb683b2a38b3a91bda49ec575dca0a69b545d9c34b47bed1b05ae73760b",
    "verify":"43e7cb7065a37e168d60b5d054e4dc1a0a7484f6454e8e106d092120f0fadcc7",
    "cuda":"3ee66339a85fc0826621bc808a672fcc84b3057f1607f7a417444b7eec169bcd",
    "cpu":"e4ed98d4986751c9b8806726cb22985ac999558aba7eb924ffd342385e91cc6a",
    BASE:"5ddc808eaef69753f9ee217b7cf71b142451db938dc7b9f39fedd4fbb8f1c7dc",
}
TOOLS = ["tools/make-vectors.py","tools/extend-point.py","tools/peer.py","from-scratch/2-prepare-batches.py",
         "from-scratch/common.py","from-scratch/4-pack-point.py"]
stage = "environment"

def sha(data):
    return hashlib.sha256(data).hexdigest()

def event(name, **values):
    global stage
    stage = name
    print(json.dumps(dict(event=name, ms=round((time.monotonic()-START)*1000),**values)),flush=True)

def guard():
    if not JOB.is_dir() or (JOB/"cancel").exists():
        raise InterruptedError("cancelled")

def cuda89():
    try:
        driver=ctypes.CDLL("libcuda.so.1")
        major,minor=ctypes.c_int(),ctypes.c_int()
        return (driver.cuInit(0)==0 and
                driver.cuDeviceComputeCapability(ctypes.byref(major),ctypes.byref(minor),0)==0
                and (major.value,minor.value)==(8,9))
    except (OSError,AttributeError):
        return False

def run(cmd,cwd=None,limit=120):
    guard()
    started=time.monotonic()
    with tempfile.TemporaryFile() as log:
        p=subprocess.Popen([str(s) for s in cmd],cwd=cwd,stdin=subprocess.DEVNULL,
                           stdout=log,stderr=subprocess.STDOUT,start_new_session=True)
        try:
            while p.poll() is None:
                guard()
                if time.monotonic()-started>limit:
                    raise TimeoutError("time limit")
                time.sleep(.15)
        finally:
            if p.poll() is None:
                try:
                    os.killpg(p.pid,signal.SIGKILL)
                except ProcessLookupError:
                    pass
                p.wait()
        guard()
        log.seek(0)
        output=log.read(16384).decode("utf8","replace")
        if p.returncode:
            raise RuntimeError(output[-700:] or ("process returned %d" % p.returncode))
        return output

def verified(path):
    report=run(["./verify",path])
    values=dict(line.split(None,1) for line in report.splitlines() if len(line.split(None,1))==2)
    if values.get("VALID")!="point (receipt + context)" or values.get("image_id")!=IMAGE:
        raise ValueError("invalid verifier response")
    height=int(values["height"])
    if height<62:
        raise ValueError("node requires height >=62")
    return height,values["header_hash"],values["header_mmr_root"]

def module(path):
    spec=importlib.util.spec_from_file_location("gszmodule",path)
    obj=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(obj)
    return obj

def initial(model):
    genesis=Path(GENESIS).read_bytes()
    peaks=[]
    model.append(genesis,peaks)
    if (model.number(genesis,2)!=0 or model.header_id(genesis).hex()!=GENESIS_HASH
            or model.summary([genesis],peaks)!=Path(STATE).read_bytes()):
        raise ValueError("Mainnet genesis mismatch")
    return genesis,peaks

def fetch():
    # Runs in a time-limited child in the same private directory.
    import concurrent.futures as futures
    import ipaddress
    peer=module("M3-prover/tools/peer.py")
    scratch=sys.argv[3]=="genesis"
    if scratch:
        tip,peaks=initial(peer.model)
    else:
        ep=module("M3-prover/tools/extend-point.py")
        journal,_,peaks,frames=ep.read_point(Path("base.gsz").read_bytes())
        if journal[48:80].hex()!=GENESIS_HASH:
            raise ValueError("unexpected genesis")
        for frame in frames:
            ep.model.append(frame,peaks)
        tip=frames[-1]
    point={"genesis":bytes.fromhex(GENESIS_HASH),"height":peer.model.number(tip,2),
           "header_hash":peer.model.header_id(tip),"total_work":peer.model.number(tip,226),"peaks":peaks}
    count=int(sys.argv[2])
    pool=futures.ThreadPoolExecutor(max_workers=4)
    jobs=[]
    for ip in peer.peers():
        if ipaddress.ip_address(ip).is_global and not ipaddress.ip_address(ip).is_multicast:
            jobs.append(pool.submit(peer.download,ip,point,{},count))
        if len(jobs)>=20:
            break
    for job in futures.as_completed(jobs):
        try:
            headers=job.result()
            if scratch and peer.model.header_id(headers[-1]).hex()!=ANCHORS[count]:
                continue
        except (OSError,ValueError,IndexError):
            continue
        Path("new.bin").write_bytes(b"".join(struct.pack(">H",len(h))+h for h in headers))
        # No more network traffic or waiting for stalled sockets once the file is closed.
        os._exit(0)
    raise RuntimeError("no peers returned a linked segment")

def prepare_genesis(count):
    # Two nonempty leaves are mandatory for the pinned recursive guest.
    # Use the GSZKR planner unchanged and require their full 112-byte states to meet.
    run([sys.executable,"-B","M3-prover/from-scratch/2-prepare-batches.py",
         "new.bin","plan",count//2])
    plan=Path("plan")
    left=(plan/"b0000.expected").read_bytes()
    right=(plan/"b0001.expected").read_bytes()
    if (len(left)!=232 or len(right)!=232 or left[:8]!=b"GRINX01\0" or right[:8]!=left[:8]
            or left[8:120]!=Path(STATE).read_bytes() or left[120:]!=right[8:120]
            or int.from_bytes(left[120:128],"big")!=count//2
            or int.from_bytes(right[120:128],"big")!=count
            or right[128:160].hex()!=ANCHORS[count] or (plan/"b0002.expected").exists()):
        raise ValueError("genesis jobs do not form the expected continuous history")
    (plan/"step-0000.expected").write_bytes(b"GRINR01\0"+bytes.fromhex(IMAGE)+left[8:120]+right[120:])
    (plan/"context.bin").rename(plan/"new-context.bin")

def make(root,count,device,base):
    os.chdir(root)
    os.umask(0o077)
    os.environ.clear()
    os.environ.update(PATH="/usr/bin:/bin",HOME=str(root),TMPDIR=str(root),
        LD_LIBRARY_PATH="/usr/lib/wsl/lib",RAYON_NUM_THREADS=str(min(12,os.cpu_count() or 1)),
        RISC0_SERVER_PATH=str(root/"r0vm"),LC_ALL="C.UTF-8")
    event("environment",glibc=platform.libc_ver()[1])
    if platform.machine()!="x86_64" or sys.version_info<(3,9):
        raise ValueError("x86-64 Python 3.9+ required")
    if device!="cpu":
        available=cuda89()
        if device=="cuda" and not available:
            raise ValueError("CUDA sm_89 unavailable")
        device="cuda" if available else "cpu"
    scratch=base=="genesis"
    event("device",device=device,count=count,source="peers",r0vm_sha256=PINS[device])
    if shutil.disk_usage(root).free<1024**3:
        raise ValueError("low disk space")
    with zipfile.ZipFile(JOB/"tools.zip") as z:
        inputs=[GENESIS,STATE] if scratch else ([BASE] if base=="bundled" else [])
        for name in [device,"extend","verify","batch.elf","join.elf"]+inputs+TOOLS:
            guard()
            path=Path("r0vm" if name==device else name)
            if name in TOOLS:
                path=Path("M3-prover")/path
            path.parent.mkdir(exist_ok=True,parents=True)
            limit = 2 * 1024 * 1024 if name in TOOLS else 155000000
            if name not in PINS or z.getinfo(name).file_size > limit:
                raise ValueError("unknown or oversize payload")
            digest = hashlib.sha256()
            with z.open(name) as src,path.open("xb") as dst:
                left = limit
                while True:
                    chunk = src.read(min(left+1, 1024*1024))
                    if not chunk:
                        break
                    if len(chunk) > left:
                        raise ValueError("oversize payload")
                    left -= len(chunk)
                    digest.update(chunk)
                    dst.write(chunk)
            if digest.hexdigest() != PINS[name]:
                raise ValueError("checksum mismatch "+name)
            if name in (device,"extend","verify"):
                path.chmod(0o700)
    if "3.1.0" not in run(["./r0vm","--version"]):
        raise ValueError("r0vm version mismatch")
    event("checking")
    common=module("M3-prover/from-scratch/common.py")
    if scratch:
        original,_=initial(common.model)
        h,bh=0,GENESIS_HASH
    else:
        with (JOB/"input.gsz" if base=="custom" else Path(BASE)).open("rb") as src:
            original=src.read(3*1024*1024+1)
        if len(original)>3*1024*1024:
            raise ValueError("oversize input")
        Path("base.gsz").write_bytes(original)
        h,bh,_=verified("base.gsz")
    event("base",height=h,hash=bh,sha256=sha(original),target=h+count,mode=base)
    event("fetch",first=h+1,last=h+count,source="Grin Mainnet P2P")
    fetch_start=time.monotonic()
    run([sys.executable,"-I","-B",JOB/"engine.py","fetch",count,base],limit=65)
    fetch_ms=round((time.monotonic()-fetch_start)*1000)
    raw=Path("new.bin").read_bytes()
    frames=list(common.frames(io.BytesIO(raw)))
    if len(frames)!=count or frames[0][18:50].hex()!=bh:
        raise ValueError("unexpected header range")
    expected=common.model.header_id(frames[-1]).hex()
    if scratch:
        if expected!=ANCHORS[count]:
            raise ValueError("Mainnet endpoint mismatch")
        prepare_genesis(count)
    else:
        run([sys.executable,"-I","-B","M3-prover/tools/extend-point.py","base.gsz","new.bin","plan","64"])
    event("headers",first=h+1,last=h+count,sha256=sha(raw),hash=expected,
          source="Grin Mainnet P2P",count=len(frames),bytes=len(raw),fetch_ms=fetch_ms)
    # Execute data-independent argument vectors, never the generated shell file.
    extend=root/"extend"
    batch=root/"batch.elf"
    join=root/"join.elf"
    proof_start=time.monotonic()
    jobs=["b0000","b0001"] if scratch else ["leaf-0000"]
    for idx,name in enumerate(jobs,1):
        first=(idx-1)*(count//len(jobs))+h+1
        last=idx*(count//len(jobs))+h
        event("batch",part=idx,parts=len(jobs),first=first,last=last)
        run([extend,"batch",batch,name+".input",name+".expected",name],"plan",43200)
        event("leaf_done",part=idx,first=first,last=last,
              receipt_sha256=sha((Path("plan")/name/"history.receipt").read_bytes()))
    leaf_ms=round((time.monotonic()-proof_start)*1000)
    event("join",leaf_ms=leaf_ms)
    left=["b0000.expected","b0000/history.receipt"] if scratch else ["previous.journal","previous.receipt"]
    right=jobs[-1]
    run([extend,"history-join",join,batch,*left,right+".expected",
         right+"/history.receipt","step-0000.expected","step-0000"],"plan",3600)
    proof_ms=round((time.monotonic()-proof_start)*1000)
    event("verify",proof_ms=proof_ms)
    run([extend,"verify-history",join,"step-0000.expected","step-0000/history.receipt",h+count],"plan")
    run([sys.executable,"-B","M3-prover/from-scratch/4-pack-point.py","plan/step-0000.expected",
         "plan/step-0000/history.receipt","plan/new-context.bin","out"])
    artifact=Path("out")/("GrinSight-Mainnet-%d.gspoint"%(h+count))
    end,digest,mmr=verified(artifact)
    if end!=h+count or digest!=expected:
        raise ValueError("endpoint mismatch")
    data=artifact.read_bytes()
    guard()
    with (JOB/"result.gspoint").open("xb") as dst:
        dst.write(data)
    event("result",height=end,hash=digest,root=mmr,sha256=sha(data),size=len(data),
          proof_ms=proof_ms,image=IMAGE)

def main():
    if len(sys.argv)==4 and sys.argv[1]=="fetch":
        fetch()
    n,dev,base=sys.argv[1:]
    if (dev not in ("auto","cuda","cpu") or base not in ("custom","bundled","genesis")
            or not (int(n) in ANCHORS if base=="genesis" else 1<=int(n)<=64)):
        raise ValueError("bad arguments")
    with tempfile.TemporaryDirectory(prefix="gszkr-make-",dir="/tmp") as tmp:
        try:
            make(Path(tmp),int(n),dev,base)
        finally:
            os.chdir("/")

if __name__=="__main__":
    try:
        main()
    except InterruptedError:
        event("cancelled")
        sys.exit(3)
    except Exception as ex:
        event("failure",stage=stage,detail=str(ex)[-700:])
        sys.exit(1)
