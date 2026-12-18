"""Offline cutover acceptance. No wallet, network or generation required."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

H = 4_149_868
M2 = bytes.fromhex("1c99e2d29577e11b24d5b95379068a39bbbeed7d6b5c0c9fb9013e3d54cd1da7")
M51 = bytes.fromhex("4d180cb2c0b7165d88349a7b56ca879c8526819cfb00310840b62b0c93934068")

def test(kit, evidence):
    tool = kit / 'runtime'
    worker = tool / ('cpu.exe' if os.name == 'nt' else 'point-worker')
    verify = tool / ('verify.exe' if os.name == 'nt' else 'verify')
    base = kit / 'data/node/base'
    def run(ok, *args):
        r = subprocess.run(args, capture_output=True, timeout=60)
        assert r.returncode == int(not ok), (args, r.returncode, r.stdout[-240:], r.stderr[-200:])
        return r.stdout
    def check(stem, ok=True):
        out = run(ok, worker, '--node', 'check', stem)
        row = json.loads(out.splitlines()[-1])
        assert row['event'] == ('verified' if ok else 'failure')
        return row
    assert check(base)['height'] == H
    with tempfile.TemporaryDirectory() as d:
        f = Path(d)/'point'
        for ext in ['.gsz','.gsk51','.gskpoint','.gsrpoint']:
            shutil.copyfile(base.with_suffix(ext),f.with_suffix(ext))
        check(f)
        for ext, image, offset, length in [('.gsz',M2,20,264),('.gsk51',M51,None,488)]:
            path = f.with_suffix(ext)
            old = (kit/'data/legacy/base').with_suffix(ext).read_bytes()
            new = path.read_bytes()
            if offset is None:
                offset = 16+int.from_bytes(old[8:12],'big')
                assert old[:offset] == new[:offset]
            else:
                assert old[12+int.from_bytes(old[8:12],'big'):] == new[12+int.from_bytes(new[8:12],'big'):]
            pos = offset+8
            assert new[pos:pos+32] == image != old[pos:pos+32]
            assert new[offset:pos] == old[offset:pos]
            assert new[pos+32:offset+length] == old[pos+32:offset+length]
            for name,data in [
                ('legacy',old),
                ('relabelled old',old[:pos]+image+old[pos+32:]),
                ('downgrade',new[:pos]+old[pos:pos+32]+new[pos+32:]),
                ('endpoint',new[:offset+length-1]+bytes([new[offset+length-1]^1])+new[offset+length:]),
                ('truncation',new[:-1]),('tail',new+b'\0')]:
                path.write_bytes(data)
                check(f,False)
                if ext == '.gsz':
                    run(False,verify,path)
                print('PASS rejected',ext,name)
            path.write_bytes(new)
            check(f)
            print('PASS unchanged genesis, endpoint and payload',ext)
        old = kit/'data/legacy/base.gsz'
        run(False,verify,old)
        run(False,worker,'--node','migrate','cpu',d)
        check(f)
        print('PASS no overwrite of existing output directory')
    if evidence:
        rows = [check(base)]
        for folder in sorted(evidence.iterdir()):
            if not folder.name.isdecimal() or int(folder.name)<=H:
                continue
            stem = folder / ('GrinSight-Mainnet-'+folder.name)
            row = check(stem)
            assert row['height']==int(folder.name) and row['work']>rows[-1]['work']
            h = stem.with_suffix('.gsz').read_bytes()
            w = stem.with_suffix('.gsk51').read_bytes()
            off = 16+int.from_bytes(w[8:12],'big')
            assert h[28:60]==M2 and w[off+8:off+40]==M51
            assert h[172:284]==w[off+264:off+376]
            ref = evidence/'reference-0.4.5'/stem.name
            if ref.with_suffix('.gsz').is_file():
                check(ref,False)
                before = ref.with_suffix('.gsz').read_bytes()
                old_w = ref.with_suffix('.gsk51').read_bytes()
                i = 16+int.from_bytes(old_w[8:12],'big')
                assert before[60:284] == h[60:284]
                assert before[12+int.from_bytes(before[8:12],'big'):] == h[12+int.from_bytes(h[8:12],'big'):]
                assert old_w[i+40:i+488] == w[off+40:off+488]
                print('PASS matching states, legacy set refused', folder.name)
            rows.append(row)
        assert len(rows) >= 3
        print('PASS migrated set and subsequent extensions', [p['height'] for p in rows])

if __name__ == '__main__':
    ap = argparse.ArgumentParser()
    ap.add_argument('kit', type=Path)
    ap.add_argument('evidence', type=Path, nargs='?')
    a = ap.parse_args()
    if not __debug__:
        raise SystemExit('run without -O')
    test(a.kit.resolve(), a.evidence)
