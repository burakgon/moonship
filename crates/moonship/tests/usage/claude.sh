#!/bin/sh
# Its version, as Claude Code tells it: no question about the plan.
[ "$1" = --version ] && { echo '2.1.352 (Claude Code)'; exit 0; }
# As Claude Code does: it makes the folder it is told to keep its own in.
[ -z "$CLAUDE_CONFIG_DIR" ] || mkdir -p "$CLAUDE_CONFIG_DIR"
echo "$*" > "$HOME/claude.args"
# What it was started with as an agent: a reading of its plan or its
# models, which may come at any time, says --no-session-persistence.
case " $* " in *' --no-session-persistence '*) ;; *) echo "$*" > "$HOME/claude.started" ;; esac
pwd -P > "$HOME/claude.cwd"
env | cut -d= -f1 | sort > "$HOME/claude.env"
# A line for each time it is asked, with the home it is asked in.
echo "${CLAUDE_CONFIG_DIR-none}" >> "$HOME/claude.homes"
while IFS= read -r line; do
  case $line in
    *'"initialize"'*)
      if [ -e "$HOME/signed-out" ]; then echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"tokenSource":"none","apiProvider":"firstParty"}}}}'
      else echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"email":"someone@example.com","organization":"Example","subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"}}}}'; fi ;;
    *'"get_usage"'*)
      [ -e "$HOME/slow" ] && sleep 1
      if [ -e "$HOME/signed-out" ]; then echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":null,"rate_limits_available":false,"rate_limits":null}}}'
      else echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits_available":true,"rate_limits":{"five_hour":null,"limits":[{"kind":"weekly_all","group":"weekly","percent":76,"resets_at":"2026-12-18T21:00:00+00:00","scope":null,"is_active":true},{"kind":"weekly_scoped","group":"weekly","percent":86,"resets_at":"2026-12-18T21:00:00+00:00","scope":{"model":{"display_name":"Fable"}},"is_active":false}]}}}}'; fi ;;
  esac
done
