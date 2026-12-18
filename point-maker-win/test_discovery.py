"""Exercise two independent GSZKR processes without external peers, keys or proving.

The server and receiver use IPv4 loopback multicast (TTL 0) and TCP 19451.
A free TCP 19451 on loopback is required. No IP address is passed to the receiver.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time

def run(kit, source):
    worker = kit/'runtime'/('cpu.exe' if os.name == 'nt' else 'point-worker')
    prefix = source or kit/'data/node/base'
    server = [worker, '--node', 'serve', 'local']
    if source:
        server.append(source)
    with tempfile.TemporaryDirectory() as temp, subprocess.Popen(
            server, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, encoding='utf8') as service:
        try:
            for line in service.stdout:
                row = json.loads(line)
                if row['event'] == 'serving':
                    assert row['listen'] == '127.0.0.1:19451'
                    height = row['height']
                    break
            else:
                raise RuntimeError('loopback server unavailable: '+str(locals().get('row')))
            print('serving', height, flush=True)
            target = Path(temp)/'proofs'
            begin = time.monotonic()
            result = subprocess.run([worker, '--node', 'receive', 'local', target],
                                    capture_output=True, text=True, encoding='utf8', timeout=55)
            rows = [json.loads(x) for x in result.stdout.splitlines()]
            assert result.returncode == 0, (rows[-5:],result.stderr[:256])
            peers = [r for r in rows if r['event']=='peer']
            assert len(peers)==1 and peers[0]['peer']=='127.0.0.1:19451'
            assert peers[0]['height']==height and rows[-1]['event']=='received'
            print('PASS automatic discovery + TCP hello, v2',height,
                  'v1',peers[0]['v1_height'],'elapsed_s',round(time.monotonic()-begin,3))
            assert len(list(target.iterdir()))==4
            for ext in ('.gsz','.gskpoint','.gsrpoint','.gsk51'):
                original = prefix.with_suffix(ext).read_bytes()
                data = (target/f'GrinSight-Mainnet-{height}{ext}').read_bytes()
                assert data==original
                print('PASS',ext,len(data),hashlib.sha256(data).hexdigest())
            check = subprocess.run([worker,'--node','check',target/f'GrinSight-Mainnet-{height}'],
                                   capture_output=True, timeout=25)
            assert check.returncode==0
            print('PASS local verification of all four proofs')
        finally:
            service.terminate()
            service.wait(timeout=10)
    with socket.socket() as closed:
        closed.settimeout(3)
        assert closed.connect_ex(('127.0.0.1',19451))!=0
    print('PASS node stopped and port released')

if __name__ == '__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('kit',type=Path)
    parser.add_argument('--source',type=Path,help='optional path to a complete generation (.gsz)')
    args=parser.parse_args()
    run(args.kit.resolve(),args.source.resolve() if args.source else None)
