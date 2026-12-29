#!/usr/bin/env bash
# One replaceable prover for a station:
# make-prover.sh PROVERS_DIR NAME PROGRAM RISC0_VERSION cuda|cpu|metal [CUDA_GENERATION]
set -euo pipefail
d=$1/$2; mkdir -p "$d"; cp "$3" "$d/r0vm"; chmod 755 "$d/r0vm"
case "$(uname -s)" in Darwin) os=macos; sum="shasum -a 256";; *) os=linux; sum=sha256sum;; esac
arch=$(uname -m); [ "$arch" = arm64 ] && arch=aarch64
g=; [ "$5" = cuda ] && g=" \"generation\": \"$6\","
cat > "$d/prover.json" <<J
{
  "format": 1,
  "risc0": "$4",
  "device": "$5",$g
  "os": "$os-$arch",
  "program": "r0vm",
  "sha256": "$($sum "$d/r0vm" | cut -d' ' -f1)",
  "memory_mb": { "18": 3500, "19": 5400, "20": 10500, "21": 22000 },
  "enabled": true
}
J
