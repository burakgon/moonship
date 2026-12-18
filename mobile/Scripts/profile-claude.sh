#!/bin/sh
# Claude Code for the flows of profiles (MS_TEST_PROFILES=1 or 2): tells what
# its plan has left, as the real one answers `get_usage`, signed out where its
# home has a file `signed-out`; the answer is the home's file `usage` where it
# has one, and the week's use its file `used` says; any other start is written
# down in $HOME/started with its home, and goes to the engine's chat stand-in.
home=${CLAUDE_CONFIG_DIR:-$HOME/.claude}
case " $* " in
*" --setting-sources "*)
    while IFS= read -r line; do
        case $line in
        *'"initialize"'*)
            if [ -e "$home/signed-out" ]; then
                echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"tokenSource":"none","apiProvider":"firstParty"}}}}'
            else
                echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"email":"someone@example.com","subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"}}}}'
            fi ;;
        *'"get_usage"'*)
            used=$(cat "$home/used" 2>/dev/null || echo 76)
            if [ -e "$home/signed-out" ]; then
                echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":null,"rate_limits_available":false,"rate_limits":null}}}'
            elif [ -e "$home/usage" ]; then
                cat "$home/usage"
            else
                echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits_available":true,"rate_limits":{"five_hour":null,"limits":[{"kind":"weekly_all","group":"weekly","percent":'"$used"',"resets_at":"2026-12-26T21:00:00+00:00","scope":null,"is_active":true},{"kind":"weekly_scoped","group":"weekly","percent":86,"resets_at":"2026-12-26T21:00:00+00:00","scope":{"model":{"display_name":"Fable"}},"is_active":false}]}}}}'
            fi ;;
        esac
    done
    exit 0 ;;
*" --no-session-persistence "*) ;;
*) echo "claude $* | home $home" >>"$HOME/started" ;;
esac
exec /usr/bin/perl "$HOME/claude.pl" "$@"
