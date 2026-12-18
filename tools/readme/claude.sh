#!/bin/sh
# Claude Code for the README's pictures: a quiet screen, and to Moonship's
# questions the models it has and what the plan of the account in its
# folder has left. The usual account has little left, the other plenty.
case " $* " in *" --no-session-persistence "*) ;; *) exec cat ;; esac
if [ -n "$CLAUDE_CONFIG_DIR" ]; then week=19 scoped=6; else week=88 scoped=41; fi
resets=$(/bin/date -u -v+2d '+%Y-%m-%dT06:00:00+00:00')
levels='["low","medium","high","max"]'
while IFS= read -r line; do
  id=$(printf '%s' "$line" | /usr/bin/sed -n 's/.*"request_id":"\([a-z]*\)".*/\1/p')
  case $line in
    *'"initialize"'*)
      printf '%s\n' '{"type":"control_response","response":{"subtype":"success","request_id":"'"$id"'","response":{"account":{"subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"},"models":[{"value":"default","resolvedModel":"claude-opus-5-5"},{"value":"opus","resolvedModel":"claude-opus-5-5","displayName":"Opus 5.5","supportedEffortLevels":'"$levels"'},{"value":"sonnet","resolvedModel":"claude-sonnet-5-5","displayName":"Sonnet 5.5","supportedEffortLevels":'"$levels"'},{"value":"haiku","resolvedModel":"claude-haiku-5-5","displayName":"Haiku 5.5","supportedEffortLevels":["low","high"]}]}}}' ;;
    *'"get_usage"'*)
      printf '%s\n' '{"type":"control_response","response":{"subtype":"success","request_id":"'"$id"'","response":{"subscription_type":"max","rate_limits_available":true,"rate_limits":{"five_hour":null,"limits":[{"kind":"weekly_all","group":"weekly","percent":'"$week"',"resets_at":"'"$resets"'","scope":null,"is_active":true},{"kind":"weekly_scoped","group":"weekly","percent":'"$scoped"',"resets_at":"'"$resets"'","scope":{"model":{"display_name":"Opus"}},"is_active":false}]}}}}' ;;
  esac
done
