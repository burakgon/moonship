#!/bin/bash
# detached.sh OUT COMMAND...: runs COMMAND as launchd's child (no Terminal among its ancestors), output to OUT, and "done EXIT" at the end.
source "$(dirname "$0")/private.sh" || exit 2
check_private "${HOME%/home}"
export CFFIXED_USER_HOME="$HOME"
unset XDG_CONFIG_HOME XDG_STATE_HOME XDG_RUNTIME_DIR
out=$1; shift
/usr/bin/perl -MPOSIX -e 'my $out = shift; defined(my $p = fork) or die; exit 0 if $p; POSIX::setsid(); defined($p = fork) or die; exit 0 if $p; sleep 1; system("/usr/bin/python3", "-I", shift, shift) == 0 or exit 2; open STDIN, "<", "/dev/null"; open STDOUT, ">", $out; open STDERR, ">&STDOUT"; my $code = system(@ARGV); print "done ", $code >> 8, "\n"; exit 0' "$out" "$guard" "${HOME%/home}" /usr/bin/env -u MOONSHIP_EXE -u MOONSHIP_GUIDE -u MOONSHIP_PROFILE -u MOONSHIP_PROFILE_KEEP -u MOONSHIP_TERMINAL -u OSC7577_TOKEN "$@"
