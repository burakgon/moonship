#!/bin/sh
# Codex for the README's pictures: a quiet screen, and to Moonship's
# questions, as its server answers them, the models it has and what its
# plan has left.
[ "$1" = app-server ] || exec cat
resets=$(($(/bin/date +%s) + 3 * 86400))
while IFS= read -r line; do
  case $line in
    *'"initialize"'*) echo '{"id":1,"result":{"userAgent":"stand-in"}}' ;;
    *'"model/list"'*) echo '{"id":2,"result":{"data":[{"id":"gpt-5.5-codex","model":"gpt-5.5-codex","displayName":"GPT-5.5 Codex","isDefault":true,"defaultReasoningEffort":"medium","supportedReasoningEfforts":[{"reasoningEffort":"low"},{"reasoningEffort":"medium"},{"reasoningEffort":"high"}]}]}}' ;;
    *'"account/rateLimits/read"'*) echo '{"id":2,"result":{"rateLimits":{"limitId":"codex","planType":"plus","primary":{"usedPercent":41,"windowDurationMins":10080,"resetsAt":'"$resets"'},"secondary":null}}}' ;;
  esac
done
