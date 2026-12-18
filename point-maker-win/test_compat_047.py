"""Optional local interoperability test. Supply unpacked 0.4.6 and 0.4.7 kits."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile


def worker(kit):
    return kit.resolve() / 'runtime' / ('cpu.exe' if os.name == 'nt' else 'point-worker')


def transfer(server, client, src):
    cmd = [worker(server), '--node', 'serve', '127.0.0.1:0', src]
    with tempfile.TemporaryDirectory() as folder, subprocess.Popen(
            cmd, stdout=subprocess.PIPE, encoding='utf8') as child:
        try:
            for line in child.stdout:
                msg = json.loads(line)
                if msg['event'] == 'serving':
                    break
            else:
                raise RuntimeError('server did not start')
            dst = Path(folder) / 'received'
            subprocess.run([worker(client), '--node', 'receive', msg['listen'], dst],
                           timeout=45, check=True, stdout=subprocess.PIPE)
            for ext in ['gsz', 'gsk51', 'gskpoint', 'gsrpoint']:
                file, = dst.rglob('*.' + ext)
                if file.read_bytes() != src.with_suffix('.' + ext).read_bytes():
                    raise ValueError(ext)
            print('PASS', server.name, '->', client.name, msg['height'], 'four identical files')
        finally:
            child.terminate()
            child.wait(timeout=15)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('old', type=Path)
    parser.add_argument('current', type=Path)
    parser.add_argument('generation', type=Path)
    args = parser.parse_args()
    for sender, receiver in [(args.old, args.current), (args.current, args.old)]:
        for src in (sender.resolve() / 'data/node/base.gsz', args.generation.resolve()):
            transfer(sender, receiver, src)
