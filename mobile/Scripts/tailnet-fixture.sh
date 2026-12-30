#!/bin/bash
# Run only under integration.sh, against a disposable SSH login: that computer
# is in a Tailscale network of tests alone then (tailnet/lab), as
# studio.moonship-lab.ts.net, and the app signs in there. No account is used,
# and nothing leaves this Mac.
set -euo pipefail
: "$MS_TEST_DIR" "$MS_TEST_PORT"
[[ "$MS_TEST_DIR" == *"/.moonship-check."* ]] || exit 2
mkfifo "$MS_TEST_DIR/tailnet-ends"
(cd "$(dirname "$0")/../../tailnet" && go build -o "$MS_TEST_DIR/tailnet-lab" ./lab)
ports=("tcp:22=127.0.0.1:$MS_TEST_PORT")
if [[ -n "${MS_TEST_LINK:-}" ]]; then
    # What carries the road begins as the first phone comes, at a port that is
    # known here: that leads there from the network, too.
    road=$(python3 -c 'import socket; s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
    printf '{"port":%s,"alone":true}\n' "$road" >"$MS_TEST_DIR/config/link/settings.json"
    ports+=("udp:$road=127.0.0.1:$road")
fi
"$MS_TEST_DIR/tailnet-lab" studio "${ports[@]}" <"$MS_TEST_DIR/tailnet-ends" >"$MS_TEST_DIR/tailnet" 2>"$MS_TEST_DIR/tailnet-log" &
lab=$!
# It stays until its input ends.
exec 9>"$MS_TEST_DIR/tailnet-ends"
trap 'exec 9>&-; wait "$lab" 2>/dev/null || true' EXIT
for _ in {1..200}; do
    if grep -q '^http' "$MS_TEST_DIR/tailnet"; then break; fi
    if ! kill -0 "$lab" 2>/dev/null; then cat "$MS_TEST_DIR/tailnet-log"; exit 1; fi
    sleep .05
done
MS_TEST_TAILNET=$(grep -m1 '^http' "$MS_TEST_DIR/tailnet")
export MS_TEST_TAILNET TEST_RUNNER_MS_TEST_TAILNET="$MS_TEST_TAILNET"
"$@" 9>&-
