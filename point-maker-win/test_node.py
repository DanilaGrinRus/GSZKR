"""Black-box GSZKR v1 test. A separate TCP client only talks to loopback."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile

MAGIC = b'GSZK\x01\x01'
V2 = b'GSZK\x02\x01'
M3 = bytes.fromhex('8a6b7979c2d26e891a41c7fed254e5785f6421e21c406496266e7b4e7c277cf7')
M5 = bytes.fromhex('c3f405d060510ae6edef2f804c67393a397aff24cdad36c5365749ab4a26a956')
EXT = ('gsz','gskpoint','gsrpoint')
def sha(data):
    return hashlib.sha256(data).digest()

def query(port, kind, tag=b'', magic=MAGIC, *, expect_refusal=False):
    with socket.create_connection(('127.0.0.1',port),timeout=10) as s:
        s.sendall(magic + bytes([kind]) + tag)
        buf = bytearray()
        while True:
            try:
                part = s.recv(65536)
            except ConnectionResetError:
                # A v2-only server can close before consuming a v1 request body.
                if expect_refusal and not buf:
                    return b""
                raise
            if not part:
                return bytes(buf)
            buf.extend(part)
            assert len(buf) < 4*1024*1024

def receive(port, prefix, height, independent, magic=MAGIC):
    data = query(port,1,magic=magic)
    assert len(data)==224 and data[:8]==magic+b'\x81\x01'
    tag = data[8:40]
    assert data[40:104]==M3+M5 and sha(magic+data[40:])==tag
    assert int.from_bytes(data[104:112],'big')==height
    assert not query(port,1,magic=b'GSZK\x01\x02')
    assert not query(port,2,magic=magic)
    assert not query(port,6,bytes(32),magic)
    with tempfile.TemporaryDirectory() as d:
        files = []
        for kind,ext,pos in zip([3,5,6,0x51],(*EXT,'gsk51'),[152,188,None,None]):
            result = query(port,kind,tag,magic)
            assert result[:7]==magic+bytes([kind|128])
            body = result[7:]
            if kind in (6,0x51):
                meta,body=body[:36],body[36:]
            else:
                meta=data[pos:pos+36]
            assert body[:32]==tag and body[32:36]==meta[:4]
            proof=body[36:]
            assert len(proof)==int.from_bytes(meta[:4],'big') and sha(proof)==meta[4:]
            assert proof==prefix.with_suffix('.'+ext).read_bytes()
            path=Path(d)/('wire.'+ext)
            path.write_bytes(proof)
            files.append(path)
        assert files[3].read_bytes()[12:12+files[1].stat().st_size]==files[1].read_bytes()
        h = files[0].read_bytes()[-415:]
        assert int.from_bytes(h[2:10],'big')==height
        assert hashlib.blake2b(h[247:],digest_size=32).digest()==data[112:144]
        assert h[226:234]==data[144:152]
        if independent:
            subprocess.run([independent/'grinsight-verify-m3m5.exe',*files[:2]],check=True)
            subprocess.run([independent/'grin-rangeproof-verify.exe',files[2],
                str(int.from_bytes(h[210:218],'big')),h[82:114].hex(),h[114:146].hex()],check=True)
        print(f'GSZKR v{magic[4]} OK',height,tag.hex(),sum(f.stat().st_size for f in files),flush=True)
    return tag

def interrupted_transfer(exe, port, dest):
    """Simulate a v1-only source going away on the optional fourth request."""
    with socket.socket() as front:
        front.bind(('127.0.0.1', 0))
        front.listen()
        front.settimeout(15)
        addr='127.0.0.1:'+str(front.getsockname()[1])
        with subprocess.Popen([exe,'--node','receive-v1',addr,dest],
                              stdout=subprocess.PIPE,stderr=subprocess.PIPE) as child:
            try:
                for kind in (1,3,5,6,0x51):
                    with front.accept()[0] as conn:
                        conn.settimeout(10)
                        req=conn.makefile('rb',buffering=0)
                        with req:
                            data=bytearray()
                            length=7 if kind==1 else 39
                            while len(data)<length:
                                chunk=req.read(length-len(data))
                                assert chunk
                                data.extend(chunk)
                        assert data[:7]==MAGIC+bytes([kind])
                        if kind!=0x51:
                            conn.sendall(query(port,kind,bytes(data[7:])))
                child.communicate(timeout=10)
                assert child.returncode and not dest.exists() and not list(dest.parent.glob('.gszkr-*'))
            finally:
                if child.poll() is None:
                    child.kill()
    print('PASS no partial output after interrupted M5.1 request')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('root',type=Path)
    ap.add_argument('--independent',type=Path)
    ap.add_argument('--update',type=Path,help='also extend the Mainnet seed by one block in this directory')
    ap.add_argument('--cuda',action='store_true')
    ap.add_argument('--restore',type=Path,help='offline serve an existing complete generation')
    a=ap.parse_args()
    root=a.root.resolve()
    device='cuda' if a.cuda else 'cpu'
    exe=root/'runtime'/(device+'.exe' if os.name=='nt' else 'point-worker')
    prefix=root/'data/node/base'
    address='127.0.0.1:0'
    mode=['serve',address]
    if a.update:
        mode=['run',device,a.update,address,'4149869']
    if a.restore:
        mode=['serve',address,a.restore]
    p=subprocess.Popen([exe,'--node',*mode],stdout=subprocess.PIPE,encoding='utf-8',errors='replace')
    try:
        for line in p.stdout:
            print(line.strip(),flush=True)
            if not line.startswith('{'):
                continue
            e=json.loads(line)
            if e['event']=='serving':
                row_addr=e['listen']
                port=int(row_addr.split(':')[-1])
                base=a.restore or prefix
                if e.get('v1_height')==e['height']:
                    tag=receive(port,base,e['height'],a.independent)
                else:
                    assert not query(port,1)
                    tag=None
                v2=receive(port,base,e['height'],None,V2)
                assert tag!=v2 and not query(port,3,v2,expect_refusal=tag is None)
                if tag:
                    assert not query(port,3,tag,V2)
                with tempfile.TemporaryDirectory() as dest:
                    output=Path(dest)/'received'
                    subprocess.run([exe,'--node','receive',row_addr,output],check=True,timeout=35)
                    existing=subprocess.run([exe,'--node','receive',row_addr,output],capture_output=True,timeout=10)
                    assert existing.returncode
                    for ext in (*EXT,'gsk51'):
                        file,=output.glob('*.'+ext)
                        assert file.read_bytes()==base.with_suffix('.'+ext).read_bytes()
                    print('PASS existing directory preserved')
                    if tag:
                        interrupted_transfer(exe,port,Path(dest)/'incomplete')
                if not a.update:
                    break
            if e['event'] in ['failure','retrying']:
                raise RuntimeError(e)
            if e['event'] in ['published','current']:
                assert e['height']==4149869
                stem=a.update/'4149869/GrinSight-Mainnet-4149869'
                tag2=receive(port,stem,4149869,a.independent)
                if tag!=tag2:
                    assert not query(port,3,tag)
                break
        else:
            raise RuntimeError('no response')
    finally:
        p.terminate()
        p.wait(timeout=20)
    with socket.socket() as probe:
        assert probe.connect_ex(('127.0.0.1',port))!=0
    with socket.socket() as s:
        if os.name!='nt':
            # Linux holds recently closed connections in TIME_WAIT.
            s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        s.bind(('127.0.0.1',port))
    print('port released',flush=True)

if __name__=='__main__':
    main()
