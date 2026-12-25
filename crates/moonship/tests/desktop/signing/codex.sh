#!/bin/sh
# Codex as far as a sign-in goes, in the words of 0.180.0. Each home has a
# login of its own: here the address of who signed in, in a file.
own=${CODEX_HOME:-$HOME/.codex}
[ "$1" = --version ] && { echo 'codex-cli 0.180.0'; exit 0; }
mkdir -p "$own"
if [ "$*" = 'login --device-auth' ]; then
  echo "${own##*/} $* browser=$BROWSER" >> "$HOME/sign-ins"
  printf '\nWelcome to Codex [v\033[90m0.180.0\033[0m]\n\033[90mOpenAI'\''s command-line coding agent\033[0m\n\nFollow these steps to sign in with ChatGPT using device code authorization:\n\n1. Open this link in your browser and sign in to your account\n   \033[94mhttps://auth.openai.com/codex/device\033[0m\n\n2. Enter this one-time code \033[90m(expires in 15 minutes)\033[0m\n   \033[94mLAB1-23456\033[0m\n\n\033[90mContinue only if you started this login in Codex. If a website or another person gave you this code, cancel.\033[0m\n\n'
  # Until it is typed on the page.
  while [ ! -e "$HOME/typed" ]; do sleep 0.05; done
  rm -f "$HOME/typed"
  if [ -s "$HOME/authorizes" ]; then cat "$HOME/authorizes" > "$own/signed-in"; else echo 'alex@example.com' > "$own/signed-in"; fi
  echo 'Successfully logged in'
  exit 0
fi
[ "$*" = app-server ] || exec cat
while IFS= read -r line; do
  who=$(cat "$own/signed-in" 2>/dev/null)
  case $line in
    *'"initialize"'*) echo '{"id":1,"result":{"userAgent":"stand-in"}}' ;;
    *'"account/read"'*)
      if [ -z "$who" ]; then echo '{"id":4,"result":{"account":null,"requiresOpenaiAuth":true}}'
      else printf '{"id":4,"result":{"account":{"type":"chatgpt","email":"%s","planType":"plus"},"requiresOpenaiAuth":true}}\n' "$who"; fi ;;
    *'"account/rateLimits/read"'*)
      if [ -z "$who" ]; then echo '{"error":{"code":-32600,"message":"codex account authentication required to read rate limits"},"id":2}'
      else echo '{"id":2,"result":{"rateLimits":{"limitId":"codex","planType":"plus","primary":{"usedPercent":21,"windowDurationMins":10080,"resetsAt":1798837200},"secondary":null}}}'; fi ;;
    *'"getAuthStatus"'*) echo '{"id":3,"result":{"authMethod":null,"authToken":null,"requiresOpenaiAuth":true}}' ;;
  esac
done
