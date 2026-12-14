"""Offline tests for the genesis path. The application never embeds this test vector."""
import io
import json
import os
from pathlib import Path
import sys
import tempfile
from unittest.mock import patch
import zipfile
import engine

root=Path(__file__).resolve().parent.parent
common=engine.module(root/"M3-prover/from-scratch/common.py")
reference=root/"M2-programs/vectors-source/first-4100-headers.bin"
headers=list(common.frames(io.BytesIO(reference.read_bytes())))

def wire(items):
    return b"".join(len(item).to_bytes(2,"big")+item for item in items)

def reject(action):
    try:
        action()
    except (RuntimeError,ValueError):
        return
    raise AssertionError("an invalid history was accepted")

def test(payload):
    cwd=Path.cwd()
    for height,anchor in engine.ANCHORS.items():
        assert anchor==common.model.header_id(headers[height]).hex()==headers[height+1][18:50].hex()
        with tempfile.TemporaryDirectory() as d:
            try:
                os.chdir(d)
                with zipfile.ZipFile(payload) as z:
                    for n in engine.TOOLS+[engine.GENESIS,engine.STATE]:
                        path=Path("M3-prover")/n if n in engine.TOOLS else Path(n)
                        path.parent.mkdir(parents=True,exist_ok=True)
                        path.write_bytes(z.read(n))
                assert not Path(engine.BASE).exists() and not Path("base.gsz").exists()
                assert engine.initial(common.model)[0]==headers[0]
                data=wire(headers[1:height+1])
                fresh=Path("new.bin")
                fresh.write_bytes(data)
                engine.prepare_genesis(height)
                plan=Path("plan")
                manifest=json.loads((plan/"manifest.json").read_text("utf8"))
                assert [(j["first"],j["last"]) for j in manifest["jobs"]]==[(1,height//2),(height//2+1,height)]
                for j in manifest["jobs"]:
                    for k in ("input","journal"):
                        assert engine.sha((plan/j[k]).read_bytes())==j[k+"_sha256"]
                journal=(plan/"step-0000.expected").read_bytes()
                assert journal==b"GRINR01\0"+bytes.fromhex(engine.IMAGE)+Path(engine.STATE).read_bytes()+(plan/"end.state").read_bytes()
                assert journal[160:192].hex()==anchor and journal[200:232]==headers[height+1][50:82]
                ctx=(plan/"new-context.bin").read_bytes()
                assert ctx[:8]==b"GRINCTX1" and ctx[9]==62 and ctx.endswith(wire(headers[height-61:height+1]))
                print("PASS",height,engine.sha(data))
                if height==62:
                    for bad in [data[:-1],wire(headers[2:63]),data[:52]+bytes(32)+data[84:]]:
                        fresh.write_bytes(bad)
                        reject(lambda:engine.prepare_genesis(height))
                    fresh.write_bytes(data)
                    with patch.object(engine,"run"):
                        p=plan/"b0001.expected"
                        original=p.read_bytes()
                        for pos in (20,128):
                            altered=bytearray(original)
                            altered[pos]^=1
                            p.write_bytes(altered)
                            reject(lambda:engine.prepare_genesis(height))
                    Path(engine.STATE).write_bytes(bytes(112))
                    reject(lambda:engine.initial(common.model))
                    print("PASS malformed, missing, wrong MMR, mismatched join, endpoint and genesis")
            finally:
                os.chdir(cwd)

if __name__=="__main__":
    test(Path(sys.argv[1]).resolve())
