#!/usr/bin/env bash
# package.sh KIT OUT.tar.gz: KIT comes from station/build.sh, with provers in it
set -euo pipefail
kit=$(cd "$1" && pwd); out=$(realpath -m "$2"); cd "$(dirname "$0")"
gcc -std=gnu11 -Wall -Wextra -Wno-unused-parameter -O2 -fstack-protector-strong -D_FORTIFY_SOURCE=2 window.c -o "$kit/gszkr-station" $(pkg-config --cflags --libs gtk+-3.0)
cp gszkr-station.service install.sh NOTICES.txt ../../LICENSE-MIT ../../LICENSE-APACHE "$kit/"; chmod 755 "$kit/install.sh"
(cd "$kit" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)
tar -C "$(dirname "$kit")" --owner=0 --group=0 --sort=name -czf "$out" "$(basename "$kit")"; sha256sum "$out"
