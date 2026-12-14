#!/bin/sh
# Synthetic provider for the disposable Android test hosts. It only reads
# from stdin and its private home. No user configuration or external calls.
set -eu
[ -f "$HOME/.moonship-android-fixture" ] || exit 78
case "${1:-}" in
  --no-daemon|--mcp-config|--standalone|--extension)
    # Report grants only. Never echo provider arguments or environment.
    browser=${MOONSHIP_TAB_BROWSER:-0}
    questions=${MOONSHIP_TAB_QUESTIONS:-0}
    case " $* ${OPENCODE_CONFIG_CONTENT:-} " in *--browser*) browser=1 ;; esac
    case " $* " in *" --settings "*|*"hooks.UserPromptSubmit="*) questions=1 ;; esac
    printf 'Interactive %s B%s Q%s\n' "${0##*/}" "$browser" "$questions"
    exec /bin/sh -i
    ;;
  resume|--resume|--session)
    # Keep a synthetic resumed terminal open without starting a provider.
    test -d "$HOME/Atlas" && test "$PWD" = "$HOME/Atlas" || exit 79
    printf 'Resumed sandbox %s\n' "$2"
    exec /bin/sh -i
    ;;
  app-server)
    read -r _ && read -r _ && read -r _
    echo '{"id":2,"result":{"data":[{"id":"orbit-1","displayName":"Orbit One","supportedReasoningEfforts":["low","high"],"defaultReasoningEffort":"low"},{"id":"orbit-2","displayName":"Orbit Two"}]}}'
    exit
    ;;
  exec)
    case " $* " in
      *" workspace-write "*) mode=assign ;;
      *" read-only "*) mode=ask ;;
      *) exit 77 ;;
    esac
    ;;
  "") mode="${MOONSHIP_MODE:-ask}" ;;
  *) exit 76 ;;
esac
input=$(cat)
current=$(printf '%s\n' "$input" | tail -1)
case "$current" in
  "Review the layout"|"Hold to review")
    if [ "$current" = "Hold to review" ]; then
      while [ ! -f "$HOME/release" ]; do sleep 0.05; done
    fi
    key=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
    printf '{"moonship":"%s","clarify":"Which platform should I review first?"}\n' "$key"
    ;;
  "Wait to stop") while :; do sleep 1; done ;;
  "Tablet")
    case "$input" in *"Which platform"*) ;; *) exit 72 ;; esac
    printf '## Review complete\n\n**Tablet** layout passed 12 checks.\n\n| Device | Tests |\n| :--- | ---: |\n| Tablet | 12 |\n| Phone | 18 |\n\n'
    printf 'Permission mode \140%s\140\n' "$mode"
    ;;
  "Confirm the model")
    case " $* " in
      *" --model orbit-1 "*"model_reasoning_effort=\"high\""*) echo 'Orbit One with high reasoning' ;;
      *) exit 74 ;;
    esac
    ;;
  *) printf 'Verified all 28 parsing fixtures. Permission mode %s\n' "$mode" ;;
esac
