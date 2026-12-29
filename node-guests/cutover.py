"""Extract pinned public JOURNALS only. The seals play no role in 3.2 trust."""
from hashlib import sha256, blake2b
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1] / "point-maker-win" / "assets"
def read(name, expected):
    b = (ROOT / name).read_bytes()
    if sha256(b).hexdigest() != expected:
        raise ValueError(name)
    return b

def h(*parts):
    return blake2b(b''.join(parts), digest_size=32).digest()

def u(b):
    return int.from_bytes(b, 'big')

def be(n):
    return n.to_bytes(8, 'big')

def generate(dest):
    dest.mkdir(exist_ok=True, parents=True)
    m = read("legacy/base.gsz", "e64fd45c86da3bf25ab91ac3fc85d8ce04f5f67cced5c778cd6b29d703188430")
    k = read("legacy/base.gsk51", "8461fb5d26080fbe26731a8b9a65364abe4e4820eac533169a44d511e12416dc")
    j = m[20:284]
    offset = 16 + u(k[8:12])
    w = k[offset:offset+488]
    assert j[40:152] == (ROOT / 'history-genesis-state.bin').read_bytes()
    assert w[40:264] == (ROOT.parent / "src/node/s0.bin").read_bytes()
    assert w[264:376] == j[152:]
    assert j[8:40].hex() == '8a6b7979c2d26e891a41c7fed254e5785f6421e21c406496266e7b4e7c277cf7'
    assert w[8:40].hex() == '071415771d14f388c1030eb761a6bbf6757fca4460e425e894572a721176e7f5'
    c = m[12+u(m[8:12]):]
    # The ID slot is overwritten by the new images. Only public states are carried forward.
    src = ROOT.parent / 'src/node'
    assert w[:8] + bytes(32) + w[40:] == (src/'anchor51.bin').read_bytes()
    assert c == (src/'anchor-context.bin').read_bytes()
    assert c[:8] == b'GRINCTX1' and c[9] == 62
    peaks = [c[10+32*i:42+32*i] for i in range(c[8])]
    frames = c[10+32*c[8]:]
    rows = bytearray()
    for i in range(62):
        n = u(frames[:2])
        tip, frames = frames[2:n+2], frames[n+2:]
        height = u(tip[2:10])
        assert height == 4149868-61+i
        work = u(tip[226:234])
        if i:
            assert u(tip[10:18]) > previous
            rows.extend(tip[10:18] + be(work-last) + tip[234:238] + bytes([tip[246] == 29]))
        previous, last = u(tip[10:18]), work
        pos = 2*height-height.bit_count()
        peak = h(be(pos), tip[247:])
        while height & 1:
            pos += 1
            peak = h(be(pos), peaks.pop(), peak)
            height >>= 1
        peaks.append(peak)
    assert not frames and len(tip) == 415
    witness = tip + rows + b''.join(peaks)
    assert h(b'GRIN history checkpoint v1', witness) == j[-32:]
    assert h(tip) == w[376:408]
    assert h(tip[247:]) == j[160:192]
    for name, data in [('header', j), ('kernel', w), ('context', witness)]:
        (dest / (name+'.bin')).write_bytes(data)

if __name__ == '__main__':
    if not __debug__:
        raise SystemExit("run without -O")
    generate(Path(sys.argv[1]))
