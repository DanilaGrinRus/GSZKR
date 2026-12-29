#!/usr/bin/env bash
# Installs the station for this user, without root: install.sh. To take it away: install.sh remove
# The data folder with the points, settings and logs is never deleted.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
share=${XDG_DATA_HOME:-$HOME/.local/share}; conf=${XDG_CONFIG_HOME:-$HOME/.config}
app=$share/gszkr-station/app; data=$share/gszkr-station/data
unit=$conf/systemd/user/gszkr-station.service; entry=$share/applications/gszkr-station.desktop
case "$app$data" in *[[:space:]%\"\\]*) echo "The path of the home folder holds a space or a sign that systemd does not take: $app" >&2; exit 1;; esac
ctl() { systemctl --user "$@"; }
stop() { ctl is-active -q gszkr-station.service 2>/dev/null && ctl stop gszkr-station.service && return 0; return 1; }
if [ "${1:-}" = remove ]; then
  stop || true; ctl disable -q gszkr-station.service 2>/dev/null || true
  rm -f -- "$unit" "$entry"; [ -f "$app/runtime/point-worker" ] && rm -rf -- "$app"; ctl daemon-reload || true
  echo "Removed. The points and logs are kept in $data"; exit 0
fi
[ $# = 0 ] || { echo "install.sh, or install.sh remove" >&2; exit 2; }
[ -f "$here/SHA256SUMS" ] && (cd "$here" && sha256sum --quiet --strict -c SHA256SUMS)
for f in gszkr-station runtime/point-worker runtime/verify data/node/balance_root.elf; do [ -f "$here/$f" ] || { echo "missing: $f" >&2; exit 1; }; done
mkdir -p "$share/gszkr-station" "$data" "${unit%/*}" "${entry%/*}"; chmod 700 "$data"
rm -rf -- "$app.new" "$app.old"; mkdir "$app.new"
cp -R "$here"/{gszkr-station,runtime,data} "$app.new/"; mkdir -p "$app.new/provers"
[ -d "$here/provers" ] && cp -R "$here/provers/." "$app.new/provers/"
# Provers that the user has added stay
[ -d "$app/provers" ] && cp -Rn "$app/provers/." "$app.new/provers/" 2>/dev/null || true
was=no; stop && was=yes
[ -d "$app" ] && mv "$app" "$app.old"; mv "$app.new" "$app"; rm -rf -- "$app.old"
sed -e "s|@APP@|$app|g" -e "s|@DATA@|$data|g" "$here/gszkr-station.service" > "$unit"
cat > "$entry" <<D
[Desktop Entry]
Type=Application
Name=GSZKR Point Station
Name[ru]=GSZKR Станция точки
Comment=Keeps a proven point of the Grin chain fresh
Comment[ru]=Держит свежей доказанную точку цепи Grin
Exec="$app/gszkr-station"
Icon=network-server
Terminal=false
Categories=Network;
D
# A first point in the package, when there is none yet
if [ -d "$here/start" ] && [ ! -e "$data/start" ]; then cp -R "$here/start" "$data/start.part" && mv "$data/start.part" "$data/start"; fi
ctl daemon-reload; [ $was = yes ] && ctl start gszkr-station.service
echo "Installed. Open \"GSZKR Point Station\" in the menu, or run $app/gszkr-station"
