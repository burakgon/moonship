#!/bin/bash
# What you started survives: tries it on this computer, and prints the table
# of docs/survives.md with yes or no in each place, the version and the day.
#
#   tools/survives.sh           # builds Moonship's tests and runs those below
#   tools/survives.sh --write   # and writes the version and the day into the
#                               # page, for the rows that were shown whole
#
# It takes minutes. It needs what building Moonship needs and nothing else: no
# agent, no account, no password. No window is shown, your own Moonship is
# left alone, and the folders of the tests are gone afterwards. The restart of
# a real system and the power cut take Linux with qemu: elsewhere the table
# says that they were not tried. Ends with 1 where something says no.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
page=docs/survives.md

# Each row of the page, and under it which tests show which of its columns.
# A row's name and its columns are held against the page before anything runs.
list() {
    cat <<'EOF'
You quit Moonship
  programs,chats,words,waits  e2e  chat::survives::a_quit_leaves_the_programs_the_words_not_sent_and_the_message_that_waits
  words  bridges  desktop::talking::a_draft_stays_with_its_chat_when_the_window_closes
Its window is killed
  programs,chats,words,waits  e2e  chat::survives::a_kill_of_the_window_leaves_the_programs_the_words_not_sent_and_the_message_that_waits
  chats  e2e  chat::claude::a_kill_of_the_agent_the_window_or_the_core_in_a_turn_loses_nothing_said_and_sends_nothing_twice
You force it to quit, as from the Dock
  programs,chats,words,waits  e2e  chat::survives::a_kill_of_the_window_leaves_the_programs_the_words_not_sent_and_the_message_that_waits
  programs,chats,words,waits  bridges/Darwin  desktop::wanted::a_mac_that_ends_the_window_with_all_it_began_leaves_the_terminals_and_the_links
  programs,chats,words,waits  bridges/Linux  desktop::wanted::on_linux_the_terminals_and_the_links_are_begun_in_units_of_their_own_where_systemd_makes_them
  waits  e2e  chat::follow::a_follower_is_begun_apart_from_the_window_and_a_terminal_without_an_agent_holds_no_chat
Moonship updates itself
  programs,chats,words,waits  e2e  chat::survives::an_update_leaves_the_programs_the_words_not_sent_and_the_message_that_waits
  programs  e2e  no_output_is_lost_or_repeated_across_a_handoff
  chats  e2e  chat::care::once_quiet_after_an_update_the_program_renews_itself_in_place_from_its_journal
  programs  e2e  asleep::it_sleeps_on_through_an_update_a_crash_and_a_restart
  programs  e2e  asleep::one_on_its_way_awake_gets_there_through_a_crash_and_an_update
Its engine is killed
  programs,chats,words,waits  e2e  chat::survives::a_kill_of_the_engine_leaves_the_programs_the_words_not_sent_and_the_message_that_waits
  programs  e2e  programs_survive_a_core_crash_and_their_screens_come_back
  programs  e2e  a_core_crash_loses_no_history_however_much_output_came_before
  chats  e2e  chat::claude::a_kill_of_the_agent_the_window_or_the_core_in_a_turn_loses_nothing_said_and_sends_nothing_twice
  waits  e2e  chat::follow::a_message_waiting_while_claude_code_asks_outlives_moonship_out_of_reach_and_goes_once_it_asks_no_more
  programs  e2e  asleep::it_sleeps_on_through_an_update_a_crash_and_a_restart
  programs  e2e  asleep::one_on_its_way_awake_gets_there_through_a_crash_and_an_update
Its background program is killed
  programs,chats,words,waits  e2e  chat::survives::a_kill_of_the_keeper_brings_back_the_tabs_the_chat_the_words_not_sent_and_the_message_that_waits
  programs,chats,words  bridges  desktop::keeper_ended::a_killed_keeper_gives_way_to_another_with_the_tabs_the_chat_and_its_draft_and_it_is_said_once
  programs  e2e  asleep::it_sleeps_on_through_an_update_a_crash_and_a_restart
The computer restarts
  programs,chats,words,waits  e2e  chat::survives::a_restart_brings_back_the_tabs_the_chat_the_words_not_sent_and_the_message_that_waits
  programs  e2e  after_a_reboot_the_terminals_come_back_where_they_sat_each_in_its_folder_once_asked
  programs  e2e  claude_code_comes_back_in_its_conversation_after_a_reboot_by_its_hook
  programs  e2e  chat::agy::an_antigravity_comes_back_with_the_conversation_it_showed_after_a_reboot
  programs  e2e  chat::survives::a_codex_a_pi_and_an_opencode_go_on_with_their_conversations_after_each_restart_by_their_own_word
  programs  e2e  chat::survives::an_opencode_that_does_not_tell_how_it_goes_on_comes_back_as_a_shell_in_its_folder
  programs  e2e  asleep::it_sleeps_on_through_an_update_a_crash_and_a_restart
  chats  e2e  chat::care::after_a_reboot_a_chat_comes_back_whole_and_nothing_starts_by_itself
  waits  e2e  chat::follow::messages_that_wait_beside_a_terminal_are_there_once_after_the_computer_restarted
  programs,chats,words,waits  computer  restart
The power goes out
  programs,chats,words,waits  computer  power
The disk is full
  programs,chats,words  e2e  chat::survives::a_full_disk_ends_no_program_and_costs_neither_the_layout_nor_a_word
  programs  e2e  chat::survives::a_full_disk_keeps_an_agent_awake_and_loses_none_that_sleeps
  programs  e2e/Linux  chat::survives::after_a_restart_with_a_full_disk_the_tabs_come_back
  programs  e2e  chat::survives::after_a_restart_with_a_full_disk_that_has_the_files_of_the_login_too_the_window_says_so_and_goes_on_with_room
You log out of your Mac and in again
  programs  bridges  desktop::another_login::a_core_of_another_login_is_asked_about_as_the_window_starts_and_later_leaves_a_row
  programs  bridges  desktop::another_login::started_again_every_tab_comes_back_in_its_folder_and_the_other_login_holds_nothing
  chats,words,waits  bridges  desktop::another_login::a_chat_comes_back_with_the_words_in_its_field_and_the_message_that_waits
The connection to another computer breaks
  programs  bridges  a_lost_transport_and_a_core_handoff_preserve_the_program_and_do_not_repeat_input
  programs  bridges  a_short_outage_with_input_in_flight_keeps_the_same_route_and_delivers_the_line_once
  chats,waits  bridges  a_bridge_killed_in_the_middle_of_a_turn_loses_nothing_said_and_sends_nothing_twice
  words  bridges  desktop::talking::what_was_sent_as_the_connection_went_stands_as_not_sent_when_the_window_opens_again
EOF
}

# Short, as the sockets of the tests lie in it, and as programs are told it: a
# Mac's /tmp is a link.
work=$(cd "$(mktemp -d /tmp/ms.XXXXXX)" && pwd -P) || exit 2
# What still runs of the tests: all they start has their folder in its
# environment. A Mac tells that of every program but its own, which end with
# the Terminal they are in.
running() {
    if [ -d /proc/self ]; then
        grep -lsF "=$work" /proc/[0-9]*/environ | cut -d / -f 3
    else
        ps -axEww -o pid=,command= | awk -v at="${work#/}" 'index($0, "=/" at) { print $1 }'
    fi
}
clear_up() {
    # Each test ends its own Moonship, but for one that was stopped halfway.
    for _ in 1 2 3 4 5; do
        those=$(running)
        [ "$those" ] || break
        # shellcheck disable=SC2086
        kill -KILL $those 2> /dev/null
        sleep 1
    done
    # The small disks of a Mac.
    mount | sed -n "s|^/dev/.* on \(.*$work/ms-disk-[0-9-]*\) (.*|\1|p" | while read -r disk; do
        hdiutil detach -quiet -force "$disk"
    done
    rm -rf "$work"
}
trap clear_up EXIT
trap 'exit 130' INT TERM

list | sed "s|/$(uname -s) | |" | grep -v '^  [a-z,]*  [a-z0-9]*/' > "$work/list"

# The rows the page has, each with the columns it promises something in. What it
# says of other things stands in tables of their own.
awk -F ' *[|] *' '!/^[|]/ { here = 0 } $2 == "What happens" { here = 1; next } here && !/^[|]-/ {
    split("programs chats words waits", names, " "); has = ""
    for (n = 1; n <= 4; n++) if ($(n + 2) != "–") has = has " " names[n]
    print $2 ":" has
}' "$page" > "$work/promised"
awk 'function row() { if (name != "") { all = ""; for (n = 1; n <= 4; n++) if (has[names[n]]) all = all " " names[n]; print name ":" all } split("", has) }
    BEGIN { split("programs chats words waits", names, " ") }
    /^[^ ]/ { row(); name = $0; next }
    { n = split($1, those, ","); for (; n; n--) has[those[n]] = 1 }
    END { row() }' "$work/list" > "$work/shown"
if ! diff "$work/promised" "$work/shown" >&2; then
    echo "$page (<) and the list in $0 (>) do not name the same rows and columns." >&2
    exit 2
fi

# This may run in a Terminal of Moonship's own, where whatever runs counts as
# a program and not as a person: the tests get a session for themselves with
# nobody above it, which an interrupt here ends too.
for name in $(compgen -e | grep '^MOONSHIP'); do unset "$name"; done
apart() {
    perl -MPOSIX=setsid -e '
        pipe my $told, my $tell or die "$!\n";
        my $session = fork // die "$!\n";
        if (!$session) {
            setsid;
            exit if fork;
            my $code = system { $ARGV[0] } @ARGV;
            print $tell $code >> 8 || $code & 127;
            exit;
        }
        close $tell;
        $SIG{$_} = sub { kill "TERM", -$session } for "INT", "TERM";
        exit(<$told> // 1)' "$@"
}

screen=()
if [ "$(uname -s)" = Linux ] && command -v xvfb-run > /dev/null; then
    screen=(xvfb-run -a -s "-screen 0 1920x1440x24 -noreset")
fi

# Each test by name, whether it passed: NAME, a tab, ok, FAILED or what kept
# it from being tried.
: > "$work/results"
for suite in e2e bridges; do
    cargo test --locked -p moonship --test $suite --no-run 2>&1 | tee "$work/build" >&2 || exit 2
    [ $suite = e2e ] && tests=$(sed -n 's/.*Executable .*(\(.*\))$/\1/p' "$work/build")
    names=$(awk -v suite=$suite '/^ / && $2 == suite { print $3 }' "$work/list" | sort -u)
    echo "Running $(echo "$names" | wc -l | tr -d ' ') tests of $suite" >&2
    # shellcheck disable=SC2086
    TMPDIR=$work apart ${screen[@]+"${screen[@]}"} cargo test --locked -p moonship --test $suite -- --exact --include-ignored --show-output --test-threads=4 $names > "$work/$suite" 2>&1 < /dev/null
    awk '/^test .* [.][.][.] (ok|FAILED)$/ { state[$2] = $4 }
        /^---- .* stdout ----$/ { of = $2 }
        /^NOT RUN: / { state[of] = substr($0, 10) }
        END { for (name in state) print name "\t" state[name] }' "$work/$suite" >> "$work/results"
    grep -q '^test result: ok' "$work/$suite" || cat "$work/$suite" >&2
done
python3 -I tools/test-restart.py "$tests" | awk '{ of = $1; sub(/^[a-z]* /, ""); sub(/^skipped: /, ""); print of "\t" ($0 == "yes" ? "ok" : $0 == "no" ? "FAILED" : $0) }' >> "$work/results"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# What followed a version is not that version.
released=$(git rev-parse --quiet --verify "v$version^{commit}" 2> /dev/null) && [ "$released" != "$(git rev-parse HEAD)" ] && version="after $version"
awk -v version="$version" -v day="$(date +%F)" -v whole="$work/whole" -F '\t' '
    function cell(name) { return no[name] ? "no" : yes[name] ? "yes" : "–" }
    function row() {
        if (name == "") return
        line = cell("programs") cell("chats") cell("words") cell("waits")
        tried = line ~ /yes|no/
        print "| " name " | " cell("programs") " | " cell("chats") " | " cell("words") " | " cell("waits") " | " (tried ? version " | " day : "– | –") " |"
        if (line !~ /no/ && line ~ /yes/ && !left) print name > whole
        split("", yes); split("", no); left = 0
    }
    BEGIN {
        print "| What happens | Programs and their screens | Chats | Words not sent | A message that waits | Version | Day |"
        print "|---|---|---|---|---|---|---|"
    }
    FNR == NR { state[$1] = $2; next }
    /^[^ ]/ { row(); name = $0; next }
    {
        split($0, part, " +"); n = split(part[2], columns, ",")
        is = (part[4] in state) ? state[part[4]] : "FAILED"
        for (; n; n--) if (is == "ok") yes[columns[n]] = 1; else if (is == "FAILED") no[columns[n]] = 1
        if (is == "FAILED") wrong = wrong "\nDid not pass: " part[4]
        else if (is != "ok") { left = 1; if (!said[name is]++) skipped = skipped "\n" name ": " (part[3] == "computer" && part[4] == "restart" ? "shown by ending every program and starting Moonship again; no system was restarted: " : "not tried: ") is }
    }
    END { row(); if (skipped wrong != "") print skipped wrong; exit wrong != "" }
' "$work/results" "$work/list"
passed=$?

if [ "${1:-}" = --write ] && [ -e "$work/whole" ]; then
    awk -v version="$version" -v day="$(date +%F)" -F ' *[|] *' '
        FNR == NR { whole[$0] = 1; next }
        /^[|]/ && $2 in whole { print "| " $2 " | " $3 " | " $4 " | " $5 " | " $6 " | " version " | " day " |"; next }
        { print }' "$work/whole" "$page" > "$work/page" && cat "$work/page" > "$page"
fi
exit $passed
