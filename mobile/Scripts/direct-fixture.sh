#!/bin/bash
# Run only under integration.sh, against a disposable SSH login.
set -euo pipefail
: "$MS_TEST_DIR" "$MS_TEST_BIN" "$MOONSHIP_RUNTIME_DIR"
[[ "$MS_TEST_DIR" == "$HOME"/.moonship-check.* && "$MOONSHIP_RUNTIME_DIR" == "$MS_TEST_DIR/run" ]] || exit 2
export MS_DIRECT_FIXTURE="$MS_TEST_DIR"
host="${MS_DIRECT_HOST:-$PWD/mobile/Host/.build/debug/moonship-direct}"
[[ -x "$host" ]] || { echo 'Build mobile/Host first.' >&2; exit 2; }
tools="$MS_TEST_DIR/Applications/Moonship.app/Contents/Helpers"
mkdir -p "$tools" "$MS_TEST_DIR/.local/bin"
# The UI test can request the inventory without reading a real tailnet.
cat >"$MS_TEST_DIR/.local/bin/tailscale" <<'INVENTORY'
#!/bin/bash
[[ "$*" == "status --json" ]] || exit 1
cat <<'STATUS'
{"BackendState":"Running","Self":{"Online":true,"HostName":"Studio","OS":"macOS","TailscaleIPs":["100.96.0.4"],"DNSName":"studio.example.ts.net."},"Peer":{"1":{"Online":true,"HostName":"Atlas","DNSName":"atlas.example.ts.net.","OS":"linux","TailscaleIPs":["fd7a:115c:a1e0::5","100.96.1.7"],"sshHostKeys":["demo"]},"2":{"Online":false,"HostName":"Offline","TailscaleIPs":["100.96.1.9"]},"3":{"Online":true,"HostName":"Pocket","OS":"iOS","TailscaleIPs":["100.96.1.6"]},"4":{"Online":true,"HostName":"Orion","OS":"macOS","TailscaleIPs":["100.96.1.8"]},"5":{"Online":true,"HostName":"Not on tailnet","TailscaleIPs":["127.0.0.1"]},"6":{"Online":true,"Expired":true,"TailscaleIPs":["100.96.4.5"]}}}
STATUS
INVENTORY
chmod 700 "$MS_TEST_DIR/.local/bin/tailscale"
cat >"$tools/moonship-direct" <<EOF
#!/bin/bash
set -eu
[[ "\$HOME" == "$MS_TEST_DIR" && "\$MOONSHIP_RUNTIME_DIR" == "$MS_TEST_DIR/run" ]] || exit 1
export MS_DIRECT_FIXTURE="$MS_TEST_DIR"
exec "$host" "\$@"
EOF
chmod 700 "$tools/moonship-direct"
port=$(python3 -I -c 'import socket; s=socket.socket(type=socket.SOCK_DGRAM); s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
printf '{"addresses":["127.0.0.1"],"port":%d,"advertise":false,"screens":true,"input":true,"directory":true,"web":true}' "$port" | "$host" configure
[[ -r "$MS_TEST_DIR/Direct/settings.json" ]] || exit 3
"$host" serve >"$MS_TEST_DIR/direct.log" 2>&1 &
server=$!
cleanup() {
    # A test may have left it standing still.
    kill -CONT "$server" 2>/dev/null || true
    kill "$server" 2>/dev/null || true
    wait "$server" 2>/dev/null || true
}
trap cleanup EXIT
for i in {1..50}; do
    if /usr/sbin/lsof -nP -a -p "$server" -iUDP >"$MS_TEST_DIR/ports";then break;fi
    sleep .1
done
grep -q "127.0.0.1:$port" "$MS_TEST_DIR/ports"
if grep -q "\*:$port" "$MS_TEST_DIR/ports"; then exit 3; fi
# A flow changes what is shared, and reads what reached this computer, in the
# folder it stands in: the runner has this under the name without its prefix.
export TEST_RUNNER_MS_TEST_SCREENS="$MS_TEST_DIR"
"$@"
