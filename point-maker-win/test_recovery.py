"""Regression tests for two complete, real Mainnet generations. No wallet state."""
from pathlib import Path
import argparse
import os
import shutil
import subprocess
import tempfile
import json
from test_node import EXT,receive

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('kit',type=Path)
    ap.add_argument('work',type=Path)
    args=ap.parse_args()
    base=args.kit.resolve()
    exe=base/'runtime'/('cpu.exe' if os.name=='nt' else 'point-worker')
    src=base/'data/node/base'
    made=args.work/'4149869/GrinSight-Mainnet-4149869'
    with tempfile.TemporaryDirectory() as t:
        root=Path(t)
        prefix=root/'check'
        def check(ok=False):
            rc=subprocess.run([exe,'--node','check',prefix],capture_output=True,timeout=20)
            assert (rc.returncode==0)==ok,(prefix,rc.stdout[-512:])
        for suffix in (*EXT,'gsk51'):
            shutil.copyfile(made.with_suffix('.'+suffix),prefix.with_suffix('.'+suffix))
        check(True)
        for suffix in (*EXT,'gsk51'):
            dest=prefix.with_suffix('.'+suffix)
            original=dest.read_bytes()
            dest.write_bytes(src.with_suffix('.'+suffix).read_bytes())
            check()
            print('PASS mixed',suffix)
            bad=bytearray(original)
            bad[-1]^=1
            dest.write_bytes(bad)
            check()
            print('PASS damaged',suffix)
            dest.write_bytes(original)
        check(True)
        shutil.copytree(made.parent,root/'4149869')
        broken=root/'4149869'/made.with_suffix('.gsrpoint').name
        broken.write_bytes(broken.read_bytes()[:-1])
        # The stop occurs immediately after the serving notification.
        # Any tip query can use Mainnet peers, but proving is not requested.
        node=subprocess.Popen([exe,'--node','run','cpu',root,'127.0.0.1:0','4149868'],
                              stdout=subprocess.PIPE,text=True)
        try:
            rejected=False
            for msg in node.stdout:
                row=json.loads(msg)
                if row['event']=='rejected':
                    assert row['height']==4149869
                    rejected=True
                if row['event']=='serving':
                    assert rejected and row['height']==4149868
                    receive(int(row['listen'].split(':')[-1]),src,4149868,None)
                    print('PASS fallback to previous verified set')
                    second=subprocess.run([exe,'--node','once','cpu',root,'-','4149868'],
                                          capture_output=True,timeout=10)
                    assert second.returncode and b'another job' in second.stdout
                    print('PASS single writer')
                    break
            else:
                raise RuntimeError('no serving generation')
        finally:
            node.terminate()
            node.wait(timeout=10)

if __name__=='__main__':
    main()
