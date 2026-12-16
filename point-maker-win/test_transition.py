"""Check an existing incremental generation, its old bits, and both GSZKR protocols."""
import argparse
from pathlib import Path
import json
import os
import shutil
import subprocess
import tempfile
from test_node import receive, query, V2, EXT

def read_point(stem):
    p = stem.with_suffix('.gsrpoint').read_bytes()
    n = int.from_bytes(p[12+192:12+200], 'big')
    at = 12 + int.from_bytes(p[8:12], 'big')
    start = at + 4 + int.from_bytes(p[at:at+4], 'big')
    bits = p[start:]
    assert len(bits) == (n+7)//8
    return p, n, bits

def run():
    parser = argparse.ArgumentParser()
    parser.add_argument('kit', type=Path)
    parser.add_argument('work', type=Path)
    parser.add_argument('height', type=int)
    parser.add_argument('--previous', type=int)
    parser.add_argument('--legacy-worker',type=Path)
    args = parser.parse_args()
    h = args.height
    work = args.work.resolve()
    kit = args.kit.resolve()
    exe = kit/'runtime'/('cpu.exe' if os.name=='nt' else 'point-worker')
    def stem(n):
        return work/str(n)/f'GrinSight-Mainnet-{n}'
    base = kit/'data/node/base'
    latest = stem(h)
    before = stem(args.previous) if args.previous else base
    raw,n,bits = read_point(latest)
    assert raw[:8]==b'GRINRPT2' and raw[12:20]==b'GRINRC2\0' and raw[20:28]==b'GRINRT1\0'
    _,old_n,old_bits = read_point(before)
    assert n>old_n
    old = int.from_bytes(old_bits,'big') >> (-old_n%8)
    now = int.from_bytes(bits,'big') >> (8*len(bits)-old_n)
    assert now & ~old == 0
    print('prefix', old_n, 'cleared', (now^old).bit_count(), 'appended', n-old_n,
          'new live', int.from_bytes(bits,'big').bit_count()-now.bit_count(), flush=True)
    subprocess.run([exe,'--node','check',latest],check=True,timeout=30)
    with tempfile.TemporaryDirectory() as temp:
        folder=Path(temp)
        bad=folder/'bad'
        for ext in ['gsz','gskpoint','gsk51']:
            shutil.copyfile(latest.with_suffix('.'+ext),bad.with_suffix('.'+ext))
        for kind,i in [('version',7),('container',18),('image',28),('receipt',500),('bitmap',-2)]:
            data=bytearray(raw)
            data[i]^=3 if kind in ('version','container') else 1
            bad.with_suffix('.gsrpoint').write_bytes(data)
            result=subprocess.run([exe,'--node','check',bad],capture_output=True,timeout=30)
            assert result.returncode and b'failure' in result.stdout,kind
            print('PASS rejected changed',kind)
        with subprocess.Popen([exe,'--node','run','cpu',work,'127.0.0.1:0',str(h)],
                              stdout=subprocess.PIPE,encoding='utf-8') as p:
            try:
                for line in p.stdout:
                    row=json.loads(line)
                    if row['event']=='serving':
                        assert row['height']==h and 4149868<=row['v1_height']<h
                        addr=row['listen']
                        port=int(addr.split(':')[-1])
                        v1=row['v1_height']
                        legacy=base if v1==4149868 else stem(v1)
                        tag1=receive(port,legacy,v1,None)
                        tag2=receive(port,latest,h,None,V2)
                        assert tag1!=tag2 and not query(port,6,tag2) and not query(port,6,tag1,V2)
                        for worker,op,src in [(exe,'receive',latest),(exe,'receive-v1',legacy)]:
                            dst=folder/op
                            subprocess.run([worker,'--node',op,addr,dst],check=True,timeout=30)
                            for ext in (*EXT,'gsk51'):
                                saved,=dst.glob('*.'+ext)
                                assert saved.read_bytes()==src.with_suffix('.'+ext).read_bytes()
                        if args.legacy_worker:
                            worker=args.legacy_worker
                            r=subprocess.run([worker,'--node','check',latest],capture_output=True,timeout=30)
                            assert r.returncode and b'failure' in r.stdout
                            subprocess.run([worker,'--node','receive',addr,folder/'legacy'],check=True,timeout=30)
                            received,=(folder/'legacy').glob('*.gsrpoint')
                            assert received.read_bytes()==legacy.with_suffix('.gsrpoint').read_bytes()
                            print('PASS original 0.4.3 client sees only the compatible generation')
                        print('PASS v1',v1,'v2',h,'cross-version IDs rejected')
                        break
                else:
                    raise RuntimeError('listener failed')
            finally:
                p.terminate()
                p.wait(timeout=10)

if __name__=='__main__':
    run()
