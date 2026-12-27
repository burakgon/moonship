#!/bin/bash
# Run under integration.sh, with integration.sh and all that follows it once
# more behind it: this computer is then another one of the person's,
# "workbench", and the app knows both. It has a project that the first does
# not, cloned from GitHub's stand-in (MS_TEST_STARTS=1), with a file that Git
# keeps to itself.
set -euo pipefail
: "$MS_TEST_DIR" "$MS_TEST_BIN" "$MS_TEST_PORT" "$MS_TEST_HOST_KEY" "$MS_TEST_USER"
[[ "$MS_TEST_DIR" == "$HOME"/.moonship-check.* && "$MOONSHIP_RUNTIME_DIR" == "$MS_TEST_DIR/run" ]] || exit 2
[[ -d "$MS_TEST_DIR/far/ada/gum.git" ]] || { echo "Use it with MS_TEST_STARTS=1." >&2; exit 2; }
(
    export HOME="$MS_TEST_DIR" SHELL=/bin/sh XDG_CONFIG_HOME="$MS_TEST_DIR/.config"
    mkdir -p "$HOME/.local/bin" "$HOME/Developer"
    ln -sf "$MS_TEST_BIN" "$HOME/.local/bin/moonship"
    export PATH="$HOME/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
    git clone -q https://github.com/ada/gum "$HOME/Developer/gum"
    printf 'KEY=workbench\n' >"$HOME/Developer/gum/.env"
    cd "$HOME/Developer/gum"
    "$MS_TEST_BIN" open --tab -- /bin/sh -i >/dev/null
    "$MS_TEST_BIN" projects add "$HOME/Developer/gum" >/dev/null
)
export MS_TEST_FAR="$MS_TEST_DIR/card.json"
python3 -I - "$MS_TEST_FAR" <<'PY'
import json, os, pathlib, sys
env = os.environ
card = dict(port=int(env["MS_TEST_PORT"]), user=env["MS_TEST_USER"], name="workbench", mode="Moonship",
            fingerprint=env["MS_TEST_HOST_KEY"], key=pathlib.Path(env["MS_TEST_DIR"], "viewer").read_text())
pathlib.Path(sys.argv[1]).write_text(json.dumps(card))
PY
"$@"
