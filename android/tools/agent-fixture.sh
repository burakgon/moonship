#!/bin/sh
# Synthetic provider for the disposable Android test hosts. It only reads
# from stdin and its private home. No user configuration or external calls.
set -eu
[ -f "$HOME/.moonship-android-fixture" ] || exit 78
case "${1:-}" in
  --no-daemon|--mcp-config|--mcp-config=*|--standalone|--extension)
    # Report grants only. Never echo provider arguments or environment.
    browser=${MOONSHIP_TAB_BROWSER:-0}
    questions=${MOONSHIP_TAB_QUESTIONS:-0}
    review=${MOONSHIP_TAB_REVIEW:-0}
    # Claude Code has its servers in a file that its first word names.
    given=" $* ${OPENCODE_CONFIG_CONTENT:-} "
    case "$1" in --mcp-config=*) given="$given$(cat "${1#--mcp-config=}")" ;; esac
    case "$given" in *--review*) review=1 ;; esac
    case "$given" in *--browser*) browser=1 ;; esac
    case " $* " in *" --settings "*|*"hooks.UserPromptSubmit="*) questions=1 ;; esac
    printf 'Interactive %s B%s Q%s R%s\n' "${0##*/}" "$browser" "$questions" "$review"
    # Only the disposable emulator project has this path and marker.
    # Exercise the local tools sent to the synthetic MCP client. Report
    # only the test outcome, never the provider arguments or file contents.
    case "$PWD" in
      /home/guest/Orbit-*)
        if [ "$review" = 1 ] && [ -d .git ]; then
          "${MOONSHIP_EXE:?}" mcp --review <<'MS' | python3 -I -c '
import json, sys
responses = {event["id"]:event["result"] for event in map(json.loads, sys.stdin)}
tools = {tool["name"] for tool in responses[1]["tools"]}
required = {"moonship_" + name for name in ("changes", "patch", "revisions", "worktrees")}
assert required <= tools and "orbit.kt" in json.dumps(responses[2])
print("Local review available")
'
{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":1,"method":"tools/list"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"moonship_changes","arguments":{}}}
MS
        fi
        ;;
    esac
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
  -p)
    # A second local provider exercises structured output and independent
    # conversations. Accept only the synthetic print-mode invocation.
    test "${0##*/}" = claude && test "${2:-}" = --output-format && test "${3:-}" = json || exit 76
    exec python3 -I -c '
import json, re, sys
text = sys.stdin.read()
question = text.strip().splitlines()[-1]
if question == "Bildirim akışı":
    token = re.search(r"\"moonship\":\"([0-9a-f]+)\"", text).group(1)
    result = json.dumps({"moonship":token, "clarify":"Önce Android bildirimlerini mi, iOS bildirimlerini mi kontrol edeyim?"})
elif question == "Önce Android":
    result = "Android bildirimleri için izin, sessiz mod ve arka planda teslim senaryolarını kontrol ettim."
else:
    sys.exit(74)
print(json.dumps({"type":"result","subtype":"success","is_error":False,"result":result}))
'
    ;;
  "") mode="${MOONSHIP_MODE:-ask}" ;;
  --|--prompt=*|--prompt-interactive=*)
    # A workspace started with a task: say so without echoing the task, then wait like an agent.
    printf 'Working on the task\n'
    exec /bin/sh -i
    ;;
  *) exit 76 ;;
esac
input=$(cat)
current=$(printf '%s\n' "$input" | tail -1)
case "$current" in
  "Sürüm özeti")
    printf '## Sürüm adayı hazır\n\n**Profil** ve **bildirim** değişikliklerini inceledim. Giriş ekranında önceki oturumun korunmasını da kontrol ettim.\n'
    ;;
  "Android testlerini özetle")
    printf '## Android sonuçları\n\n**34 test geçti.** Telefon ve tablet aynı sonuçları verdi.\n\n'
    printf '%s\n' '- Oturum açma ve profil güncelleme' '- Çevrimdışı bildirim kuyruğu' '- Ekran döndüğünde taslağın korunması'
    printf '\nSon kontrol için \140Tests/Orbit.swift\140 dosyasındaki bekleme süresini inceleyebiliriz.\n'
    ;;
  "Profil ekranı") while :; do sleep 1; done ;;
  "Review the layout"|"Hold to review"|"Hold to review "*)
    case "$current" in
      "Hold to review") while [ ! -f "$HOME/release" ]; do sleep 0.05; done ;;
      "Hold to review "*)
        # Device tests can share a disposable host. A previous request's
        # release marker must never answer a different terminal's question.
        id=${current##* }
        case "$id" in ""|*[!0-9]*) exit 75 ;; esac
        while [ ! -f "$HOME/release-$id" ]; do sleep 0.05; done
        ;;
    esac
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
