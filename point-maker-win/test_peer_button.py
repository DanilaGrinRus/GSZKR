"""Linux-only isolated transports for the GUI receiver and failover test.

Two local-only proof servers emulate remote peers on loopback aliases.
The GUI worker runs at a fixed base target. Its normal outgoing Grin
tip query can run, but the test requires no new proofs and no public
discovery. The proof protocol test never sends proof data off loopback.
"""
from pathlib import Path
import argparse, hashlib, json, queue, socket, subprocess, tempfile, threading, time
from contextlib import ExitStack

def run(kit, source):
    exe=kit.resolve()/'runtime'/'point-worker'
    with tempfile.TemporaryDirectory() as directory, ExitStack() as stack:
        def worker(*args):
            p=subprocess.Popen([exe,'--node',*args],stdout=subprocess.PIPE,stdin=subprocess.PIPE,
                               text=True,encoding='utf-8')
            def close():
                p.terminate()
                p.wait(timeout=10)
            stack.callback(close)
            return p
        node=worker('gui-en','run','cpu',directory,'local','4149868')
        messages=queue.Queue()
        def reader():
            for row in node.stdout: messages.put(row.strip())
        threading.Thread(target=reader,daemon=True).start()
        failures=[]
        def wait(name, text=''):
            end=time.monotonic()+(60 if text=='online 0' else 25)
            while time.monotonic()<end:
                line=messages.get(timeout=max(.1,end-time.monotonic()))
                if line.startswith('peer_failed\t'):
                    failures.append(line)
                    print('Observed',line,flush=True)
                if line.startswith(name+'\t') and text in line:
                    print('PASS',name,text,flush=True)
                    return
                if line.startswith('failure\t'):raise AssertionError(line)
            raise TimeoutError(name)
        wait('peers','online 0')
        others=[]
        for last in (2,3):
            ip='127.0.0.'+str(last)
            p=worker('serve',ip+':19451',source)
            others.append(p)
            for line in p.stdout:
                if json.loads(line)['event']=='serving':break
            else:raise RuntimeError('peer start failed')
            with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
                sock.bind((ip,0))
                sock.setsockopt(socket.IPPROTO_IP,socket.IP_MULTICAST_IF,socket.inet_aton('127.0.0.1'))
                sock.setsockopt(socket.IPPROTO_IP,socket.IP_MULTICAST_TTL,0)
                room=hashlib.sha256(b'GSZKR/Grin-Mainnet/proof-node/cut-4149868/v2/tcp/19451').digest()[:20]
                sock.sendto(b'GSZKR\x01\x01\x03'+bytes([last])*16+room,('239.255.194.51',19452))
            wait('peer',ip+':19451')
        wait('peers','online 2')
        others[0].terminate()
        others[0].wait(timeout=5)
        node.stdin.write('receive\n')
        node.stdin.flush()
        # Discovery shuffles sources. The healthy peer may be tried first.
        wait('received','127.0.0.3:19451')
        wait('receive_end','Saved separately')
        assert len(failures)<=1 and all('127.0.0.2:19451' in msg for msg in failures)
        print('PASS failover' if failures else 'PASS healthy peer selected first')
        folder,=Path(directory).glob('Received-*')
        for ext in ['gsz','gskpoint','gsk51','gsrpoint']:
            file,=folder.glob('*.'+ext)
            assert file.read_bytes()==source.with_suffix('.'+ext).read_bytes()
        assert not list(Path(directory).glob('.gszkr-*'))
        assert not (Path(directory)/'4149902').exists()
        print('PASS four identical files in Received-* only, no partial files')
        wait('peers','online 0')

if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('kit',type=Path)
    parser.add_argument('source',type=Path)
    a=parser.parse_args()
    run(a.kit,a.source.resolve())
