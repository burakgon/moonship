#!/bin/sh
# Claude Code as far as a sign-in goes, in the words of 2.1.358. Each home
# has a login of its own: here the address of who signed in, in a file.
own=${CLAUDE_CONFIG_DIR:-$HOME/.claude}
[ "$1" = --version ] && { echo '2.1.358 (Claude Code)'; exit 0; }
mkdir -p "$own"
if [ "$1 $2" = 'auth login' ]; then
  hint=; [ "$3" = --email ] && hint=$4
  echo "${own##*/} $* browser=$BROWSER" >> "$HOME/sign-ins"
  page="https://claude.ai/oauth/authorize?z-0WqS7kCbUcuUEyyx716zC8QC1ihyssrPS_dskV0968M&login_hint=$(printf %s "$hint" | sed 's/@/%40/')"
  [ -s "$HOME/other-page" ] && page=$(cat "$HOME/other-page")
  echo 'Opening browser to sign in…'
  echo "If the browser didn't open, visit:"
  printf '\033]8;;%s\007\033[94m%s\033[39m\033]8;;\007\n' "$page" "$page"
  printf 'Paste code here if prompted > '
  IFS= read -r code
  case $code in
    right*) ;;
    *) echo 'Login failed: Request failed with status code 400'; exit 1 ;;
  esac
  echo 'Finishing sign-in…'
  # Who pressed Authorize on the page: whom it was offered, or another.
  if [ -s "$HOME/authorizes" ]; then cat "$HOME/authorizes" > "$own/signed-in"; else echo "$hint" > "$own/signed-in"; fi
  echo 'Login successful.'
  exit 0
fi
if [ "$1 $2" = 'auth status' ]; then
  who=$(cat "$own/signed-in" 2>/dev/null)
  [ -n "$who" ] || { printf '{\n  "loggedIn": false,\n  "authMethod": "none"\n}\n'; exit 1; }
  echo "${own##*/}" >> "$HOME/statuses"
  printf '{\n  "loggedIn": true,\n  "authMethod": "claude.ai",\n  "loginExpiresAt": %s,\n  "email": "%s"\n}\n' "$(cat "$own/ends" 2>/dev/null || echo null)" "$who"
  exit 0
fi
case " $* " in
  *' stream-json '*) ;;
  *) echo "${own##*/} $* asks-nothing=$CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS" >> "$HOME/starts"; exec cat ;;
esac
while IFS= read -r line; do
  who=$(cat "$own/signed-in" 2>/dev/null)
  case $line in
    *'"initialize"'*)
      if [ -z "$who" ]; then echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"tokenSource":"none","apiProvider":"firstParty"}}}}'
      else printf '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"email":"%s","subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"},"models":[{"value":"default","resolvedModel":"claude-opus-5-5"},{"value":"opus","resolvedModel":"claude-opus-5-5","displayName":"Opus 5.5","supportedEffortLevels":["low","medium","high","xhigh","max"]},{"value":"sonnet","resolvedModel":"claude-sonnet-5","displayName":"Sonnet 5","supportedEffortLevels":["low","medium","high"]}],"claude_code_version":"2.1.358"}}}\n' "$who"; fi ;;
    *'"get_usage"'*)
      if [ -z "$who" ]; then echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":null,"rate_limits_available":false,"rate_limits":null}}}'
      else echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits_available":true,"rate_limits":{"five_hour":null,"limits":[{"kind":"weekly_all","group":"weekly","percent":38,"resets_at":"2026-12-29T21:00:00+00:00","scope":null,"is_active":true}]}}}}'; fi ;;
  esac
done
