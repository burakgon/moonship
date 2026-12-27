# Writing a plugin

A plugin is a git repo, or a folder, with a `moonship-plugin.json` at its
root. It brings skills that every agent on the computer can use, commands
that run them or a script, and, if you like, a panel and a screen beside each
project. Moonship draws everything the person sees; a plugin brings no code
that runs in the window.

[post-quantum-migrate](https://github.com/ilkerulusoy/post-quantum-migrate)
is a complete example. The design is in ADR-0080 (install and run), ADR-0081
(the window) and ADR-0082 (the screen).

## The smallest plugin

```
hello/
├── moonship-plugin.json
└── skills/hello/SKILL.md
```

```json
{
  "api": 1,
  "moonship": ">=0.49",
  "id": "hello",
  "name": "Hello",
  "version": "0.1.0",
  "skills": ["skills/hello"],
  "commands": [
    {"id": "greet", "name": "Say Hello", "skill": "hello", "words": "greet"}
  ]
}
```

Add it from a shell outside Moonship, or in **Settings › Plugins**:

```sh
moonship plugin add ~/code/hello
```

Moonship lists its files, skills and commands with the SHA-256 of all its
files, and keeps nothing until you allow it. **Say Hello** is then in Search
and in the actions' menu of every project. It opens a Tab in which the chosen
agent is told `/hello greet` (Claude Code), `$hello greet` (Codex),
`/skill:hello greet` (Pi), or "Use the hello skill: greet" (any other).

## Working on one

- **Change a file, then update.** A plugin is checked against the sum you
  allowed. Once one of its files changes, its commands do not run and it
  cannot be turned on until you run `moonship plugin update hello` (or
  **Update** in Settings) and allow it again. Update shows which files
  changed.
- **Only a person adds, updates or turns on a plugin.** A Moonship Terminal is
  refused, and so is an agent. Use the App or a shell outside Moonship.
- **Look at it from a shell:** `moonship plugin list`, `moonship plugin run
  hello greet --agent claude`, `moonship plugin data get hello`.
- **Bump `version`** when you publish a change, so people see that there is
  one.

## The manifest

Moonship refuses a member it does not know, so a typo is an error at add time,
not a feature that silently does nothing.

| Member | Required | What it is |
|---|---|---|
| `api` | yes | `1`. |
| `moonship` | yes | `>=VERSION`: the oldest Moonship it works with. |
| `id` | yes | Lowercase letters, digits and hyphens, a letter first, at most 48. |
| `name` | yes | What the person sees. |
| `version` | yes | Any string; shown in Settings. |
| `description` | no | One or two sentences, shown before the person allows it. |
| `agents` | no | The agents it is for, by program (`claude`, `codex`, `pi`, …). None means every one. |
| `icon` | no | Path of an SVG with exactly one `<path>`, drawn in Moonship's colours. |
| `skills` | no | Folders, each with a `SKILL.md`. A skill is called by its folder's name. |
| `commands` | no | See [Commands](#commands). |
| `panel` | no | See [A panel](#a-panel). |
| `screen` | no | See [A screen](#a-screen). |

Every path is relative to the plugin's root and stays inside it: no `..`,
no absolute path.

### Skills

On add, each skill folder is linked where agents read skills: Claude Code's
`~/.claude/skills` (and each profile's), and `~/.agents/skills` for the rest.
A skill the person already has under the same name is left alone and
reported. Turning the plugin off removes the links; on puts them back.

A skill is an ordinary agent skill. Nothing in it has to know Moonship. To do
more inside Moonship, check for the `MOONSHIP_TERMINAL` variable and a
`moonship` on `PATH`, as [Telling a run](#telling-a-run) does.

### Commands

```json
{"id": "check", "name": "Check technologies", "skill": "post-quantum-migrate",
 "input": "Technologies to check, as nginx tailscale age"}
{"id": "detect", "name": "Detect in this project", "script": "scripts/detect.sh"}
```

A command has either `skill` or `script`, never both.

- **`skill`** opens a Tab with an agent the person chooses, told the skill
  and `words`. The agent last chosen for the command is offered first.
- **`script`** runs the file in a Tab of the project's folder: executable
  files directly, others with `/bin/sh`. Its sum is checked again just before
  it runs.
- **`input`** is the question the person is asked. What they write goes
  after `words`, or as arguments of the script. A command without `input`
  takes none, and a finding's button that gives it some is refused.

A command is also the word `plugin:<id>:<command>`, which the CLI
(`moonship plugin run`), MCP (`plugin_run`), Search and the actions' menu all
use. A window can run a command on another computer this way.

### Keeping data

A command keeps what it found with `moonship plugin data`, for the project of
the folder it runs in, or for the whole computer with `--computer`:

```sh
moonship plugin data set hello last '{"greeted": 3}'
moonship plugin data get hello last
```

A value is any JSON. Nothing outside the plugin reads it, except a panel.

### A panel

```json
"panel": {"name": "Hello", "data": "scorecard"}
```

The Plugins side of the panel beside the Terminals shows the value `data` of
the project in front as rows:

```json
{"rows": [
  {"label": "openssh", "value": "2 good, 1 bad", "tone": "bad", "detail": "apple.conf puts ecdh-sha2-nistp256 first"},
  {"label": "nodejs", "value": "1 good", "tone": "good"}
]}
```

`tone` is `good`, `bad`, `warn` or `unknown`. At most 50 rows are shown,
each word cut to 200 characters, without control characters.

### A screen

```json
"screen": {
  "name": "Post-Quantum",
  "sweep": "sweep",
  "script": "detect",
  "page": {"label": "Explainer", "path": "explainer/index.html"}
}
```

A plugin with a screen has it in the Plugins panel of each project, narrow,
and whole in the window's middle (the panel's ⤢, Search, or "Open
Post-Quantum" in the actions' menu). Its head has **Sweep**, and an arrow to
choose who sweeps:

- `sweep` names a skill command. An agent chosen there starts as a **Chat**
  in front, where the person sees what it does and answers its questions,
  while the panel beside it shows the steps.
- `script` names a script command, for a sweep without an agent.
- `page` is an HTML file of the plugin, opened in Moonship's browser.

At least one of `sweep` and `script` is needed for Sweep to do anything.
Under the findings, the screen shows the plugin's panel rows as the last
report.

## Telling a run

Whatever runs a sweep, script or agent, tells the screen what it does with
these commands. They work only in a Moonship Terminal, for the project of the
folder they run in:

```sh
moonship plugin begin  hello --by script        # clears the run shown before
moonship plugin step   hello files waiting --label "Files in this project"
moonship plugin step   hello files running --detail "checking nginx"
moonship plugin step   hello files done    --detail "3 found"
moonship plugin finding hello '{"id":"nginx@orbit","tone":"warn","title":"nginx in orbit", ...}'
moonship plugin end    hello
moonship plugin progress hello                  # what the screen sees
```

- A step's state is `waiting`, `running`, `done`, `failed` or `skipped`. A
  step told again by its id changes in place. Declare them all as `waiting`
  at the start, and the screen shows a list of things to do.
- A finding told again by its id takes the place of the one before. Choose
  ids that stay the same across runs, such as `<thing>@<repo>`.
- Begin only a whole sweep. A smaller run, such as checking one finding, tells
  into the run there is, so what was found stays.
- Each call appends one line, so a script and an agent can tell at the same
  time. A run stops taking lines at 1 MiB. At most 300 steps and 500 findings
  are read, with a title of 200 characters and a detail of 2000.
- Outside Moonship, skip all of it:

```sh
TELL=0
[ -n "${MOONSHIP_TERMINAL:-}" ] && command -v moonship >/dev/null && TELL=1
tell() { [ "$TELL" = 1 ] && moonship plugin "$@" >/dev/null 2>&1; return 0; }
```

### A finding

```json
{
  "id": "ssh-kex",
  "tone": "bad",
  "title": "SSH offers a classical key exchange first",
  "evidence": "~/.ssh/config:4",
  "detail": "Put mlkem768x25519-sha256 first.",
  "actions": [
    {"label": "Copy the fix", "do": "copy", "text": "KexAlgorithms mlkem768x25519-sha256"},
    {"label": "Open", "do": "open", "path": "deploy/ssh_config", "line": 4},
    {"label": "Check again", "do": "run", "command": "check", "input": "openssh"},
    {"label": "Plan the fix", "do": "ask", "text": "Plan the fix of openssh. Change nothing."}
  ]
}
```

Any program in a Terminal can write a finding, so a button can only do what
the plugin already has. `moonship plugin finding` refuses anything else, and
each button is checked again when pressed. A finding has at most 6 buttons.

| `do` | Members | What it does |
|---|---|---|
| `run` | `command`, `input` | Runs a command of the manifest, with at most 200 characters of input. |
| `ask` | `skill`, `text` | Starts the chosen agent with a skill of the manifest (the first if none is named) and the text. |
| `copy` | `text` | Copies the text. |
| `open` | `path`, `line` | Opens a file of the project, by a path inside it. |
| `link` | `url` | Opens an http(s) address in Moonship's browser. |
| `page` | `path` | Opens an `.html` file of the plugin, or `reports/…` of the project, in Moonship's browser. |

## Pages

A screen's `page` and a finding's `page` button are served by the computer
that has the plugin, on its loopback, under a path no other program knows.
A page loads its CSS, scripts and pictures from the same folder. It cannot
reach files outside the plugin, or outside the project's `reports/`. It goes
to the network as every page of that computer does. `file://` is never used.

## What a plugin cannot do

- Run anything in the window, or draw anything of its own there.
- Run anything when it is added or updated. Only a command the person or an
  agent starts runs.
- Add, update or turn itself on, or let an agent do so.
- Change Moonship's settings, keys, theme or MCP servers. Those are planned
  later (ADR-0080, phases 3 to 5).
