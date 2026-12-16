# Agents in Moonship

Moonship runs the coding agents you already use in their own interface: Claude Code, Codex, OpenCode, Pi, Antigravity and any other program for a terminal. You sign in to them as you always do. Moonship shows which of them needs you, and lets them work together.

## What an agent tells

Every workspace has a row in the list. Its second line is what the agent last said or asks.

| You see | It means |
|---|---|
| A blue ring | The agent is at work |
| Amber, with a question | It waits for you: an answer, a permission or a login |
| A green check | It is done, and you haven’t looked yet |
| A red mark | It stopped with an error |
| The same marks in grey | The program rang or sent a notification. It doesn’t say what it does |

Press **⌘J** on Mac or **Ctrl+Shift+J** on Linux to go to the next agent that waits. When one starts to wait and you are not looking at it, Moonship plays a short sound, sends a notification and puts a number on the Dock icon. Sounds are in Settings.

Claude Code, Codex, OpenCode, Pi and Antigravity report this by themselves. Any program can: print `OSC 7501`, the protocol they use.

## Set your agents up

**Set Up Agents…** in the Moonship menu, or `moonship skill setup`, gives Claude Code, Codex, OpenCode and Pi a skill. It teaches them everything below. Claude Code and Codex also learn at the start of each conversation that they run in Moonship, and Claude Code takes up its conversation after the computer restarts. You see each file before it is changed, and `moonship skill remove` takes it all away.

Moonship refreshes its skill when the app is updated. It leaves a skill alone that you changed or took away. An agent that keeps skills in memory may need a new conversation.

## Let them work together

An agent, or you, can ask another agent from any Moonship terminal:

```sh
moonship ask codex "Which edge case did I miss?"
moonship ask @7 "How would you reproduce it?"
moonship assign @7 "Add that one test in tests/orders.rs"
```

`ask` is for advice. `assign` allows edits for that turn. The conversation opens in a tab beside the one that started it, and its line stands under the workspace in the list while it is at work. The number after `@` is that tab’s terminal.

You can read along and write there yourself. Return sends, Shift+Return makes a new line. Choose **Ask** or **Edits allowed** under the field. A message you send while the agent is busy waits its turn. **Stop** ends the turn and keeps the conversation. It doesn’t take back edits that were made.

To go on working meanwhile:

```sh
moonship ask --async codex "Review the retry path"   # prints a receipt
moonship inbox --wait 30                              # questions and results that came in
moonship reply RECEIPT "Only lib.rs"                  # answers a question
moonship answer RECEIPT                               # takes the result
```

Add `--tab` for a conversation that is not tied to the terminal you are in, `--model NAME@EFFORT` for another model, and `--json` for programs. `moonship cancel`, `unqueue` and `resume-queue` work on a receipt. Each agent uses its own account and can cost money. Send only what it needs, and check its work yourself.

Conversations outlive an update and a crash of Moonship. Restarting the computer ends them: nothing is sent again by itself, because it could cost money twice. Up to 12 turns can be under way at once, and a helper can ask helpers of its own, four levels deep. A message holds up to 16 KB, an answer up to 64 KB.

## Run programs where you can see them

```sh
moonship open -- npm run dev    # a tab beside this one
moonship read 12                # what terminal 12 shows
moonship write 12 $'q\r'        # types into it
moonship wait 12                # until it ends, with its exit code
moonship status                 # every agent and what it does
```

An agent can start a server, read its output later and leave it running for you.

## Start workspaces from a script

```sh
moonship projects add .
moonship projects list
moonship projects create WORKSPACE "Search tests" --agent codex --task "Test the new filters"
```

`create` makes a branch and a folder of its own, `share` works in the same folder. [All commands](projects.md).

## More

- [The browser for you and your agents](browser.md)
- [MCP, JSON and questions from inside an agent](agent-tools.md)
- `moonship capabilities` tells a program what works on this computer, and `moonship --on studio …` runs nearly every command on a connected one.
