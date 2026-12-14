"""Match a live Point Maker run to independent GSZKR headers and its saved point.
Checks consistency only. For cryptographic verification run Point Check on the .gspoint.
"""
from pathlib import Path
import hashlib
import io
import json
import sys
import ipaddress
root=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(root/"point-maker"))
import engine
from test_genesis import common,headers,wire

def header_hash(header):
    return hashlib.blake2b(header[247:],digest_size=32).hexdigest()

def check_traffic(fetch):
    # The proof input uses a two-byte length prefix per header. These
    # prefixes are local, and must not inflate the network payload counter.
    t=fetch['traffic']
    assert t["scope"]=="header_fetch" and t["complete"] is True
    assert 0<t['header_bytes']==fetch['bytes']-2*fetch['count']
    assert 1<=len(t['connections'])<=24
    for row in t["connections"]:
        ip,port=row["peer"].rsplit(":",1)
        assert ipaddress.IPv4Address(ip).is_global and port=="3414"
        assert row["complete"] and row["received_bytes"]>=0 and row["sent_bytes"]>=0
    selected,=[r for r in t["connections"] if r["selected"]]
    assert fetch["peer"]==selected["peer"]
    for k in ["received_bytes","sent_bytes"]:
        assert t[k]==selected[k] and t["all_"+k]==sum(c[k] for c in t["connections"])
    assert t["total_bytes"]==t["received_bytes"]+t["sent_bytes"]
    assert t["all_bytes"]==t["all_received_bytes"]+t["all_sent_bytes"]>=t["total_bytes"]
    assert t["received_bytes"]>=t["header_bytes"]+11+56+11+2 and t["sent_bytes"]>=44
    print("PASS P2P",fetch["first"],fetch["last"],fetch["peer"],t["header_bytes"],t["total_bytes"],t["all_bytes"])

def check(path,traffic_required=False):
    log=json.loads(path.read_text(encoding="utf8"))
    ev={r["event"]:r for r in log}
    begin,base,res,node,nxt=[ev[n] for n in ("begin","base","result","node_started","node_successor")]
    h=res["height"]
    start=base["height"]
    count=h-start
    assert begin["network_check"] and count==ev["device"]["count"]>0
    if begin.get("target"):
        assert begin["target"]==ev["plan"]["target"]==h
        assert ev["plan"]["mode"]==begin["source"]
        assert ev.get("checkpoint",ev["plan"])["height"]==start
    else:
        assert count==begin["headers"]
    assert base["target"]==h==node["height"]==nxt["height"]-1
    if 0<=start<h<len(headers)-2:
        archive=dict(enumerate(headers))
        assert base["hash"]==header_hash(archive[start])
    else:
        assert 4134220<=start<h<=4134282
        data=(root/"M3-prover/demo/mainnet-extension/headers-after-4134220-64.bin").read_bytes()
        archive=dict(enumerate(common.frames(io.BytesIO(data)),4134221))
    assert base["hash"]==archive[start+1][18:50].hex()
    raw=wire([archive[i] for i in range(start+1,h+1)])
    fetch=ev["headers"]
    assert fetch["source"]=="Grin Mainnet P2P" and (fetch["first"],fetch["last"])==(start+1,h)
    assert engine.sha(raw)==fetch["sha256"] and len(raw)==fetch["bytes"] and fetch["count"]==count
    if traffic_required or "traffic" in fetch:check_traffic(fetch)
    device=ev["device"]["device"]
    if begin["version"]!="0.1.0":
        if begin["version"]=="0.2.0":
            assert ev["device"]["r0vm_sha256"]==engine.PINS[device]
        elif ev["environment"]["os"]=="windows":
            assert len(ev["device"]["worker_sha256"])==64
        else:
            assert ev["environment"]["os"]=="linux"
        assert ("custom" if "checkpoint" in ev else begin["source"])==base["mode"]
        ranges=[(start+1,h)] if start else [(1,h//2),(h//2+1,h)]
        for k in ("batch","leaf_done"):
            assert [(r["first"],r["last"]) for r in log if r["event"]==k]==ranges
        if not start:
            assert base["mode"]=="genesis" and base["sha256"]==engine.PINS[engine.GENESIS]
            if h in engine.ANCHORS:assert res["hash"]==engine.ANCHORS[h]
    assert ev["batch"]["ms"]<ev["join"]["ms"]<ev["verify"]["ms"]<=res["ms"]
    assert node["body_height"]==node["peers"]==0
    assert node["hash"]==res["hash"]==fetch["hash"]==header_hash(archive[h])==nxt["prev_hash"]==archive[h+1][18:50].hex()
    assert nxt["hash"]==header_hash(archive[h+1])==archive[h+2][18:50].hex()
    assert ev["node_proof"]["root"]==res["root"]==nxt["prev_root"]==archive[h+1][50:82].hex()
    assert int(node["work"])==int(ev["node_proof"]["work"])==int.from_bytes(archive[h][226:234],"big")
    point=path.with_suffix("")
    assert point.name==ev["saved"]["file"]
    data=point.read_bytes()
    assert len(data)==res["size"] and engine.sha(data)==res["sha256"]==ev["node_input"]["sha256"]
    journal,receipt,peaks,frames=engine.module(root/"M3-prover/tools/extend-point.py").read_point(data)
    assert receipt and journal[8:40].hex()==res["image"]==ev["node_input"]["image"]==engine.IMAGE
    assert len(frames)==62 and frames[-1]==archive[h]
    if begin.get("scope")=="headers+kernels":
        kernel=ev["kernel_result"]
        verified=ev["kernel_verified"]
        sibling=point.with_suffix(".gskpoint")
        n=kernel["count"]
        assert n>=h+1 and n==verified["count"]
        assert 2*n-bin(n).count("1")==kernel["mmr_size"]
        prior=ev["kernel_input"]["first"]
        assert 2*prior-bin(prior).count("1")==(int.from_bytes(archive[start][218:226],"big") if start else 0)
        assert kernel["hash"]==res["hash"]==verified["hash"]
        assert kernel["root"]==verified["root"]==archive[h][146:178].hex()
        assert kernel["mmr_size"]==int.from_bytes(archive[h][218:226],"big")
        assert kernel["sum"]==verified["sum"] and verified["paired"]
        assert sibling.name==ev["kernel_saved"]["file"]
        assert kernel["sha256"]==verified["sha256"]==engine.sha(sibling.read_bytes())
        assert ev["kernel_input"]["bytes"]==114*(n-prior)
        assert [row["height"] for row in log if row["event"]=="archive" and row["accepted"]]==list(range(max(257,start+1),h+1))
        print("PASS paired M5",kernel["count"],kernel["root"])
    for idx,frame in enumerate(frames,h-61):
        if idx in archive:
            assert frame==archive[idx]
        common.model.append(frame,peaks)
    assert common.model.summary(frames,peaks)==journal[-112:]
    assert ev["node_done"]["status"]=="live" and ev["finish"]["code"]==0 and ev["finish"]["saved"]
    assert "node_cleaned" in ev and not any(k.endswith("_warning") for k in ev)
    print("PASS",begin["version"],device,start,h,h+1,res["proof_ms"],"ms",point.name)

if __name__=="__main__":
    required=sys.argv[1:2]==["--traffic"]
    files=sys.argv[2 if required else 1:]
    assert files, "pass one or more .gspoint.json files"
    for filename in files:
        check(Path(filename),required)
