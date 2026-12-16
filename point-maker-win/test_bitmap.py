"""Replay the public output records and every spend independently of the Rust planner.

Use on a local result, not a four-file download. The node does not serve changes.bin.
"""
from pathlib import Path
import argparse
import hashlib

def unpack(p):
    assert p[:8] in (b'GRINRPT1', b'GRINRPT2')
    end=12+int.from_bytes(p[8:12],'big')
    point=p[12:end]
    state=point[192:336]
    at=end+4+int.from_bytes(p[end:end+4],'big')
    assert len(state)==144
    return int.from_bytes(state[:8],'big'),int.from_bytes(state[104:112],'big'),p[at:]

def old_plan(data, first, total_live):
    """Count remaining live outputs with the 0.4.3 bundled prefixes and no user cache."""
    path=data/'prefixes.bin'
    assert hashlib.sha256(path.read_bytes()).hexdigest()=='df0229e0fa8e00193d2271a6924562a041c3e57e66366b1265dacb4796ff69f1'
    entries=[]
    with path.open('rb') as f:
        while size:=f.read(4):
            journal=f.read(int.from_bytes(size,'big'))
            assert len(journal) in (296,328)
            f.seek(int.from_bytes(f.read(4),'big'),1)
            start, end, live=(int.from_bytes(journal[i:i+8],'big') for i in (-288,-144,-40))
            entries.append((start,end,live))
    n=live=0
    while matches:=[entry for entry in entries if entry[0]==n and n<entry[1]<=first]:
        _,n,live=max(matches,key=lambda entry:entry[1])
    print('0.4.3 model from seed, prefix',n,'covered live',live,'remaining live',total_live-live)

def check(kit, work, height):
    data=kit/'data/node'
    start=4149868
    folder=work/str(height)
    delta=(folder/'changes.bin').read_bytes()
    assert hashlib.sha256(delta).hexdigest()==(folder/'changes.sha256').read_text('ascii')
    s0,live0,bits0=unpack((data/'base.gsrpoint').read_bytes())
    s1,live1,bits1=unpack((folder/f'GrinSight-Mainnet-{height}.gsrpoint').read_bytes())
    raw=(data/'rangeproofs.dump').read_bytes()
    assert hashlib.sha256(raw).hexdigest()=='4e836c641c2b098b5edb1a23c99b7bf1e4f66c83fe1baed9234e9a08d3ef526d'
    by_commitment={}
    count=0
    def picture(n):
        bitmap=bytearray((n+7)//8)
        for i in by_commitment.values():
            bitmap[i//8] |= 128>>(i%8)
        return bytes(bitmap)
    def add(record):
        nonlocal count
        assert len(record)==710 and record[0]==0 and record[1] in (0,1)
        cm=record[2:35]
        assert cm not in by_commitment
        by_commitment[cm]=count
        count+=1
    pos=122
    while pos<len(raw):
        if raw[pos]==0:
            add(raw[pos:pos+710])
            pos+=710
        else:
            assert raw[pos]==1 and raw[pos+1]<32
            count+=1<<raw[pos+1]
            pos+=66
    assert pos==len(raw) and (count,len(by_commitment),picture(count))==(s0,live0,bits0)
    pos=0
    old=[]
    recent=0
    for h in range(start+1,height+1):
        assert pos+8<=len(delta)
        n_in=int.from_bytes(delta[pos:pos+4],'big')
        n_out=int.from_bytes(delta[pos+4:pos+8],'big')
        pos+=8
        for _ in range(n_in):
            index=by_commitment.pop(delta[pos:pos+33])
            if index<s0:
                old.append(index)
            else:
                recent+=1
            pos+=33
        for _ in range(n_out):
            add(delta[pos:pos+710])
            pos+=710
    assert pos==len(delta)
    assert (count,len(by_commitment),picture(count))==(s1,live1,bits1)
    assert live0-len(old)+s1-s0-recent==live1
    if old:
        old_plan(data,min(old),live1)
    print('PASS',height,'independent bitmap replay',s1,'leaves',live1,'live',
          s1-s0,'appended',len(old),'old spends',recent,'recent spends','earliest',min(old,default=None))

if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('kit',type=Path)
    parser.add_argument('work',type=Path)
    parser.add_argument('height',type=int)
    a=parser.parse_args()
    check(a.kit,a.work,a.height)
