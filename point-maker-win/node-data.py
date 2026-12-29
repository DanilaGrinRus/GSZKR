"""Build the public 0.4.8 sidecars. No wallet files, keys, or node configuration."""
import hashlib
from pathlib import Path
import argparse
import shutil

def build(root, source):
    raise RuntimeError("Retired 3.1 assets. Do not assemble a 0.4.9 kit until the 3.2.0 inventory is pinned.")
    dest = root / 'data' / 'node'
    dest.mkdir(parents=True, exist_ok=True)
    for path in (Path(__file__).parent / 'assets' / 'node').iterdir():
        if path.is_file():
            shutil.copyfile(path, dest / path.name)
    shutil.copytree(Path(__file__).parent / 'assets' / 'legacy', root / 'data' / 'legacy', dirs_exist_ok=True)
    dump = source / 'rangeproofs.dump'
    assert_digest = '4e836c641c2b098b5edb1a23c99b7bf1e4f66c83fe1baed9234e9a08d3ef526d'
    if hashlib.sha256(dump.read_bytes()).hexdigest() != assert_digest:
        raise ValueError("wrong GRINRPD1 dump")
    if dump.resolve() != (dest / dump.name).resolve():
        shutil.copyfile(dump, dest / dump.name)
    if (source / 'prefixes.bin').is_file():
        prefixes = source / 'prefixes.bin'
        if hashlib.sha256(prefixes.read_bytes()).hexdigest() != 'df0229e0fa8e00193d2271a6924562a041c3e57e66366b1265dacb4796ff69f1':
            raise ValueError("wrong prefix set")
        if prefixes.resolve() != (dest / prefixes.name).resolve():
            shutil.copyfile(prefixes, dest / prefixes.name)
        return
    # Every proper prefix of the balanced proof tree is a concatenation
    # of left children. The root is already in base.gsrpoint.
    entries = {}
    work = source / 'm6-work'
    for folder in work.iterdir():
        if not folder.is_dir() or not folder.name.startswith(('leaf-', 'join-')):
            continue
        j = (folder / 'journal.bin').read_bytes()
        start = 40 if j.startswith(b'GRINRR1\0') else 8
        if len(j) != start + 288 or j[:8] not in (b'GRINRR1\0', b'GRINRP1\0'):
            raise ValueError(folder.name)
        entries[j[start:]] = (folder,j)
    root_state = (dest / 'base.gsrpoint').read_bytes()[60:348]
    if len(entries) != 697 or root_state not in entries:
        raise ValueError('incomplete 4149868 cache')
    keep = []
    def visit(key):
        folder, j = entries[key]
        if len(j) == 296:
            return
        a, b = key[:144], key[144:]
        left, = [k for k in entries if k[:144] == a and k[144:] + b in entries]
        keep.append(entries[left])
        visit(left)
        visit(left[144:] + b)
    visit(root_state)
    if len(keep) != 348:
        raise ValueError('invalid tree')
    with (dest / 'prefixes.bin').open('wb') as out:
        for folder, j in sorted(keep, key=lambda p: p[1]):
            proof = (folder / 'rangeproofs.receipt').read_bytes()
            out.write(len(j).to_bytes(4,'big') + j + len(proof).to_bytes(4,'big') + proof)
    digest = hashlib.sha256((dest / 'prefixes.bin').read_bytes()).hexdigest()
    if digest != 'df0229e0fa8e00193d2271a6924562a041c3e57e66366b1265dacb4796ff69f1':
        raise ValueError("unexpected generated prefix set")
    print('prefixes', len(keep), digest)

if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('kit',type=Path)
    parser.add_argument('source',type=Path,help='public Mainnet-4149868 dump + m6-work folder')
    args = parser.parse_args()
    build(args.kit, args.source)
