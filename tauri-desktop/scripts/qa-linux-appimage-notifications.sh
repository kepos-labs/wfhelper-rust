#!/usr/bin/env bash
# Replay the original c722c383 Debian-only D-Bus gates against the exact AppImage.
set -euo pipefail
if (($# != 3)); then
  echo "Usage: $0 /path/to/candidate.AppImage /path/to/c722c383-repo /scratch/directory" >&2
  exit 2
fi
executable=$(realpath "$1")
repo=$(realpath "$2")
scratch=$(realpath "$3")
[[ -x $executable && -d $scratch ]]
[[ $(git -C "$repo" rev-parse HEAD) == c722c383d8d050e9a2a651a538c4654549b0f522 ]]

test_root=$(mktemp -d "$scratch/arbitration.XXXXXX")
echo "Isolated traces: $test_root"
config="$test_root/config/lab.kepos.wfhelper"
mkdir -p "$config" "$test_root/data" "$test_root/cache"
python3 - "$config/arbitration-reminders.json" <<'PY'
import json, sys, time
start = int(time.time() * 1000) + 180_000
with open(sys.argv[1], "w") as file:
    json.dump({"rows": [{"key": f"{start}:SolNode1", "start": start,
                         "node": "Hydron (essai CI)", "sent": False}]}, file)
PY
XDG_CONFIG_HOME="$test_root/config" XDG_DATA_HOME="$test_root/data" XDG_CACHE_HOME="$test_root/cache" \
  APPIMAGE_EXTRACT_AND_RUN=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 xvfb-run -a dbus-run-session -- bash -euo pipefail -s -- "$test_root" "$executable" "$repo" <<'BASH'
log="$1/notifications.log"
# Start the notification service before the app so the first reminder is observed.
monitor=''
app=''
stop_processes() {
  for pid in "$app" "$monitor"; do
    if [[ -n "$pid" ]]; then if [[ $pid == "$app" ]]; then kill -TERM -- "-$pid" 2>/dev/null || true; else kill "$pid" 2>/dev/null || true; fi; fi
  done
}
trap stop_processes EXIT
timeout 10 gdbus call --session --dest org.freedesktop.Notifications \
  --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications.GetServerInformation
stdbuf -oL dbus-monitor --session "type='method_call',interface='org.freedesktop.Notifications',member='Notify'" > "$log" &
monitor=$!
for ((attempt=0; attempt<50; attempt++)); do
  if grep -Fq 'NameAcquired' "$log"; then break; fi
  sleep 0.1
done
grep -Fq 'NameAcquired' "$log"
setsid "$2" &
app=$!
for ((attempt=0; attempt<80; attempt++)); do
  if grep -Fq 'Hydron (essai CI)' "$log"; then break; fi
  kill -0 "$app"
  sleep 0.25
done
grep -Fq 'Arbitrage à venir' "$log"
grep -Fq 'Hydron (essai CI)' "$log"
# A scheduled worker ticks every five seconds while this reminder exists.
sleep 6
test "$(grep -Fc 'member=Notify' "$log")" -eq 1
echo 'The packaged app delivered one Arbitration reminder to the Linux notification service.'
BASH

test_root=$(mktemp -d "$scratch/baro.XXXXXX")
echo "Isolated traces: $test_root"
mkdir -p "$test_root/config" "$test_root/data" "$test_root/cache"
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj '/CN=WFHelper CI Only' \
  -keyout "$test_root/ca.key" -out "$test_root/ca.crt" 2>/dev/null
openssl req -new -newkey rsa:2048 -nodes -subj '/CN=api.warframestat.us' \
  -keyout "$test_root/server.key" -out "$test_root/server.csr" 2>/dev/null
printf 'subjectAltName=DNS:api.warframestat.us\nextendedKeyUsage=serverAuth\n' > "$test_root/server.ext"
openssl x509 -req -in "$test_root/server.csr" -CA "$test_root/ca.crt" -CAkey "$test_root/ca.key" \
  -CAcreateserial -days 1 -extfile "$test_root/server.ext" -out "$test_root/server.crt"
XDG_CONFIG_HOME="$test_root/config" XDG_DATA_HOME="$test_root/data" XDG_CACHE_HOME="$test_root/cache" \
  APPIMAGE_EXTRACT_AND_RUN=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 xvfb-run -a dbus-run-session -- bash -euo pipefail -s -- "$test_root" "$executable" "$repo" <<'BASH'
root=$1
proxy='' monitor='' app=''
stop_processes() {
  for pid in "$app" "$monitor" "$proxy"; do
    if [[ -n "$pid" ]]; then if [[ $pid == "$app" ]]; then kill -TERM -- "-$pid" 2>/dev/null || true; else kill "$pid" 2>/dev/null || true; fi; fi
  done
}
trap stop_processes EXIT
/usr/bin/python3 "$3"/tauri-desktop/scripts/smoke-world-notification-fixture.py "$root" &
proxy=$!
for ((attempt=0; attempt<50; attempt++)); do
  if [[ -s "$root/proxy-port" ]]; then break; fi
  kill -0 "$proxy"
  sleep 0.1
done
port=$(cat "$root/proxy-port")
timeout 10 gdbus call --session --dest org.freedesktop.Notifications \
  --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications.GetServerInformation
gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus \
  --method org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled "<true>" >/dev/null
log="$root/notifications.log"
stdbuf -oL dbus-monitor --session "type='method_call',interface='org.freedesktop.Notifications',member='Notify'" > "$log" &
monitor=$!
for ((attempt=0; attempt<50; attempt++)); do
  if grep -Fq 'NameAcquired' "$log"; then break; fi
  sleep 0.1
done
grep -Fq 'NameAcquired' "$log"
# The test CA and loopback proxy are scoped to this process. The proxy serves only WFCD's /pc.
HTTPS_PROXY="http://127.0.0.1:$port" SSL_CERT_FILE="$root/ca.crt" NO_PROXY='localhost,127.0.0.1' \
  setsid "$2" &
app=$!
/usr/bin/python3 "$3"/tauri-desktop/scripts/smoke-linux-desktop.py world-notification
for ((attempt=0; attempt<80; attempt++)); do
  if grep -Fq 'Relais test CI Monde' "$log"; then break; fi
  kill -0 "$app"
  sleep 0.25
done
grep -Fq 'Départ de Baro Ki’Teer' "$log"
grep -Fq 'Relais test CI Monde · dans ' "$log"
ledger="$root/config/lab.kepos.wfhelper/world-expirations.json"
python3 - "$ledger" <<'PY'
import json, sys
with open(sys.argv[1]) as file:
    claims = json.load(file)
assert len(claims) == 1 and claims[0]["id"] == "baro:departure", claims
PY
test "$(grep -Fc 'member=Notify' "$log")" -eq 1
echo 'The installed app delivered one World reminder to the Linux notification service.'
BASH
