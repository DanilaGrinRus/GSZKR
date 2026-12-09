#!/usr/bin/env bash
# Extend the newest point in a folder on the local GPU.
#
#   BUNDLE=<bundle> POINTS=<folder with points> bash extend.sh 4140000   # up to a height
#   BUNDLE=<bundle> POINTS=<folder with points> bash extend.sh +64       # by 64 headers
#
# BUNDLE  folder with extend, r0vm (built with CUDA), batch.elf, join.elf and
#         SHA256SUMS.txt, as made by ../from-scratch/3-make-bundle.sh
# POINTS  folder with at least one point file; new points are written here
#         (default: ./points next to this script)
# CHUNK   headers per finished point, default 2048
#
# Every finished chunk leaves a complete new point, so an interrupted run
# continues from there when the same command is given again.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
arg="${1:?usage: extend.sh <target height | +count>}"
bundle="$(cd "${BUNDLE:?set BUNDLE to the bundle folder}" && pwd)"
points="$(cd "${POINTS:-$here/points}" && pwd)"
runs="${RUNS:-$(dirname "$points")/runs}"
chunk="${CHUNK:-2048}"
export RISC0_SERVER_PATH="$bundle/r0vm" RAYON_NUM_THREADS="${RAYON_NUM_THREADS:-12}"
unset RISC0_DEV_MODE
mkdir -p "$runs"
(cd "$bundle" && sha256sum --check --quiet SHA256SUMS.txt)

read -r height point < <(python3 -B "$here/latest-point.py" "$points")
case "$arg" in
    +*) target=$(( height + ${arg#+} )) ;;
    *)  target="$arg" ;;
esac
echo "newest point: $height; target: $target"

while [ "$height" -lt "$target" ]; do
    remaining=$(( target - height ))
    count=$(( remaining < chunk ? remaining : chunk ))
    run="$runs/$(date +%Y%m%d-%H%M%S)-from-$height"
    mkdir "$run"
    {
        echo "== $(date -u +%FT%TZ)  $height -> $(( height + count ))"
        python3 -B "$here/fetch-after-point.py" "$point" "$count" "$run/headers.bin"
        python3 -B "$here/extend-point.py" "$point" "$run/headers.bin" "$run/plan" 1024
        start=$(date +%s)
        (cd "$run/plan" && BUNDLE="$bundle" bash plan.sh)
        echo "proving and joining took $(( $(date +%s) - start )) s"
        last="$(ls "$run"/plan/step-*.expected | sort | tail -1)"
        python3 -B "$here/../from-scratch/4-pack-point.py" "$last" "${last%.expected}/history.receipt" \
            "$run/plan/new-context.bin" "$points"
    } 2>&1 | tee "$run/log.txt"
    read -r new_height point < <(python3 -B "$here/latest-point.py" "$points")
    if [ "$new_height" -le "$height" ]; then
        echo "no progress; see $run/log.txt"; exit 1
    fi
    height="$new_height"
done
echo "DONE: newest point is $point"
