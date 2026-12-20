# Source before launching tools. Only a new lab may create its directories.
umask 077
guard=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)/check-private.py || exit 2
check_private() { /usr/bin/python3 -I "$guard" "$@" || exit 2; }
private_paths() {
  export HOME="$1/home" TMPDIR="$1/tmp" CFFIXED_USER_HOME="$1/home"
  export MOONSHIP_RUNTIME_DIR="$1/home/run" MOONSHIP_SETTINGS="$1/home/config/settings" MOONSHIP_RESTORE="$1/home/state/restore"
  check_private "$@"
}
