#!/usr/bin/env bash
# Gives a prover of make-prover.sh its own C and C++ libraries, taken from this computer, so that it
# also runs on Linux systems that are older than the one it was built on: bundle-prover.sh PROVERS_DIR/NAME
# The driver library libcuda.so.1 always comes from the system of the user.
set -euo pipefail
d=$(cd "$1" && pwd); [ -f "$d/r0vm" ] && [ ! -e "$d/r0vm.bin" ] || { echo "not a new prover: $d" >&2; exit 1; }
mkdir "$d/lib"; mv "$d/r0vm" "$d/r0vm.bin"; strip --strip-unneeded "$d/r0vm.bin"
for l in ld-linux-x86-64.so.2 libc.so.6 libm.so.6 libdl.so.2 libpthread.so.0 librt.so.1 libgcc_s.so.1 libstdc++.so.6; do
  cp -L "$(ldconfig -p | awk -v l="$l" '$1==l && /x86-64/ {print $NF; exit}')" "$d/lib/$l"; done
chmod 755 "$d/lib/ld-linux-x86-64.so.2"
mkdir "$d/licenses"; for p in libc6 libgcc-s1 libstdc++6; do cp -L "/usr/share/doc/$p/copyright" "$d/licenses/$p.txt"; done
cp -L /usr/share/common-licenses/{LGPL-2.1,GPL-3} "$d/licenses/"
cat > "$d/r0vm" <<'S'
#!/bin/sh
d=$(dirname "$(readlink -f "$0")")
exec "$d/lib/ld-linux-x86-64.so.2" --library-path "$d/lib:/usr/lib/x86_64-linux-gnu:/lib/x86_64-linux-gnu:/usr/lib64:/lib64:/usr/lib:/usr/lib/wsl/lib" "$d/r0vm.bin" "$@"
S
chmod 755 "$d/r0vm"
python3 - "$d" <<'P'
import hashlib,json,pathlib,sys
d=pathlib.Path(sys.argv[1]);f=d/'prover.json';v=json.loads(f.read_text());s=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
v['sha256']=s(d/'r0vm');v['files']={str(p.relative_to(d)):s(p) for p in [d/'r0vm.bin',*sorted((d/'lib').iterdir())]}
f.write_text(json.dumps(v,indent=2)+'\n')
P
du -sh "$d"
