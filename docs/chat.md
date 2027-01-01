# The chat's socket

What a window, a phone or a script says with the program of a **Chat** (ADR-0019), `moonship chat`, and the rules
that program keeps. Made from the contract of 0.18; a change here is an addition, never a new meaning.

## Where

- On the computer that runs the chat: the Unix socket `<runtime>/chat/<terminal>.sock`, in the private runtime folder
  (`MOONSHIP_RUNTIME_DIR`, else `$TMPDIR/moonship` on macOS and `$XDG_RUNTIME_DIR/moonship` on Linux), only for the same
  user.
- Over a Bridge (`moonship-link`, SSH or Moonship Direct): a fresh stream whose first frame is the request `Chat { id, inside }`, tag
  59, the Terminal's id and then 1 or 0 as little-endian u32s. `inside` is 1 when the caller speaks for a program in one
  of its computer's Terminals; the first hop (the Bridge on the caller's computer) sets it from what it knows of the
  caller, whatever the caller wrote, and the host's end says `{"inside":true}` to the chat before anything the caller
  says. A phone is a person, also over `moonship-link` and Moonship Direct. From then on the stream carries the chat's lines from byte one, both
  ways, exactly as the socket does, and the client may say hello without waiting. A Terminal without a chat answers one line
  `{"error":"Terminal 4 holds no chat."}` and the stream ends; a host before 0.18 ends it at once, with nothing.
- Which Terminals hold a chat: the `Sidebar` tells, in a field at its end, `chats`: a u32 count, then for each a u32
  Terminal id and the chat's id (32 hexadecimal digits) as a string. A reader before 0.18 leaves it unread.
- Which Terminals run a conversation that can be shown as a chat without stopping it (Claude Code's from 0.19, Codex's
  and Antigravity's from 0.20): after `chats`, `talks`, written as `chats` is: a u32 count, then for each a u32 Terminal
  id and the agent's session as a string. Which agent it is, the chat's hello says.
  From 0.19 both are always written, if only as a count of 0: a client that finds `talks` knows that conversations are
  followed there, and offers no change of form that stops an agent. A client that remembers how a person looks at a
  conversation remembers it by its session: a Terminal's number is given again after a reboot. Such a Terminal holds no
  chat of its own: a client that finds no socket for it runs `moonship chat apart TERMINAL`, which starts
  `moonship chat follow TERMINAL` and ends as soon as that one listens, so that it is nobody's child (0.40; before, it was
  the client's, and below one inside a Terminal the Core refused it the gate its messages need). It serves the same
  socket and lines for as long as it has clients and half an hour more (0.48; before, a minute), so that a client that
  comes back with `since` finds the same epoch and stays as it was left, while a message waits to be typed, and while its
  conversation is to go on at its plan's reset (`goOn` below, 0.40), keeps
  nothing on the disk but the messages the agent has not (below), and ends when the Terminal, its conversation or its program ends, a chat takes the Terminal, or
  Moonship stays out of reach for a minute (the moments of an update are waited through). What it could not type then
  (0.29; what was given with an answer too, 0.38) is kept by the agent's conversation, `failed` with its words and `why`,
  and the next chat of that conversation on the computer shows it after what was said. So it does with what the program
  held as it was ended without a word, by a kill, a restart or a power cut (0.42.1): a message that waited, or was not
  typed yet, is `failed`; one whose Return was about to come, or had, is `unsure`, and is shown only where the agent's own
  record does not have it. None goes by itself, and none is left out however many there are (0.62). What is kept and
  cannot be read stays where it is: a note says "Something you wrote here before was not sent, and cannot be read now: …"
  and goes once it could be, which the chat tries every half a minute; of a file that is damaged a note says where it is
  kept. What a chat takes in goes from there only once its own journal has it. Started twice at once, one serves both.
  Which conversation a Terminal shows (0.19.1): the one its program told of (OSC 7577, or the hook), until that program
  takes its Status back. Claude Code does as it leaves a session to the background (`←`), where the session goes on in a
  process of its own, under another id, with a transcript that begins with a copy as soon as something is said there
  (2.1.357): until then its job (`jobs/JOB/state.json`) names the one it was left from, `movedFromSessionId`, and that
  one's transcript is read. Once it is left, `talks` has the Terminal when the one it shows is found: the session
  in the background whose name, in what Claude Code writes down of those that run (`sessions/PID.json`), is the
  Terminal's title, and no other has that name. A follower is of one
  process: it ends when the Terminal shows another's conversation, and before it types anything there it asks whether
  the Terminal shows its own still.
  A conversation that is left goes on in its chat (0.49, ADR-0080). While Claude Code's list of sessions stands in the
  Terminal, that shows still the one it was left from: `talks` keeps it under the id its chats know it by, and the
  follower goes along into the process it runs in now and reads its new transcript from its first message on, where the
  copied rows are the items they were. `Talk` says `kind` "listed" of it, with the status that one's own process
  writes down. What is typed for it goes back to it first, by the key a person has for that (`Esc`; `Return` where
  another row of the list is meant): the Core presses it only while the list is in front and nobody typed there for a
  moment, answers `Failed` as while the gate is shut elsewhere until the conversation stands there, and says "The
  Terminal shows something else now." where there is no way back. A list opened with nothing left behind has no chat.
  What Moonship starts is not left there any more (0.50, ADR-0082): its Claude Code has `CLAUDE_CODE_DISABLE_AGENT_VIEW=1`
  unless the person's environment or profile sets that itself, and then `←` on an empty line moves nothing and `/bg` is no
  command. Where the list is used all the same, a job that the Claude Code of another Terminal left (the `parkedJobId` in
  its `sessions/PID.json`) is that Terminal's, whoever has it open: `talks` keeps the one that this Terminal left, `Talk`
  says "listed" of it, its row has its own name and Status, and what is typed for it brings it back first, by `←` and then
  `Esc`, only while the line there is empty. Once its own runs no more the Terminal has no chat. A conversation that was
  left is taken up as the one that the last `continued-in` of its transcript names, as long as something was said there and
  nothing in the old one since: by `--resume` with the old id, after a restart, in a chat that is opened again, and in one
  that comes back from its Terminal, which shows it as the same conversation. What keeps it in the background is ended
  before (`claude stop JOB`) where it rests and nobody has it open; else Claude Code shows it from there.
  It types with `WriteFor { id, pid, bytes }`, tag 67 (0.29), the followers' own request: the Core writes the bytes
  only while the conversation's process `pid` has Terminal `id` in front, or the program there that shows it where it
  runs in the background (in a terminal of its own, 2.1.357), and answers `Failed` with "Claude Code in Terminal 4 is
  stopped or behind another program: bring it to the front and try again." where it is stopped or another program is in
  front, or "The Terminal shows something else now." where it tells of another conversation.
  A Core of 0.28 answers `Failed "malformed request"` and keeps the connection: the follower then looks at the
  agent's process itself, on the same computer, says the same where it is stopped, and otherwise types as 0.28 did.
  Before it types into the agent's prompt it shuts the Terminal's **gate** (0.38, ADR-0055): `Gate { id, pid, shut }`,
  tag 70, a person's alone and never over a Bridge. While a connection has it shut, only what that one writes goes in.
  What anyone else writes there, a window, a phone, the console or `moonship write`, is answered as ever, kept in its
  order, and passed on 15 ms apart once the gate is open, a Return a quarter of a second after that and after the words
  before it: an agent that draws still reads them at once as a paste, in which Return begins a line. It is open by the
  same request with `shut` 0, as the connection ends, 1.5 seconds after the last thing written through it, 5 seconds
  after it was shut, at the Terminal's end, and before the Core stops or hands over. A `WriteFor` of that connection
  after it opened by itself is refused. "Something else is typed in the Terminal now." where another connection has it,
  or what was kept has yet to go on: the follower tries again. A Core of before answers `Failed "malformed request"`: a
  message is typed as it was before, and a command that needs the gate is not.
  An answer to one of its dialogs (questions, the review of them, a plan) goes in behind the gate too, every key of it
  through that connection: what a person types there meanwhile is neither sent with the words nor chooses something else,
  and goes into the prompt after. Words of one's own are pasted into the dialog's own row, and Return follows only once
  the row shows them whole, or where they are higher than the screen their end, or their beginning in a full screen, which
  leaves out the end and the keys under it. Else the answer is refused with "The Terminal did not take the answer." and the
  words stand in that row: the same answer again sends them as they stand.
  What was taken back in the Terminal is gone from the chat (0.22): a message of Claude Code's goes on from its
  `parentUuid`, so what came since that record is `gone`. A Codex says `thread/reverted`: its follower ends, and the
  next one reads what is left.
  A Claude Code goes back, undoes that and begins anew from its chat (0.38) in its own program. Before a message is a copy
  of its transcript up to there, written beside the old one under a new id, and the same program opens it; the old one
  stays as it is, and Undo opens it again. The records keep their ids in the copy, so an item has one id in both. That it
  is open is told by the `sessionId` Claude Code writes down (`sessions/PID.json`). It is asked by Moonship's mod where that
  is there, else with its keys: `/resume ID`, `/clear`, `/compact`. The model and the effort are chosen in its list of
  `/model` with `s`, which leaves the person's default as it is, and the mode with Shift+Tab, each while it is quiet, or with
  the mod while an answer runs, too (0.52, below): an option says `why` it takes no choice until then, and shows one that is on its way. A draft in its prompt is put aside for
  a command and stands there again. One that Claude Code brings back only with Ctrl+S, a command half typed (`/hel`) or a
  line for the shell (`! ls`), stays where it is, and nothing is typed over it. While a command runs that it left in the
  background it goes on reporting `working`, with "1 shell still running" for words. Its turn is over all the same for
  the chat and the files. In the list it works, as it says, and rings once all of it is over (0.53.1; from 0.50.1 to
  0.53.0 it was `done` there). Where nothing is left but servers, commands that listen on a port, it is `done`, also where
  the shell of one became the server (`exec npx vite`, 0.55). A chat
  of Moonship's own reports the same words, but once its person went back to before a message, or stopped it and has the
  words again: until the next turn it is `done` then, and no turn `waits` for a command (0.55). A helper of its own that still works is work ("1 agent still running"). A Claude
  Code of before 2.1.336 does not go back, nor does a session in the background: which one it shows the program in the
  Terminal alone knows.
  The mod is a folder of Moonship's, `<state>/claude-mod`, put there once the person said yes. The Core names it, after
  what they have there themselves, in `CLAUDE_CODE_PLUGIN_DIRS` to the programs of its Terminals. It holds `moonship hook
  claude-line` open, which listens at `<runtime>/claude/PID.sock` for the follower of that Terminal and nobody else, a JSON
  object a line. The mod says `{"can":["show","compact","context"],"model"?}` first, since 0.51 with the model it is set to,
  and `{"context":{"tokens","window"}}` after each
  turn. Since 0.49 it also says what the transcript has only later (ADR-0080): `{"typed":WORDS,"at":MS}` as the person
  sends a message that begins a turn, and `{"untyped":WORDS}` where it began none after all; and the main agent's answer as
  it is written, `{"flow":REQUEST,"pieces":[…]}`, each piece `[PART,WORDS]`, of a thought `[PART,WORDS,"thought"]`, of a tool
  `[PART,{"id","name","input"}]` with those arguments that are whole by then, and `[]` at the answer's end. Pieces that
  come while a line is on its way go together in the next. Before an answer's first piece stands `{"begins":REQUEST,
  "began":MS,"model"?,"effort"?}`, when it was asked for and of what (0.51). The follower tells the words as an item that is
  `open` and grows, and gives it the transcript's words, under the same id, once that has them; a step under way from its
  first arguments on. What the transcript never has of an answer is `gone`, but for one the person cut off.
  The message typed there and its turn are in the chat from Return on (0.51), as the transcript has them only once the
  person's hooks are through with it, which can take seconds: the turn runs, can be stopped, and what the mod tells next is
  in it. One with pictures is said as `{"typed-with":[{"name","type"}],"words","at"}`, its pictures come with the transcript,
  and a command that begins a turn as its words. The message Claude Code is started with goes before the line is open: what
  is said until then follows as it opens. Both items stay as they are once the transcript has them. Where a hook keeps the
  message back, or it is stopped before Claude answered and stands in the prompt again, both are `gone`; one that was sent
  from the chat is `failed` instead, says so ("A hook kept it back.", "Stopped before Claude Code read it."), and is taken
  out of the prompt. One the transcript does not get, and that is nowhere else either, is `unsure`, or `gone` where it was
  typed in the Terminal.
  What Claude asks the person (`AskUserQuestion`) is said whole as the dialog comes to stand there (0.52, where `can` has
  "answer"): `{"question":ID,"questions":[…],"agent"?}`, ID its call's, `agent` the sub-agent that asks. The follower gives
  the chat's answer with `{"do":"answer","id":ID,"result":{…}}`, what the tool gives back then, and the dialog goes; false
  comes back where it was answered before. `{"over":ID}` says that it is over, with `"by":"chat"`, with the `answers` and
  `annotations` it was answered with there, or with `"gone":true` after an Esc or a stop. A follower that comes later is
  told of each that is open. The screen is not read for a question the mod told of. A plan is said as `{"question":ID,
  "plan":WORDS}` where `can` has "plan": its card is made from the screen and started on with the dialog's keys, which say
  what Claude Code may do then, and what to change in it goes as `{"do":"answer","id":ID,"words":WORDS}`, in the words
  Claude Code has for it itself, so that its record tells whose they are. Where the line ends before one is over,
  its card is `gone` and the dialog is read off the screen again, as in a Claude Code without the mod.
  A message of the chat's goes into the prompt with `{"do":"type","words":WORDS,"was":WORDS}` (0.52, where `can` has
  "type"): they are written there where `was` is all that stands there, as `"typed":true` says, else the answer has the
  `text` that does and nothing changed. The follower presses Return behind the Terminal's gate once the screen shows them,
  and has what stood there brought back the same way before it opens the gate; what the mod could not say it reads off the
  screen, so that no message is typed twice.
  What it asks leave for is said as its dialog comes to stand there (0.52, where `can` has "asks"): `{"asks":ID,"tool",
  "input","reason"?,"plugin"?,"agent"?,"folder"?}`, ID its call's, `input` whole, `folder` where a command of the
  conversation's own goes. The mod takes no part in it: over the line no leave is given and none refused, and none of its
  hooks stands on the question. `{"do":"asks"}` is answered with the ID of the dialog that came last: right before the
  follower presses a key it knows by that that the card's own stands there still. One that comes later is told of the last.
  A model, an effort and a mode are chosen with keys that would give leave where Claude Code asks for it. So the follower
  asks for `{"do":"hold"}` first (0.52, where `can` has "hold"): the mod has every call wait right before its dialog would
  come up, until `{"do":"go"}` or for six seconds, and answers false where one stands there or is about to. With it the
  three go in while an answer runs, too, and hold from its next request on; nothing in the prompt is put aside for them
  then. `"mode"`, in the first line and as `{"mode":MODE}` at each change (0.52), is the mode Claude Code says it is in.
  The order is the transcript's, always (0.51). Claude Code writes a part of an answer down only once that is whole, and
  a moment late, so what the mod told stands at the end of the chat until then, and what the transcript brings meanwhile
  gets an `at` before it, behind all that the transcript had: nothing that stands there moves, and nothing goes and comes
  again. What it wrote down of an answer it says by the time the part was whole, which tells which request it answers,
  and in newer versions by the part's number. A part told before one that the transcript has, and not there itself, was
  lost on its way and is `gone`. A thought is written down without its words: its place is the transcript's, its words are
  the mod's, whichever comes first. The cards of what Claude Code asks, which the transcript does not tell, stand after
  what was written down before them.
  It is asked `{"n":1,"until":MS,"do":"show","id"?}` (a new conversation without `id`), `"do":"compact"` with `words`,
  or `"do":"context"` with `"whole":true` for what fills it, and answers `{"n":1,"ok":…}` or `{"n":1,"error":WHY}`. What it
  hears of after `until` it does not do.
  Its MCP servers it tells behind the first line and at each change, `{"servers":[{"name","scope"?,"state"}]}`, and takes
  `"do":"mcp"` with `"args":"disable NAME"` (`enable`, `reconnect`), where `can` has "mcp" (0.53). A compaction asked for over
  the line that comes to nothing is `{"uncompacted":WHY}`. What a server asks comes from a hook of the mod's, `moonship hook
  claude-asks`, which waits at the same program: `{"form":ID,"request":{…}}` to the follower, with none of it once the hook is
  gone, and back `{"form":ID,"reply":{"action":"accept|decline","content"?}}`, or without a reply where the Terminal is to ask.
  The follower says `{"forms":true}` while a client is there: until then, and after `false`, no hook waits.
  The mod brings a skill (0.51), `moonship:visuals`: how Claude Code draws a page, an HTML file, into its answer, in its
  Terminal and in a chat alike. Its words name the folder for the pages of that very conversation,
  `<state>/visuals/claude-SESSION`, which `moonship hook visuals claude SESSION` makes for its owner alone and says. What
  lies directly in there is written, changed and read without a question, a link or a second name of another file never,
  and not where a rule, a hook or another mod of the person's asks. In plan mode there is no page: the skill says so, and
  nobody is asked. The answer names the page on a line of its own, `::moonship-visual{file="latency-7c1e.html"
  title="Latency by region"}`, and the Terminal shows "[Page in the chat: Latency by region]" there. What clients make of
  such a line, and how they get the page, stands under "A page in an answer".
  A Codex tells its conversation the same way, and is in `talks` while the server it shares runs. Started with options
  (`--yolo`, `-m`) it does not tell, and the Core finds it (0.22) by the title and by what Codex writes down: the
  conversation begun as the title last said no name, or the only one that has the title's name in that project, and none
  where two could be meant. So it does where a Codex takes back what it told (0.38), though it shows the same one still:
  until the end of a turn that may do other things than the one before, and for as long as it may write everywhere, as
  it is not to be brought back by that command then. And so it does where Moonship has it leave out another project's
  variables (`--remote unix:// -c shell_environment_policy…`) or gives it the folders of the project's other repositories
  (`--add-dir FOLDER`), which keeps it from telling: what is found is kept as if it had told, so that it is resumed
  after a reboot and its chat knows what the Terminal showed last. An Antigravity is there with the conversation whose
  lock (`presence/ID.lock`) it keeps open, while it has written down where its own server is heard. A follower joins
  either's server as one more client (ADR-0023): nothing is typed into the Terminal but, since 0.38, `/resume ID` and
  `/clear`, by which a Codex there shows another conversation when its chat is asked to go back or to begin a new one.
  `moonship chat connect`, `read`, `send`, `stop`, `resume` (0.29: what a hold keeps waiting goes on, `{"do":"go"}`;
  `read` ends with why a queue is held) and the Bridge's host end start it themselves, waiting at most 3
  seconds for its socket. One that an older version started is told `{"do":"yield"}` by them first (0.19.1): it ends,
  its other clients connect again, and all of them have what the update brought. A chat's own program takes no notice.
- An agent **asleep** (ADR-0062) has ended its program and keeps its Terminal and its conversation: it stays among
  `talks`, and its chat goes on. A follower that was there rests with all it told; one that starts meanwhile shows the
  conversation as it was kept, whole, or says "Its conversation shows again once it is awake." where it could not be.
  At the end stands one note, always with the id `asleep`, changed in its place, whose `of` says how the agent stands:
  `asleep`, "Asleep. Your next message wakes it.", with the action `wake`, or "Asleep. A new message wakes it." while
  messages wait there that are `held`: those wake nothing; `waking`, "Waking Claude Code…"; `asleep` with
  the tone `bad`, "Claude Code did not wake: Its folder is no longer there.", with `wake` and `terminal`; and `asks`,
  "Claude Code asks something in the Terminal.", with `terminal`, where it wants an answer before its prompt. It is
  `gone` once the agent is awake. `{"key","do":"act","id":"asleep","action":"wake"}` wakes it, and so does any message:
  that waits in the conversation, goes once the agent stands at its prompt in the same conversation, and is `failed`,
  with its words and `why`, where it does not wake. Meanwhile the phase is `quiet`, every option is `locked`, and `can` has no
  more than `images`, `queue` and `steer`. A client that reads or connects wakes nobody.
  The computer is asked with two words of the Projects request, `sleep 7,9`, which answers who sleeps, with the bytes that
  are free again, whom it would cost something and who stays awake and why, and `wake 7,9`; how an agent stands with sleep
  is told with the rest of its Terminal.
- Which Terminals hold a **Helper** whose conversation can be shown as a chat (ADR-0053): the last list of the `Sidebar`,
  after the plans that are used up and the flag that the computer is kept awake, and only where there is any: a u32
  count, then for each a u32 Terminal id and the name it is told by, as a string; then that flag once more, so that it
  ends the answer still. It is not among `talks`: a window or a phone that shows Helpers in a view of its own would draw
  both. The same program serves it, `moonship chat follow TERMINAL`, whichever agent the Helper runs. That agent starts
  anew for every message and leaves its last words alone, so there is no agent to follow: the program reads the Helper's
  record in the Core, which its console in the Terminal and `moonship ask`, `assign`, `reply` and `cancel` read and write,
  too, and does there what a person does in the chat (`Consult`, tag 40, call 21: the Terminal, then what is said,
  answered, stopped or resumed in it; a person's alone). A Core of before names no such Terminal, and its console shows.
- Words a part of Moonship has for the agent of a Terminal (a pull request's news, a review to hand over) go only
  through that conversation's chat, as a person's message goes (0.29): `chat::give(terminal, words, by)` in the
  program, or `moonship chat give TERMINAL [--by NAME] TEXT|-` from another one, which prints `sent ID`, `waiting ID
  WHY` or `refused WHY` and ends 1 for the last. They go as `"when":"after"`, never into a turn under way, also where
  the agent could be steered: with a turn under way or others waiting they wait in the queue, why as the chat's phase
  tells it ("Claude Code in Terminal 2 is working. It is sent once it can take it.", "typed" where Claude Code or Pi
  goes on in its Terminal; else "It waits in the conversation's queue."), where Send Now is the person's. The chat types them only while the agent has its Terminal
  in front with its prompt free; meanwhile they wait in the conversation, `sending` with the chat's `why` where it has
  one, and the person sees them there with Don't Send. `by` is who the conversation says wrote them; run by a
  program in a Terminal, as the Core tells it, `moonship chat give` says that Terminal ("Terminal 2") and refuses
  `--by`, and the chat names the words of every such client so, whatever its hello says. Every chat is reached, whatever its
  agent, OpenCode's and an ACP agent's among them, which read the words between turns; only the follower of an agent in its own program is limited to Claude Code, Codex, Antigravity and Pi. A
  Terminal that holds no chat and none of those, or no agent at all, is refused ("Terminal 3 holds no chat Moonship
  can give words to. Open its agent as a chat to give it words: …"), and nothing is kept: the part shows why, and its
  words for the person to copy. `give` waits for the chat, a few seconds: never on a window's
  or the Core's own loop. Request `WriteFor` is the followers' own and no one else's. `moonship chat send ID TEXT|-`
  is a person's or a program's own message, sent as the person's Send sends it (`"when":"now"`): into a turn under way
  where the agent can be steered. A part never sends that way by itself: the pull request watcher gives its news as
  "Pull requests" (`moonship chat give TERMINAL --by "Pull requests" -`, started outside every Terminal), and counts
  words that wait in the conversation as told. They are named as every message the person did not write is (`by`,
  below): "Pull requests: …" in their row while they wait, "Pull requests sent this." over them once they go. In the
  tree nothing else runs `chat send` but tests. With `--wait` (0.52) it stays until the turn of the message is over, with
  the turns that join it and what it waits for, and prints the words of it that stay in sight (`keeps`); it ends with 0, with
  1 where that turn failed or was stopped, or the message was not sent, may have arrived or is held in the queue, and with 2
  as soon as the state has `asks`.
- A conversation has a name for whoever reads it from a shell (0.52), an agent among them: `AGENT:SESSION`, the agent as
  `chatAgents` has it and what `projects conversations` calls it, or the first eight letters of that where they are of one
  alone. `moonship chat read NAME` prints it whether it is open, asleep or closed, and wakes nobody: from its chat where it
  is open; else from the journal of the chat it was here, where its agent was not used in it since; else from its agent's
  own record, of Claude Code and Pi all that was done, of the others the words. It prints the last 24 KB or so, from a
  message on, with a note `note-earlier` over them that says how many messages are left out and which command prints all,
  `--all`; `--since` only what stands below the note `from-…` of a copy; `--json` the items. Of another computer
  `moonship --on NAME chat read …` asks for it with a word of the Projects request, `conversation-read` (docs/projects.md).
  Every other command that takes a chat takes such a name of one that is open.
- A Terminal running an agent that was not started as a chat goes on as one with `AsChat { id }`, tag 60, answered
  `Opened { id }` with the new Tab, which takes the old one's place. The old Terminal ends for it. An agent that works or
  asks something is never cut off: it is refused with "Claude Code is working: stop it first." or "Claude Code asks
  something: answer it first.", so a client asks its person, presses Esc there once, waits until the agent stopped and
  asks again. One whose turn is over while a command goes on that it left running is refused with "A command that Claude
  Code started is still running, and would end: stop it first." (0.50.1). Its model, effort and permission mode go along, here and with `form`, both ways.
- A chat's agent in its terminal form tells how its conversation is resumed as any agent in a Terminal does (OSC 7577,
  Claude Code through Moonship's hook) since 0.29. The chat's own program is the one the Core started in that
  Terminal (or the one a restore's sh runs), never as a report says; what is told with its number counts only as how
  a chat opens again, and its mark only while the chat has the terminal back. The Core keeps what each program below it told
  aside, in its memory alone: never as that Terminal's agent, its conversation or a resume, never in what is saved
  for a restore or passed on at a handoff; it goes with the Terminal. What runs below a program that told already (a
  `claude -p` the agent's Bash tool ran, with the same secret and hook) is dropped. Once the program is gone the chat
  tells its own report again with a pair `mark=N` (a Core of before leaves the key unread) and asks
  `Held { id, pid, mark }`, tag 66, answered `Text`: "waiting" until the Core heard that mark, and so all the program
  wrote before it; then, of what was told since the mark before, by the program nearest to `pid` (it, or the first
  below it, as under a launcher): when it told it, in seconds since 1970 by its own clock, and its command, a line
  each; "clear" and when, where it took that back, which says nothing of which conversation (Codex takes it back for
  one not written down yet, a sub-agent's or under Full Access) but where Pi took it back more than a second before
  the chat ended it: a new one without a file; nothing where it told nothing. With `pid` 0 it answers for how long nobody
  typed in that Terminal, as far back as this Core knows, as "still" and the milliseconds (since 0.42.2; one of before
  answers nothing): where nobody did since the chat gave the Terminal to its agent's program, that held the conversation
  it was started with, whatever it had time to tell, and the chat does not say that it cannot tell.
  Only the chat program of Terminal `id` is told: any other caller hears nothing, and asking changes nothing. A Core
  of before answers `Failed`, and would take such a report for the Terminal's own agent: the chat asks `Held` with
  pid 0 and mark 0 as it starts and each time it goes to its Terminal form, and its agent's program is given
  `OSC7577_TOKEN` only where the last answer was a Core's that keeps them.

Starting one: `projects list` names in `chatAgents` the agents this computer can talk with in a chat, those installed
there (`"chatAgents":["claude","antigravity","codex"]`; `codex` from 0.23; from 0.29 `pi`, `opencode` and each agent of
`agents/acp.rs`'s table after them: `gemini`, `qwen`, `auggie`, `kimi`, `cline`, `droid`); a computer without the field has none. Wherever a
client names the agent to start (`projects create` and `share` with `--agent`, the program of `+` in a workspace, an
argv of one word in `Open` or `WorkspaceProgram`, here or over a Bridge), `chat:claude` means Claude Code as a chat. It
may be followed by the model and effort chosen (`--model M [--effort E]`, since 0.19), which the chat starts with. The
first words of a new workspace become its first message, written into the journal before the agent starts, and are
sent once. An agent not in `chatAgents` named this way is refused in plain words, and nothing is made.

What a chat is called (0.23) is the journal's `title`, and the title its program sets for its Terminal, so every client
calls its tab by it: the agent's name until something is said, then the first line of the first message, then what the
agent or its person calls the conversation (Claude Code's `custom-title` or `ai-title`, read from its transcript as a
turn ends; Codex's `thread/name/updated`; Antigravity tells none). A name a person gave the tab still goes before it.
An agent's own program in a Terminal is called likewise: Claude Code and Codex set the title, Codex with signs and its
project, which are left out; for Antigravity, which sets none, it is the first message written down in its history.

A chat of Codex's own (0.23) is held at the server every Codex of the person shares (ADR-0023), the one a follower
joins: the chat starts it as Codex does (`codex app-server daemon start`, from 0.156) or joins the one that runs, and
begins its conversation there (`thread/start`, in the chat's folder) with the first message, which is the journal's
`session` from then on. What was chosen before it (model, effort, mode) is the conversation's from its start, and where
no mode was, the access its profile's arguments stand for (0.54, "What a chat begins with" below); nothing else is
chosen for Codex: its own settings say how it may work. An access chosen in the chat is told as a kind of
sandbox, and with the one in which Codex writes (`workspaceWrite`) goes what the person's settings give it beside that: a
network, further folders to write in, temporary folders left out. The conversation's `config` gives its commands the
variables of its project and the ports of its workspace (`shell_environment_policy.set`), and leaves out by name what
the server has of another project (`exclude`, or `filters` where the person uses those); a Codex that does not take that
begins nothing where something of another project would stay. A turn of Plan First begins with `approvalPolicy`
`never` and a `readOnly` sandbox whatever was chosen, since Codex's own Plan mode sets no sandbox, and once it ends the
thread is told the access choice again unless a message waits to begin the next turn. A mode holds from the moment
it is chosen: until Codex tells it back (`thread/settings/updated`), the next turn carries it as its
`collaborationMode` (0.29). `moonship chat --agent codex --resume THREAD` goes on
with a conversation of Codex's found again: what was said is read from the server, said by nobody in particular. One
Codex no longer has (a thread without a turn is not kept) is a note, "Codex no longer has this conversation. What was
said stays here; the next message begins a new one.", and the next message does. `can` has "terminal": `form
terminal` puts Codex's own program in the Terminal, in the conversation's folder (`codex resume THREAD`, before the first
message `codex` with the model chosen, whose conversation, begun in the chat's folder as it starts, is the chat's once
something is said in it), as one more client of the same server, without stopping a turn or asking; its command line
has the names left out for what is begun there, and never a value;
what is sent meanwhile goes on to the server, and the Terminal shows it, too. `form chat` ends that program, and the
chat goes on, a turn and all. Its own sub-agents' questions are answered in the chat. When the server goes, it is
started again and the conversation joined again, what came meanwhile told once; a turn it cut, which Codex keeps
with no end, ends `failed`, also when the chat went with it, "Codex’s server stopped in the middle of this turn."
What a person takes back in the Terminal is `gone` with all that came of it (turns newer than the newest Codex keeps). What keeps it from beginning is one
sentence: "Codex is not installed on this computer.", "This Codex is too old to start as a chat. Update Codex, or start
it as a Terminal.", "Codex’s server did not start. Start Codex as a Terminal." (after 30 seconds at most), or, not
signed in, "Codex is not signed in on this computer." with `"signin":true` and a note that signs it in (0.57, `signs` in
the state); the message is not sent, `failed` with `"refused":"signin"` in the place of a `why`, which the note says, and
goes by itself once somebody is. Nothing of the account is read but whether it is signed in, and with which address.

A chat with Pi (0.29) is Pi's own program in its RPC mode (`pi --mode rpc --session-id ID`, with its profile's words
but those the chat says itself), in the chat's folder; its conversation is the journal's `session`, the id Pi keeps it
by. What Pi streams comes as items: its thinking, words, steps (an edit's patch as Pi made it), a message an extension
shows, a note when it retries or compacts (`"of":"compact"` with `before` and `after` in tokens, the names every drive gives them; a compaction Pi would not do is one note, "It could not compact the conversation: …" with Pi's reason). Its models and thinking
levels are its options, its context and what the conversation used (`usage`) its state; `can` has "compact". Stop is
Pi's `abort`, and what waited in its queue comes back to the chat's. What an extension asks (select, confirm, input,
editor) is a card; a confirmation allowed "for the rest of this chat" is not asked again. `can` has "shell": a line
the person typed after a `!` (`{"do":"shell"}`, below) runs as a command as in Pi's own prompt, in a turn of its own,
`!!` without its output going to the model, its step "Running, kept from Pi" and then "Ran, kept from Pi"; a message is words, one that begins with `!` too. A provider's refusal, such as a used-up quota, is said by the provider's own sentence after its name ("OpenAI: You exceeded your current quota, …"), never as the answer Pi passes on, and "It refused the request." where the answer holds no sentence; it stays a failure. A model chosen in the chat holds for its conversation, as Pi's RPC keeps it, and does not become Pi's default. A picture goes whole
as for every agent (`send`, below), and by its path where Pi's model takes none. Signed out (no provider it can
use, or Pi's own words for a key or a sign-in that failed), the message is not sent and `"signin":true` shows the
Terminal. `moonship chat --agent pi --resume ID` goes on with a conversation Pi keeps; `form terminal` puts `pi
--session ID` in the Terminal once Pi rests. Going back (0.38) stays in the one conversation, whose file keeps both
ways, as with Pi's own `/tree`: the head's `before` names the message by its row there, one typed in the Terminal too.
Pi lets only an extension do it, and writes down no going back after which nothing is said. So Pi goes there with what
is said next, a message, a command or a summary: for that alone it is begun with `--extension FILE` (`back.mjs`) and
told `/moonship-back ROW`, before anything else. Until then an undo forgets it, and `form terminal` is refused. Where
Pi does not go back nothing is said to it: the message is not sent, a note says why, and the next one tries again.
`clear` begins another of Pi's conversations in the same chat, under an id of its own.
Pi typed into a shell tells its conversation itself (OSC 7577, `pi --session
ID`, words of its own after it or not, and `--agent-dir DIR` before it where Pi keeps its own in another folder) and
its Status (OSC 7501): its chat reads Pi's file of it as it grows, types a message into Pi's prompt as for Claude
Code, and stops it with one Esc. The file is looked for where the process's variables say: a Pi that names another
folder than those do, as one given it as a word alone, has no chat. A `shell` line is typed into Pi's prompt with
its `!` once Pi is quiet. As Pi's prompt runs all of what begins with `!`, a message there that begins with `!` is
refused, not typed. Neither a message nor a `shell` line is typed while Pi is stopped (Ctrl-Z) or another
program has the Terminal in front: a message stays `sending` with its `why` and goes once Pi is in front again,
within the bounds Claude Code's has. A `shell` line runs within five seconds of its asking or never: a note says
"… did not run: Pi was not in front."

While it is quiet, a Pi in its Terminal goes back, undoes that, begins a new conversation, compacts and takes another
model or thinking level from its chat (0.38). Going back stays in Pi's own file, as with its `/tree`: the conversation
keeps its id, the file both ways, and Undo goes to where it stood. Each row of the file names the one before it
(`parentId`), and the chat has what is on the way to the end: what is not is `gone`, also after a `/tree` of the
person's. Words in Pi's prompt stay there. Only an extension can have Pi go back. Moonship's is
`~/.pi/agent/extensions/moonship.js`, or in the folder `PI_CODING_AGENT_DIR` names, put there with the skill once the
person said yes. While it is not there `back` in the state says why, with `"offer":"set-up"` and that `file`, and
`{"key","do":"set-up"}` (a person's alone) puts it there and types `/reload`. Without it the rest is typed into Pi's
empty prompt (`/new`, `/compact`, `/model PROVIDER/ID`, `/thinking LEVEL`) and holds for that conversation too, but a new
one ends the chat: Pi tells of it only with its first message. With it the follower tells the Core (`Shows`, tag 71).
The extension comes to a socket of the follower's, `<runtime>/pi/TERMINAL.sock`, which lets in the Pi of that Terminal
and no other process. It says a JSON object a line: `{"hello":1,"session","file","reason","state"}`, then `{"state"}` as
it changes (`end`, `rows`, `model`, `thinkingLevel`, `contextUsage`, `tokens`, `cost`), and `{"leaves":REASON,"file"}`
before Pi goes to another conversation, for which it waits for `{"go":1}` 300 ms at most. It is asked
`{"n":1,"until":MS,"do":…}`: "back" with `message`, "undo", "new", "compact" with `about`, "model" with `provider` and
`model`, "thinking" with `level`, "send" with `text` and `pictures`, or "models". It answers `{"n":1,"ok":…}` or
`{"n":1,"error":WHY}`, and does nothing after `until`. A message that begins a turn waits in it until the files are
kept: one that comes meanwhile, typed in Pi too, goes into that turn, "send" is answered once it goes on, and all else
asked until then is refused as while Pi works. So the follower types nothing after a message to a quiet Pi until Pi works
or its file has the message, 7 s at most: Pi would read it only after the turn, behind what came during that.
With it the state has `context` and `usage`, the cost in it, and `can` has "room", how full the conversation is and not what fills it, and "images" where Pi's model takes any: a message
goes to Pi with them as one. Without it they go by their path. While Pi works or asks, and until it has one just chosen,
`model` and `effort` in `options` say `"why":"Once it is quiet."` and take no choice.

OpenCode (`chat:opencode`) and every agent of `agents/acp.rs`'s table are chats over ACP (`opencode acp`, `gemini --acp`
and so on), each read in its own dialect (its command output, sign-in, limits, questions, plans); a profile's program, home and
variables go along, and its words, but OpenCode's. Qwen Code and Kimi Code give the plan they ask to start on with the
question, as any agent may in a call of kind `switch_mode` while it says that its mode is `plan`; Gemini CLI names the file it
keeps it in, read where that is a plain file of at most 256 KB. `moonship chat --agent NAME --resume ID` goes on with one of their
conversations (`session/load`, or `session/resume` where the agent loads none). They are chats only when started as
one: typed into a shell, each stays a Terminal, and they have no `form terminal`; signed out, a note says to sign in
in a Terminal. Moonship says to them that it follows the protocol's sub-agents (`clientCapabilities.subagents`, 0.38):
each `subagent_update` is a step in the background, everything told by a sub-agent's own session is inside that step, and
what it asks is a card under its name. An agent that names none is not guessed about: a tool of its kind `think` is a
step like any other. `usage_update` is its total, and its cost where that is in dollars.

`conversations` lists Pi's (its session files) and OpenCode's (its `opencode.db`, read only, through
`sqlite3`; OpenCode 2 keeps its own beside those of OpenCode 1 in `session_v2` and `session_message`, and both are
read) with `"agent":"pi"` and `"agent":"opencode"` (`projects conversations`); `projects resume pi ID [chat]` and
`projects resume opencode ID [chat]` open them as a chat or in a Terminal (`pi --session ID`, `opencode --session ID`).
`projects conversation AGENT ID` looks into one of any agent before it goes on ([projects.md](projects.md#from-the-command-line)).

What the agents of that table keep themselves is not read. A chat had here with one of them is listed and searched by
its journal for as long as that is kept, 30 days after its tab closed, with `"journal":true` and the chat's own id.
Those begin with the last day that a tab had it, however long ago something was last said in it, and while Moonship
cannot read which chats have a tab none goes (0.62).
`projects resume gemini CHAT chat` opens it as `moonship chat --open CHAT` does, through the profile it was had with:
its agent loads the conversation, and where it cannot, the chat is there to be read and says that this one begins anew.
One whose first line is damaged, or whose agent this version does not know, is refused with nothing changed in it (0.62).
Through a profile that was removed it is opened to be read, and nothing goes on in another account (0.62; `no-profile` below).
Of the chats with an agent that lists its conversations itself, a journal adds only what that agent does not keep:
Antigravity's answers, whose history has the person's words alone, and the whole chat where the agent has nothing of it
any more, as Claude Code deletes its own after a month (0.62). A chat that went on with another agent is listed as that
one's (0.62). No conversation is listed twice.

Trust: before an agent's first process starts in a folder, the chat knows whether the folder is trusted: Claude Code's
own record (`projects[FOLDER].hasTrustDialogAccepted` in its `.claude.json`, which a chat only ever reads; since 0.42.1
that of every account a profile here has, and in the home folder) for the folder, a folder above it below the home
folder, or its repository (a yes for a repository covers its worktrees; none covers another repository in its folder,
as one downloaded there brings settings of its own; the home folder's covers only itself); Antigravity's
`trustedWorkspaces` for the folder itself; Codex's, which asks only inside a Git repository (a `.git` in the folder or
one above it), `[projects."FOLDER"] trust_level = "trusted"` in `$CODEX_HOME/config.toml` (or `~/.codex/config.toml`)
for the folder itself or its repository's main folder, read as strictly as Codex reads it (a record it cannot read
trusts nothing); and Moonship's own record, `<state>/trusted`, one folder a line, 0600, whose yes covers the repository
with its worktrees, whichever agent works there. Since 0.50 a line says which folder that is, by its disk, its number
there and when it was made: a yes is for that folder and not for its path, so another one in its place is asked about
again. On a disk that does not tell when a folder was made it is for that path as well, since such a disk gives the
number of a folder that is gone to the next one. A line of before, a path alone, stands for the folder that is there as
it is first looked at. One that Moonship made itself for a new project is in it too, marked `made`: nobody is asked
about that one, and it is written into no agent's own record; one inside another repository is asked about, as the agent
reads the settings of that too. A repository goes by its main folder; one that Git keeps as anything but the `.git` of a
folder, a bare one or a submodule's, goes by where it is kept (`~/git/orbit.git`), as Claude Code names it, and never by
the folder around that, which may hold other projects. A `.git` file counts as a worktree's only where the repository
names that folder as well, among the `worktrees` it keeps itself. A project's folder that lies in no repository goes for
the workspaces Moonship made of it too, by what it keeps of these and by nothing in their folders: the card there names
the project's folder, and Moonship's yes for that, as Claude Code's own, is one for what lies in such a workspace
outside its worktrees, down to where anything else has a `.git`. Where none says yes, the agent does not start: an ask
of allow, with no turn, `"trust":true`, `"title":"Do you trust this folder?"`, `what` the repository (or the folder),
`why` "Claude Code can read, change and run files here, and settings kept in the folder can run commands without
asking.", choices `trust` "Trust and Go On" (main) and `deny` "Don’t Trust" (no). The phase is asking and the first
words wait in the queue. The yes is kept in Moonship's record (never the agent's: Codex itself writes its record for the
folder when the chat begins a conversation there, as it does for its own program) and the words go; the no is a note
"Claude Code was not started. Its folder is not trusted." and every waiting message `failed`, "It was not sent.";
sending again asks once more. People answer it, as any approval. OpenCode and the agents over ACP but Antigravity have
Moonship's record alone, and Pi's chat asks nothing. Since 0.62 a line of that record that does not read costs no other
one, and the last one counts only with its end: what is left of one that was cut short may name a folder around the one
that was meant.

A start whose folder is not there yet (0.50, `projects begin`, [Make or clone the project
first](projects.md#make-or-clone-the-project-first)) has its chat from the press on: `moonship chat --begin KEY`, in a
Terminal in the folder above. No agent runs in it. It takes what a person writes and keeps it in one queue, `held`
"clone"; says how far the clone is (`clone` in the state); asks the question above once the folder is there, `held`
"trust", with where it is from and what stayed behind on another computer (`folder`, `address`, `private`, below);
brings what the person ticked; and waits for files that are still on their way to it. Then all that waits becomes one
message, the work gets its place, in the project's folder or on a branch of its own, and the program begins anew there
as the chat with the agent, in the same Terminal: a client's line ends for that moment and the next `hello` has another
`epoch`. Its first items say where the repository came from and what was made for it. A no starts nothing: a note says
so, with the action `start-again`, and the messages are `failed`. That note stands over a restart too, and nobody is
asked anew by themselves: `start-again` has all of these messages wait again, in their order, and asks once more. The next
message asks too, and where the agent is to open in its Terminal, those before it wait again with it.

Where the agent is to open in its Terminal and not as a chat, the same program stands in for it, with
`"then":"terminal"` in the state, and the agent's own takes its place there with all that was written as its first
words: the chat is over by that. A clone that failed or was stopped ends the chat too, and its Terminal closes: what
was written is in `projects coming ID`. The first agent that starts in a project that was cloned with nothing to do
waits in the same way for the yes, also one of a Terminal. Where it cannot be read then whether it is to wait, it does
not start, and the answer says why.

In a project with several repositories an agent starts with all of them, so each needs a yes: one for a repository is
for no other. What lies in the folder it starts in it has by that, as its own program does, and the yes for that folder
is enough: so in a folder without Git that holds them all. One card asks for all that none covers yet. For one folder it is the card
above, and `what` names that one, which may be another than the chat's: then the no says "Claude Code was not started.
The folder server is not trusted." For more it has `"title":"Do you trust these folders?"` and
`"folders":["/…/web","/…/server"]`, each as `what` names one, and `what` has them all, one after the other with ", "
between, for a client that knows of one; `why` is "Claude Code can read, change and run files in these folders, and
settings kept in them can run commands without asking." A client shows `folders` where the card has them. The yes is
kept for exactly those the card named. Where the project got another repository meanwhile a card for that one follows,
and so does one before the next message that begins a turn: a no there leaves the agent as it runs, and the note says
"Claude Code did not get the message. The folder server is not trusted." Of a repository whose folder is gone nothing is
asked, and it is not given to the agent.

What it is given of them is read from the project each time its program starts, new, resumed, as a fork or a side
question, and is kept nowhere else; one that wakes has those it had as it fell asleep, and one that joined the project
meanwhile comes as it does to an agent that runs. The folders that lie neither where it starts nor below go to it as its
own program takes them: Claude Code `--add-dir=FOLDER` for each, with `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1`;
Codex `runtimeWorkspaceRoots`, the conversation's own folder first, with `thread/start` and `thread/fork`, and with a
turn where the conversation lacks one, but never with `thread/resume`, as it has them from its record with any that a
person gave it; its own program in a Terminal `--add-dir FOLDER` for each as a conversation begins there, but beside the
name of a server and with one of its own (`--no-daemon`), where it asks before it writes in them; an agent over ACP
`additionalDirectories` with each session where its `sessionCapabilities` name them; Gemini CLI, five at most, and Qwen
Code `--include-directories FOLDER`. A Codex that refuses them goes on without, and a plain note says "This Codex works
in one folder. It may ask before it changes files in server."
And it is told of them once in a conversation: "This work has several Git repositories: web (here), server (../server).
Each has its own branch and commits. Read a repository’s AGENTS.md or CLAUDE.md before you change it, and commit inside
it.", in a piece of work with ports of its own with how those are shared out. Claude Code and Codex hear it from
Moonship's hook, Pi by `--append-system-prompt`, OpenCode and every agent over ACP behind the person's next message that is no
command of the agent's (`/init`): the item of the message has the person's words alone, and a plain note
`repositories-…` above it, in no turn, says "Kimi was told: This work has several …". Of an agent that cannot be given
the folders it says "Kimi was told where server is. It may ask before it changes files there.", with those words in
`more`. The head's `repositories` are the folders of all as the last message went. Where the project has one repository
nothing of this is there.

One that joins the project while a conversation goes on is the agent's from the next message that begins a turn, and a
plain note above that message says so: "docs was added. Claude Code has it from the next message on.", of more "docs and
api were added. Claude Code has them from the next message on." An agent whose program is given its folders or our words
as it starts begins anew before the message, as after a rest, and goes on with the conversation: Claude Code, Pi, and the
agents over ACP that take folders. Claude Code with work in the background goes on: it is given the files by
`apply_flag_settings`, `{"permissions":{"additionalDirectories":[…]}}`, with the words behind the message, and their
skills and commands as it starts next. Codex has the folders with the turn, and the words before it by
`thread/inject_items` as a developer's message, which no client shows as anybody's; so does a Codex in a Terminal, by a
message from its chat. An agent that takes none is told: "Kimi was told where docs is. It may ask before it changes files
there." So is one that could not go on with the conversation, or whose sub-agents still work: that one has the folder from
a later message on. One that left the project goes in the same way, and the chat says nothing of it; a conversation of
Codex's keeps its folder.

A scheduled task's run asks the same before its agent starts, with no card: of the
record where the agent keeps it as the task's profile starts it (Claude Code's `.claude.json` in the profile's
`CLAUDE_CONFIG_DIR`, Codex's `config.toml` in its `CODEX_HOME`, Antigravity's settings under its `HOME`, else where
the agent's own program finds them), and of Moonship's. Where none says yes, the run fails: "Trust this folder for
OpenCode first: open a chat of it in /…/orbit and answer its card." A task whose profile is gone fails with
"There is no profile called claude@work on this computer."

Who may do what: a client speaks for a program in one of the person's Terminals ("inside") when the Core does not say a
person asks, by the one road every person check of Moonship takes (its parents, its session and its terminal, see
[the command line of projects](projects.md#from-the-command-line)): a program put in the background with `&` or `nohup`, or left behind by a
parent that ended, is inside, and so is a command typed at a Terminal's prompt, as Moonship cannot tell a person from a
program there, and one the Core cannot place (one the Core could not answer for, as between an update and its restart,
is asked of it again at each request but a read or a stop, and, for one inside may not make, told "This computer's
Moonship has not restarted since it was updated. Quit and reopen Moonship, then try again."); when it runs any program but Moonship's own
(`moonship`, through which windows, phones over the Bridge and a person's commands speak); or when it says
`{"inside":true}`, at any time, which nothing takes back. Every `moonship chat` command run where `MOONSHIP_TERMINAL`, `MOONSHIP_CHAT` or
`CODEX_THREAD_ID` is set says it first, and `answer` and `form` refuse to run there at all. Inside, a client may read (`page`, `item`,
`commands`), send a message (with `file` and `part`) and stop, and nothing else, but that a program of the chat's own
Terminal asks the person for a key there (`secret`, 0.52); its messages carry `"by":"Terminal
4"`. In a Helper's chat it may only read: it sends with `moonship ask` or `assign` and stops with `moonship cancel`, which
know whose Helper it is, and the refusal says so. Windows, phones and a shell outside Moonship may do everything. This keeps an agent from allowing itself by
accident or by a simple trick; it is no wall against a program that runs as the same user and is out to deceive (one
that strips its environment and starts a session of its own with `setsid` gets past it). `moonship chat connect ID`
speaks the lines on standard input and output.

## Lines between a client and the program

UTF-8 JSON, one object a line, both ways. Unknown members and unknown kinds are ignored; an item of an unknown kind is
drawn by its `title`, or not at all if it has none. Numbers are milliseconds since 1970 or plain counts. A line is at most
4 MB.

### Hello

Client first: `{"hello":1,"app":"mac 0.18.0","by":"Ada's iPhone","since":{"epoch":"k3…","n":812},"last":40}` (`since` only
when it already holds a part of this chat; `by` is how its answers are signed, else `app`; `last` at most 500). The program
answers with

    {"hello":1,"version":"0.18.0","chat":"9f…","epoch":"k3…","agent":"claude","name":"Claude Code","folder":"/…/orbit",
     "clock":1797…,"paths":true,"find":true,"visuals":true,"pulls":true}

(`clock` is the time by the program's computer, 0.48: a client whose own differs by more than a second counts what is told
as "since then" by that one) and then either what changed since `n` (a `gone` if anything went, one or more `set` of every item changed since, whole),
or, when the epoch is another, the last `last` items and every item the state names (`asks`, `queue`), with `"around":true`
in the client's line the turns and the steps of the sub-agents they came in too, however long before (0.41.1); then the
`draft` where there is one (0.29), then the `state`.
`{"ready":true,"n":815}` ends this first part. Every line of the first part carries the `n` it brings the client to: one
whose connection ends between two of them asks from there and misses nothing. An
epoch is one run of numbering; it changes when the program starts anew or the conversation is cleared. A client with
another epoch drops what it held. An id is never another item's later, in an epoch to come either: what a client keeps by
it, such as a picture, stays right.

A client that folds finished turns says so with `"folded":true` (0.48, ADR-0079) and is told no more of them than it
shows. `last` counts what is told then, and the part goes back to where a turn begins, with the message that began it. The
first line of the program says which part that is:

    {"hello":1, …, "part":{"from":3302,"more":true,"left":{"t-1f…":243}}}

It is told without a gap from the place (`at`) `from` on, there is `more` before it, and of the turns in `left`, each with
the number of its own steps, only these items are told: the turn, messages, the words that stay in sight of it (its
`keeps`, 0.51), questions, notes, plans, and of the steps those that go on (a sub-agent's with all in it), that went wrong
and were not put right, that have pictures or whose output names a pull request. All of one comes when it is asked for, as it is opened
(`{"do":"page","turn":ID}`, and with `"group":true` all of those it belongs together with, 0.51: a part goes back to where
the first of them begins). A turn that runs is told item by item, and so is one of which fewer than eight items could
be left out. A program of before says nothing of a `part` and tells the last items as ever. A step at work that began
before `from` is told as well, alone, without its turn: a client counts it with those that work, and draws its row once a
page brings what is around it. Of a very long record of a conversation in a Terminal the program has read the end alone
when it says so (0.54): `more` is true all the same, and the first page of what is older may take a second.

### What the program tells

Each carries `n`, rising. A client that holds `n` holds everything up to it, from the first item it got on. An
item from long before is told anew as well, such as a turn once its files are counted: what lies between that and the
part held is not held. So a client keeps where the part without a gap begins, asks for older items from there, never from
the first it holds, and lets what is older than that and nothing needs pass by: a page brings it as it is then (0.41.1).

    {"n":816,"set":[ITEM,…]}              each is new or replaces the one with its id; order by "at" (a fraction, stable)
    {"n":817,"grow":{"id":"i31","from":120,"text":"…"}}       text appended to `text`; `from` is its length before, in UTF-16
                                          units; a client whose length differs asks {"do":"item","id":"i31"}
    {"n":818,"grow":{"id":"i32","from":0,"out":"…"}}          the same for a command's output
    {"n":819,"gone":["q2"]}               no longer part of the conversation, a turn with all that came in it: a message that
                                          waited and was taken back, or what came since where the Terminal goes on from
                                          an earlier message (0.22). What was said into such a turn and not read is part
                                          of none, and stays (0.55)
    {"n":820,"state":STATE}               whole, each time it changes
    {"n":821,"draft":{"text","at","by","after"?,"quotes"?:[QUOTE],"files"?:[FILE],"anew"?:true}}   what stands in the field, as a
                                          client last wrote it (0.29); `at` and `by` say when and who, `after` the number
                                          of the next message the chat makes, `anew` that the message is to begin a new
                                          conversation (0.51), told as gone once one began. An empty `text` with no quotes or files is a
                                          field emptied: a client that holds older words for this chat lets them go rather
                                          than bring them back. A message the chat sent at a client's word (it has the
                                          request's `key`) whose number is at least `after` and that says the same words
                                          (sent, sending, waiting or unsure) takes a draft of words alone along: the chat
                                          tells it emptied, at its start and at that message. History a follower reads
                                          back, a message moved back to wait, and one typed in the Terminal never do; one
                                          with quotes or files stays. What a client that keeps no draft (0.28) changed or
                                          cleared without sending is not known to the chat

Growth is gathered for 50 ms. What streams is complete in the `set` that ends it.

STATE:

    {"phase":"quiet|starting|working|asking|compacting|stopping|ended",
     "turn":{"began":1797…,"doing":"Running cargo bench"},          only while a turn runs
     "now":{"text":"Run the tests","since":1797…?,"item":"i31"?,"agents":3?}?,   what the agent does now, in the words to show, and
                                          since when (0.48): one line at the end of the chat, see below
     "options":[{"id":"model","name":"Model","value":"opus","shown":"Opus 5.5","choices":[{"id","name","about"?}]},
                {"id":"effort",…},{"id":"mode",…},{"id":"fast",…}],  only what this agent has; "locked":true while it can't change
          A choice of "mode" may carry, since 0.29, "access":"ask|edits|auto|full": what it lets the agent do unasked,
          the same four for every agent, its `name` "Ask Before Edits", "Accept Edits", "Auto", "Full Access" and its `about`
          what that means for this agent; or "plan":true for the mode that plans first and changes nothing ("Plan
          First"). While the plan's choice holds, the option has "before": the access choice it goes back to.
          The option has "begins":{"access":"full","of":"Work"} (0.54) in a chat whose profile can say what its agent
          does unasked: that word, "" where it says nothing, and the profile's name. `begins` below changes it. A client
          shows the access choices as one control and the plan's as a switch beside it; choices with neither are the
          agent's own and are shown as they are. A client before 0.29 shows every choice by its name.
          An option, or a single choice, may have "why":"Once it is quiet." (0.38): it cannot be chosen now, the
          program refuses it with those words, and a client shows it so. In a Terminal's Claude Code with Moonship's mod
          none of them has it while an answer runs (0.52)
          The option "effort" may have "own":"medium" (0.54): the level its model works at while none was chosen, as the
          agent itself says it. While `value` is "" that one holds, and `shown` names it: a client ticks it, and says
          of it that it is the default, as "Medium (Default)". Without `own` nobody knows which it is
          A choice of "model" may have "efforts":["low","high","max"] (0.52): how hard that model can think, for a
          client that chooses both for a message that waits. One that has none beside others that have some has no
          levels; where no choice has any the agent does not tell them, and `effort` stands as it is
     "asks":["i40"],                      items that wait for an answer, oldest first
     "queue":["i44"],"held":"The last turn failed."?,             waiting messages; `held`: why they don't go by themselves,
                                          and `go` sends them at once, whatever it says. "The last turn failed."
                                          after a failed turn, and after a turn its plan stopped "A message waits to
                                          be sent: send it once its plan starts anew.": since 0.29 either ends once a
                                          later turn ends `done`, and they go one turn after another; a turn
                                          that held only a line the person ran ends neither (0.30), as it says
                                          nothing of the agent. A message sent past it does not end it by going.
                                          "Paused since you stopped it." after a stop while some waited (0.29): a
                                          person's next message ends it, and so does a queue none waits in any more.
                                          Since 0.48 a stop in the agent's own program, with Esc in the Terminal
                                          this chat follows, holds them as well, and the next message may be typed
                                          there; a No there to what the agent asked holds nothing. Since 0.52 one
                                          before the agent said anything does, too, where the message it was given
                                          goes back into its prompt and no turn is left to say that it was stopped.
                                          "Moonship was restarted." where some waited as the chat began again: `go`
                                          ends it, and so does a queue none waits in any more. "edit" while one of
                                          them is being changed (0.50): `go` does not send past that
                                          "folder" (0.50): what waits was written for another folder, below; `go`
                                          sends none of those. "trust" (0.50): the folder it is to go on in is asked
                                          about first
     "folder":"/home/dev/notes"?,         where it works now (0.50), which `hello` says of the moment it was asked: a
                                          client gives it back as `in` with what it writes, and says its paths by it
     "moved":{"folder","left","from","loose":["a.py"],"undo":true}?,   it went on in `folder` from `from` (0.50), and
                                          nothing was said there yet, so that it can be taken back: "Going on in
                                          another folder" below. `left` names the files that stayed, as a sentence
                                          does ("a.py and b.py", "a.py and 3 other files"), and `loose` each
     "carry":{"to":"Work","of":"account","profile":"claude@work","at":"packs|opens"}?,   a copy of all of it is on its
                                          way to go on elsewhere (0.51): "Going on elsewhere" below. To another
                                          computer it says more: "Going on on another computer"
     "carried":{"to":"Work","of":"account","profile":"claude@work","session":UUID,"at":1797…}?,   where such a copy goes
                                          on, until something is said here again (0.51): a client says so over its
                                          field, with a way there, and asks once before it sends anything here. `of`
                                          is "computer" where it goes on on the one called `to`
     "can":["images","steer","queue","terminal","compact","clear","stop","move","change","draft","instead"],   "hard" too, ten
                                          seconds into a stop, in a Terminal with Claude Code alone (0.52: `follows`
                                          below); "move" and "draft": it takes the requests of 0.29 below;
                                          "instead" (0.48): `drop` takes a message that was not sent, and `send` puts
                                          another in its place or holds one again (`instead`, `hold`), so a client shows
                                          Edit and Dismiss beside Send Again; "change" (0.50): it takes `change`, so
                                          that nothing goes while somebody edits one that waits;
                                          "account" (0.51): all of it can go on under another account of its agent;
                                          "computer" (0.52): and on another computer, with its code;
                                          "anew" (0.51): `send` takes `anew`, so that a message can begin a new
                                          conversation, wherever "clear" is;
                                          "options" (0.52): a message that waits can go with a model, an effort and
                                          permissions of its own: `edit` and `send` take `options`;
                                          "agent" (0.54): another agent can go on in it, "Another agent goes on in the
                                          same chat" below; "task" (0.54): it takes `task` for one of `tasks`; "media"
                                          (0.54): it gives the films and sounds of `media`; "repositories" (0.54): the
                                          work has more than one, and it says what it changed in each;
                                          what the agent did nothing for yet comes back to its person, as in its own
                                          program (0.55): "recall": `stop` takes `take`; "unsend": `drop` takes one that
                                          is `unread`; and going back, `rewind` below, reaches every message:
                                          "anytime": also while it works, "midturn": also one sent into a turn, and
                                          "typed": in a chat of its own also one that was typed in its Terminal;
                                          no compact or clear while the form is terminal; "terminal": it goes on as
                                          its Terminal at any time and comes back, a turn and all (Codex, 0.23);
                                          without it a client stops a turn first. What is sent while the form is
                                          terminal waits for the chat to be back, for every agent (0.29), `held`
                                          saying so, in one line with the turn under way where that holds it too
     "context":{"used":84000,"of":1000000}?,   the tokens it holds and how many it may: only where the agent tells
                                          both. Claude Code's transcript has no size, so a conversation followed in a
                                          Terminal has it from its first automatic compaction on, or with
                                          Moonship's mod after each answer (0.38), and "context" in `can` with it.
                                          "kept" (0.53): until when Claude keeps it at hand, in ms, where that is
                                          an hour and it compacts by itself: going on after that costs all of it.
                                          "compacts" (0.54): the size at which it compacts by itself, where that is
                                          smaller than the room: how full it is counts against this one
     "limit":{"until":1797…,"name":"5-hour limit","span":18000000}?, "signin":true?,
     "signs":{"id"?:NOTE,"says"?,"url"?}?,   nobody is signed in, and the agent does that from this chat (0.57, Claude
                                          Code and Codex): `{"do":"act","action":"sign-in-here"}`, with the `id` of the
                                          failure that has the button, where one has it. While it goes, `says` where it
                                          is ("Waiting for you to sign in."), and after another account than before
                                          whose it is. `url` is a page that only a browser at the chat's own computer
                                          opens to any end. `signin` without `signs` leads to the Terminal
     "usedUp":{"until":1797…,"passed":true?,"missed":"terminal|conversation"?}?,
                                          its plan stopped the last turn and nothing happened since: no turn the
                                          model answered (a line the person ran with `!` is none), no message, the
                                          same conversation (0.29); `until` where the agent told when the plan
                                          starts anew (Claude Code and Codex). A limit told in a turn that ended
                                          well is none. `passed`: that time was over when it stopped, so it
                                          does not go on. `missed`: it was to go on, and did not, because what was
                                          said in the Terminal could not be read back, or which conversation the
                                          chat holds could not be told
     "goOn":{"at":1797…,"try"?:2,"tries"?:3}?,   it goes on at that time unless someone writes first (0.29), also in a
                                          Terminal, whose chat says so over the field with "Don't Go On", and where its
                                          agent sleeps, which is woken for it once (0.40); `can` has
                                          "go-on" while `usedUp` has an `until` and nothing waits in `queue`
                                          (0.53) its limit still held as it went on: it tries again 2, 5 and 15
                                          minutes after that, `try` says which of the `tries` comes at `at`. After
                                          the last `usedUp` is `passed`. A client says "Still used up. Tries again
                                          at 14:05 (2 of 3)."
     "cold":{"tokens":240000,"first"?:true}?,   (0.53) Claude's conversation is long, and nothing of it is kept at hand
                                          any more: the next message goes with all of it, or, with `first`, once it is
                                          compacted. `{"do":"shorten","first":true}` or `false` chooses, for this chat
                                          and those after it; none was chosen: all of it. `can` has "shorten" while a
                                          client may ask that. The button to send says "Compact and Send" with `first`,
                                          and beside it stands what a press changes: "Compact 240K", "Keep 240K". A
                                          message sent so waits in the queue while it compacts, and goes also where that
                                          failed. `/compact` itself goes as it is
     "servers":[{"port":5173,"url":"http://localhost:5173","name"?:"vite","by":"agent|left","step"?:ID}]?,   (0.53) the
                                          servers this conversation started that listen now, at most 20, the newest
                                          first: `agent`, one that a program of its agent's holds, `step` the command that
                                          runs it where that is known; `left`, one whose command is over and that goes on
                                          by itself. {"do":"end-server","port":5173} ends it, by TERM and after five
                                          seconds for good, and is answered once it is gone, else with why not. Looked
                                          at while a client is there. A client on another computer opens them as any
                                          server of that computer
     "background":3?,                     sub-agents still at work in the background; absent when none: Claude Code's
                                          and, since 0.38, Codex's, those of an Antigravity in a Terminal, and those an
                                          agent over ACP names
     "usage":{"input":1200000,"cached":980000,"output":45000,"cost":4.12?}?,   the tokens the whole conversation
                                          used (0.29): read fresh, read from the cache, written; `cost` in US dollars
                                          only as the agent counts it (Claude Code, Pi, and since 0.38 an agent over
                                          ACP that tells it in dollars, with no tokens). Codex tells the tokens alone
     "follows":true?,                     the conversation goes on in its Terminal's own program (0.19): what is said
                                          and chosen there comes here; `phase` is its Status's (working, asking,
                                          quiet) with or without a turn; "stop" is one Esc there, only while it
                                          works; ten seconds later, where it was not heard, a "stop" is another Esc
                                          (0.49), and with Claude Code `can` has "hard" then (0.52), which it never had
                                          before. That one presses Esc once more and has Moonship's mod end the turn,
                                          where it is there; if it works on two seconds later its program is ended,
                                          with all it runs, and the same conversation opens again in the same
                                          Terminal, as one that slept does (the note "asleep" says "Waking Claude
                                          Code…" meanwhile). The turn is `stopped`, what went on in the background is
                                          named by the note `"of":"lost"`, what waits stays held, what stood unsent in
                                          its prompt is back there, and a note says that it was ended. Where it could
                                          not be, a note says why and it goes on as it is. An option that is `locked`
                                          is chosen there.
                                          "back" in `can` (0.38), in place of "rewind": the agent's program there
                                          can go back to before a message, also where it says why not just now
     "back":{"why":WORDS,"offer":"terminal|set-up"?,"file"?}?,   why it goes back to no message of this conversation:
                                          a client says it at the press, with what helps, and asks nothing (0.38)
     "going":"back|undo|new"?,            the program there is asked to show another conversation (0.38), until it does
                                          or does not: the queue and what is sent wait for that
     "unsent":{"text":"and the tests","take":true?}?,   what was typed into Claude Code's own prompt there and not sent
                                          (0.49), as it stands once nothing was typed for a moment: a client says so
                                          over its field. With `take` it goes on in the chat: the client puts `text`
                                          under what stands in its field and asks for `take` with it. Without, only the
                                          screen tells of it, broken over its rows, and a client leads to the Terminal
     "proposes":"run the tests"?,         what Claude Code proposes in its empty prompt to say next (0.49), and in a chat
                                          of its own what it guesses once a turn a person began is over (0.51), until
                                          the next message or turn: a client shows it in its own empty field, where one
                                          key or touch takes it
     "status":[{"id":"status:index","text":"indexing"}]?,   what an extension that works in the agent says of itself
                                          for now (0.53): at most 12, in the order they came, each one line of at
                                          most 200 letters without colours; `id` stays the same while it says something
                                          else. Pi's extensions (`setStatus`, and widgets of text), in a chat of its own
                                          alone. A client shows them in one quiet line where nothing of more use stands
     "memory":{"bytes":6200000000,"text":"Uses 6.2 GB; this Mac is short of memory."}?,   the computer is short of
                                          memory, and the agent with all it started uses 1 GB or more and is among the
                                          three that use the most (0.53): told once for each time it is short, and gone
                                          when a turn begins, the agent sleeps, or there was enough for a minute. Looked
                                          for every ten seconds, only while a client is there
     "goal":{"text":"all tests pass","since"?:MS,"checks"?:2,"why"?:"Two of them fail.","met"?:true}?,   what Claude
                                          Code works on until it holds (0.53, its `/goal`), in a chat of its own and in a
                                          followed one: how often it looked whether it does, and why it did not. `met`: it
                                          holds, told until the next turn begins. Gone once it was ended. It goes on with
                                          its conversation, also past a restart. `can` has "goal" where one can be set
     "tasks":[{"id","name":"Morning numbers","when":"Every weekday at 09:00","next"?:MS,"paused"?:true,"runs"?:true,
               "last"?:{"at":MS,"end":"done","why"?}}]?,   the scheduled tasks that write into this conversation (0.54), and
                                          no others: `when` in words, `next` the time of the next one, not there for one
                                          that is paused or has none left, `end` how the last one went ("running",
                                          "asking", "done", "quiet", "failed", "stopped", "skipped", "missed", "paused").
                                          Looked up every three seconds while a client is there. {"do":"task"} pauses one,
                                          has it go on or run now, or takes it away
     "had":[{"agent":"claude","name":"Claude Code"}]?,   the agents that have a conversation of their own in this chat and
                                          are not the one there now (0.54): a client offers these first, "Back to Claude
                                          Code", and gives `agent` as `to`
     "title":"Mend the parser"?,          what the conversation is called (0.52): as its person named it, else as its agent
                                          does. Not told of a Helper
     "came":{"side":2,"fork":1,"rev":7}?, how many conversations began from this one (0.52), by how they did ("side", "fork",
                                          "own", "continue"): those that are open, and those in which something was said.
                                          `rev` is another number once something of them changed, a name or an end: a
                                          client asks for `kin` then, and not before. Absent where there are none
     "helper":true?,                      a Helper's, beside `follows`. It has messages, answers, questions and why one
                                          failed, and no steps, thoughts, tokens or times: `turn` has no `began`, the
                                          `turn` items neither `began` nor `ms`. Its options are "model", always
                                          `locked`, `shown` as its agent with the model it was opened with, and "mode",
                                          with "ask" ("Ask") and "edits" ("Edits allowed"): what the next message may do,
                                          and "ask" again once that went. `can` has "queue" and "draft", and "stop"
                                          while a turn runs or asks. `held`: "The last turn failed.", "Paused since it
                                          was stopped." or "Paused since it asked.", each until `go`; a person's next
                                          message ends the second, where all that waits is the person's
     "setup":{"doing":"Setting up: pnpm install"}?|{"failed":"Setup failed"}?,   what a new workspace runs before the
                                          agent's first start, while it runs and once it failed; the Terminal's Status
                                          says the same. Of several repositories "Setting up server: uv sync" and "Setup
                                          of server failed"
     "clone":{"address":"github.com/ada/orbit","folder":"/…/orbit","percent":43,"waits":"github.com"?,"stopping":true?}?,
                                          the folder this chat is to work in is still being cloned (0.50): `percent` is one
                                          number for the whole, `waits` the server's name while nothing comes from it.
                                          `can` has "stop", and `held` is "clone", then "trust" while a person is asked
                                          about the folder, then "Waits for photo.jpg from iPhone." where a file of what
                                          waits has not arrived. `setup` says what is done between the yes and the agent's
                                          start, "Copying .env from This Mac", or why it did not start, "It was not started"
     "wants":[{"path":".env"}]?,          files the person ticked in the question: the client whose answer had them, or
                                          that pressed Try Again, brings each with `bring` (0.50)
     "begins":true?,                      its start still waits for what it was ordered with (0.50): no agent is there yet
     "pulls":[{"url","repo","number",…}]?,the pull requests of the conversation, and how each stands (0.51): "The pull
                                          requests of a conversation" below
     "then":"terminal"?,                  this program only stands in for an agent that opens in this Terminal (0.50): a
                                          client shows all of a chat but its field, which is there only while a message
                                          that waits is being changed
     "form":"chat|terminal"}

`turn.doing` is what the main agent does: while a step inside a sub-agent runs, it stays the sub-agent's own step
("Asking a sub-agent: Survey the repository"). With `background` the phase may be quiet: a message can go, and the
Terminal's Status stays working, in the words of the newest of those steps. It ends with the agent's process at the latest.

`now` (0.48) is one line for the end of the chat, with a ring that turns, its `text` as it is told and the time since
`since`, which stays for as long as the same goes on. It is there whenever the agent works, and gone while a card asks,
while the conversation is compacted (that has a line of its own) and at rest. What it says, the first that holds:
"Stopping…"; "Starting Claude Code"; what the agent waits for or tries again, as it says itself ("Claude is overloaded,
retrying (3 of 10)", also in a followed chat since 0.53, where it is read off the screen of its Terminal while Claude Code
shows it there), or, where Claude Code has said nothing for ten minutes while it waits for an answer, "No answer for 10
minutes", in tens (0.53); the main agent's newest step under way, by its `about`, else as in `turn.doing`, with "and 2 more"
where others run beside it, or "Waiting for 3 agents" where all of them are sub-agents; "Thinking", "Writing"; "Waiting for
Claude" until the first word, thought or step of the turn; "Working" where the Terminal says so and no turn is known. At
rest, while sub-agents still work in the background: "Waiting for 3 agents", since the first of them began; a server left
running is nothing it waits for. `item` is the step or thought it speaks of: a client that has that item's own row at the
end of the chat, with the same words and time, leaves the line out; a thought with no words yet needs no row beside it.
`agents` is how many sub-agents it waits for: a client that says over its field how many work says these words and their
time there, and leaves the line out. `"starts":{"servers":["github"],"hooks":["format.sh"]}` (0.54) is what an agent
that starts has waited for since a while, which `text` says too: "Starting Claude Code with the MCP servers github",
"Starting Claude Code: a hook runs, format.sh". No `since`: not known, as in a Helper's chat. Since 0.49 a thought says what it is
about in place of "Thinking", once it has said so: its newest heading, else its first sentence. A client shows no more of
an open thought than this line, and its words where the person opens it. `until` (0.49) is when something is tried again:
the line counts down to it ("in 12 s") in place of counting up.

`"compacting":MS` (0.49) is since when the conversation is compacted, while it is, for the line a client has for that.

`"todos":{"item":ID,"done":2,"of":5,"at":2?,"text"?}` (0.49) is the list of what the agent does that stands over the field
now: the `plan` item it is, which every client is told with the first lines however far back it is; how many of its steps
are done, of how many; and the one it is at, by its place, with its words: the one under way, else the first that is not
done, and none where all are. The program decides which list stands, and until when, for all clients alike: the newest the
agent wrote. It stays past its turn until another begins, so that the last tick is seen; and past that, too, while
something of it is left and the agent keeps one list through the conversation, as Claude does. A client shows it as one
row over the field, a press opens and folds its steps in place, and nothing is drawn as under way while the agent rests.
With a program of before, which tells no `todos`, it takes the `plan` of the turn that runs.

`"waits":[{"id":"release-742","says":"Sign in at App Store Connect","url"?,"since":MS}]` (0.52) is what the person is to do
elsewhere for this agent (`moonship signal open ID --says … [--url …]`), the oldest first; not there while nothing waits.
The computer's Core has it, for every conversation of an agent in one of its Terminals (it says `{"do":"around"}` at the
chat's socket as something of it changes, and the program asks for all of it with the request `Around`, tag 150): each
change is told as any of the state. A client shows it as a quiet row over the field with the words, the link and Done, which is `waited` (below). It
is no phase: the agent may work on. In the list the row of that Terminal says "Waits for you: Sign in at App Store
Connect".

`"helpers":[{"id":R,"session":R,"terminal":"12","agent":"codex","name":"Codex","about":"Check the page","model"?,
"at":"works|asks|done|failed|stopped","says"?:"Which colour?","ask"?:R}]` (0.52) are the agents this conversation's agent
began (`moonship ask`, `moonship assign`), and those they began in turn, the first begun first, as long as their Terminals
are there; not there where it began none. `session` and `terminal` are how each one's own chat is reached
(`helper-chats`), `name` is the name a person gave it, else its agent's, `about` the first line of what it was asked
first. `says` is what it asks, whole up to 4,000 letters, or one line of its answer or of why it failed. While it has an
`ask`, a person may answer that here, without going to its own chat: `answer` with that `ask` (below). It is not among
`asks` and no phase: this conversation's own agent works or rests as before, and a message goes to it as ever. So a client
tells it beside the conversation, in one line that opens its card, "Codex asks: Which colour?", several as one. The agent
that began it may answer first (`moonship reply`), or it asks no more: then `ask` is not there. What a person asked such an
agent in its own chat is asked there alone, and has no `ask`. Once it was answered here it is an item of this conversation,
an `ask` as below with `"from":{"ask":R,"agent","name","session","terminal"}` and "Codex asks: Which colour?" for its
title. The computer's Core tells the program of them as of `waits`. While a chat's program tells them, the notification of
such a question is of this conversation and leads here, once.

### Items

All have `id`, `kind`, `at`. `turn` is the id of the turn they belong to. `in` names the step of a sub-agent they belong to.
Ids are opaque and never reused in a chat, also once their item is gone. A queued message is a `user` item `waiting`; it keeps its id when it goes, and a
`set` gives it its new `at`, after everything before it. The message that opens a turn comes before the `turn` item and
has no `turn`; a message sent into a running turn has it. `when` (0.51), since 1970, on every item but a turn: when it came
about, a step or a text as it began, a message as it went, by the agent's own record where that says it, else by the
program's clock. One read back from a record that does not say has none.

    user    {"text","files":[{"name","type","bytes","path","w"?,"h"?}],"state":"waiting|sending|sent|unsure|failed","why"?,"by"?,
            "unread"?}
            A file with `w` and `h` is a picture that can be shown, so large in points for the eye (turned as it is
            meant to be): {"do":"picture"} gives it, the same way for one sent from the chat and for one typed into
            the Terminal, whose mark (`[Image #1]`) is not among the words then. One without them may still be a
            picture at `path`, from before 0.20.0.
            waiting = in the queue. unsure = it may have arrived: never sent again by itself. What an agent in its own
            program had taken as it worked goes with its process: where that ended before it read a message, the chat
            of the conversation that goes on has it `failed` (0.38), "Claude Code ended before it read this." or, of
            Pi, "It was not sent."
            `"unread":true` (0.48) on one `sending` or `sent`: the agent has it and has not read it yet, as it does once
            the step that runs is over, or its turn. It goes as the message is read. One that is read in the turn it
            was sent into stays there; one that waited until that was over begins the next: it gets a new `at` then, after
            all of that turn, and no `turn`. Those that waited together begin one turn. A client says under it
            "Waiting to be read", and, where its `turn` has the `end` "stopped", "Not read before you stopped it."
            Nothing is cut off for one (0.51): Claude Code reads it with the next result of a tool, or once the answer
            that streams is whole, which then is a turn of its own. So that this comes soon, a command or a sub-agent
            that its turn waits for goes on in the background meanwhile (`background` on its step), a command from three
            seconds after it began on, and not one whose end another of the same moment waits for. Nothing does for a
            command of the agent's own (`/review`), which is read once the turn is over and no sooner. A stop takes back
            what an agent has not read, as Claude Code and Pi let it, and behind it what waits here until the files are
            kept: it is `waiting` again, at the head of the queue, which is `held`, "Paused since you stopped it." What
            is said while the stop is on its way goes after that, once the turn is over, and lifts the pause as any new
            message does. To a client that asks for it with the stop (`take`, 0.55) those words come back instead, and
            one alone comes back at any time with `drop`: a client has Edit under each that waits so where `can` has
            "unsend", and ↑ in its empty field takes up the last of these and of the queue.
            `"unseen":3` (0.49) on one that waits: so many characters nobody sees, as a copied text may hold to give an
            agent orders, were left out of it; once it goes, a note says so under it.
            `"media":[{"n","file","name","type","play","bytes","ms"?,"w"?,"h"?}]` (0.54): the films and sounds it went
            with, "Films and sounds" below.
            `"changing":{"by":"iPhone"}` (0.50) on one that waits: somebody edits it there, and nothing of the queue goes
            until they are done. `"awaits":[{"name":"photo.jpg","from":"iPhone"}]` (0.50): files of it that have not
            arrived on this computer yet; it does not go without them.
            `"options":[{"id":"model","value":"opus","shown":"Opus 5.5"},{"id":"effort",…},{"id":"mode",…}]` (0.52) on
            one that waits: what it goes with where that is other than the conversation has. The agent takes them right
            before it goes, and they hold from then on. A client says it beside its words, "with Opus 5.5 · High".
            `by` on a message says who wrote it where no person did here: "Terminal" for what was typed in the
            Terminal's own program, "Terminal 2" for what a program there gave, a part's name as it gave it
            ("Pull requests"), "A program outside Moonship" (0.30; the computer's name before) for words given with
            `moonship chat give` from outside every Terminal and no `--by`, and "Moonship at the reset" for the
            "continue" of a plan's reset; a person's message has none, nor has a scheduled task's, which carries `task`, `{"id","name"}`, instead.
            Every one with a `by` but "Terminal", and a scheduled task's, goes with a plain note over it, `ID-task`,
            put as it goes (0.29):
            "Scheduled task “Nightly review” sent this.", "Pull requests sent this.", "Terminal 2 sent this.",
            "A program outside Moonship sent this.", "Moonship sent this at the plan's reset." While it waits, the
            window's row in the queue and `moonship chat read` name the sender before its words ("Pull requests:
            …"). A chat before 0.29 puts no note. In a Helper's chat every message that may change files says so there,
            "Terminal 2 sent this. Edits allowed.", a person's own "Edits allowed." alone; the message has
            `"access":"edits"`, also while it waits, and the opener's says `why` it waits, "Waits for the turn before
            it." What a part of Moonship gave (`chat::part_of`: "Pull requests"
            alone so far) a window of 0.30 draws as Moonship's, under "Moonship · Pull requests" and folded to its
            first lines, never as the person's, and draws no note over it. On a draft and on a card's answer, `by` is the client that wrote it, as its
            hello signs it, or "someone". On a `turn`, `by` says why it ended instead (below).
            A Codex or Antigravity that goes on in its Terminal (`follows`) is given a message by its own server,
            pictures as pictures; it is `sent` once the agent has read it. A Claude Code there
            gets it pasted into its prompt, what
            was typed there put aside first and back after, a command half typed or a line for the shell once
            Ctrl+S is pressed there; held while it asks. Where Moonship's mod is in it (0.52), words alone are written
            there by that, whole and as the person's own, where Claude is told of a long paste that it was pasted, also
            over what cannot be put aside, which comes back after; Return is a key as ever. It is `sent` once the prompt
            lets it go, and the next goes then; `unsure` when it stays there 20 seconds after its Return, and
            since 0.52 when Claude Code rests and has nothing of it 10 seconds after it went, until it has;
            `failed` with "There is unsent text in the Terminal's own prompt." or "The Terminal shows something
            else now." (a picker, a pager, a question) when it cannot go. While Claude Code is stopped (Ctrl-Z)
            or another program has the Terminal in front, nothing is typed there: the message stays `sending`
            with `why` "Claude Code in Terminal 2 is stopped or behind another program. It is typed once Claude
            Code is in front again." and goes then by itself, only while somebody can see it go: a minute after
            the last client left, or after ten minutes, it is `failed` ("It was not sent: …") with its words
            kept, as any message that was not sent. An answer or a Stop given then is refused with
            "… is stopped or behind another program: bring it to the front and try again." The Core does that check as it writes
            (request `WriteFor`, 0.29), and a message not typed yet asks it first, with a `WriteFor` of no bytes that
            writes nothing: stopped, the real program gives its screen back and the shell's prompt is all that
            shows, so the message waits as above, and "The Terminal shows something else now." is said only while
            the agent is in front and the screen is not its prompt. A Core of 0.28, met for the minutes of an update, does not know it: the
            chat then looks itself whether the agent's own process is stopped in its terminal, and else types
            as 0.28 typed, so a message neither waits for ever nor ends the chat then. Words that begin with `!` go with a
            space before them, so that they stay words. Files go as their paths in its words, and stay on
            that computer for 30 days; Claude Code takes a picture in from its path (0.19.2). When the Terminal
            shows something of its own in place of its prompt (after `/model`, or with such a failure), a note
            says "Claude Code shows this in the Terminal." with the action `terminal`.
            "by":"Terminal": typed in the Terminal's own program, while a chat follows it or before it was one.
            What a person gave along with a no, or wrote as what to change in a plan, is one too, after its card.
            Its words are kept as they were typed. A client shows the code, lists, quotes and links in them as
            the list `typed` of `crates/moonship/tests/markdown/cases.json` says (0.51), and copies them as they are.
    text    {"text","open"?,"plan"?,"pictures"?}    the agent's words, Markdown. `open` while it streams. A plan it asks
                                                    to start on is one, right before its card, with `"plan":true` (0.38).
                                                    A fence of `mermaid` or `math` and a formula in it are text like any
                                                    other here: the client draws them, or shows them as they are
                                                    (ADR-0054). How a client reads the Markdown is in
                                                    `crates/moonship/tests/markdown/cases.json`, whose `about`
                                                    says the rules: remarks, folded parts, notes and small HTML
                                                    are `more` there (0.51)
            `pictures` are those it shows, `![words](target)` or `<img src="target">`, and those it names in other words
            (0.31), at most 20: [{"type","bytes","w","h","file","as"?} | {"as","why"}], `file` being the whole path on the
            chat's computer; {"do":"picture"} gives them by their place here. Those it shows come first (0.52), in its order
            and each once: `as` is the target as it is written there, so that a client puts each where the answer has it. One
            there is none of has no size and says `why`: "gone" (no such file), "kind" (no picture that can be shown),
            "large" or "late" (not read in time). They are told as each is written to its end, while the answer is still
            `open`, and a number never becomes another picture's as it goes on; one that was "gone" is looked for once more as
            its turn ends. What is no picture by its name (.png, .jpg, .jpeg, .gif, .webp) and what is on the web is not told
            of: it stays a link. `media` (0.54) are the films and sounds it names, once it is whole: "Films and sounds" below.
    thought {"text","ms"?,"open"?}
                                                    What some of Claude's models say to the person between their steps
                                                    comes as thinking, signed as such words: it is a `text` (0.51), a
                                                    thought only while it streams, as nothing tells it from one before
                                                    it is whole. The `set` that ends it has the same id and the other
                                                    kind.
    step    {"verb":"read|search|edit|run|fetch|agent|ask|tool","title":"Edited","what":"src/render.rs","state":"doing|done|
            failed|stopped|refused","add"?,"del"?,"diff"?,"out"?,"cut"?,"log"?,"exit"?,"ms"?,"short"?,"pictures"?,"why"?}
            `pictures` are those the agent looked at or a tool gave it, at most 20: [{"type","bytes","w","h"}], `type`
            one of image/png, image/jpeg, image/gif, image/webp, read from what they are and not from what they are
            called; {"do":"picture"} gives them. One that is none of these, or is broken, is not among them.
            `title` says what is done, or was: "Reading", then "Read". One that read, edited, searched or fetched and `failed`
            was only tried (0.51): "Tried to read".
            `what` is a path in the folder, a command, words searched; `short` a command for the line, without a leading
            `cd` into the chat's own folder, `what` staying whole. One that goes into another repository of the project
            by its whole path has the way there from the chat's folder instead, where that is shorter:
            `cd "/…/server" && npm test` is `cd ../server && npm test`. A step that is opened or copied gives `what`, or
            `short` where `what` ends with it. `diff` is unified, at most 64 KB; `out` at most 4 KB of the end here,
            `cut` how much is missing; {"do":"item"} gives the last 1 MB, up to 1.25 MB while it goes on. It is what a
            Terminal would show of what was printed (0.51): a line that redraws itself, as a bar of progress does, is the one
            it was at last, and of the codes of a terminal only those of colours and looks are left in it (`ESC[…m`), never
            one cut in two. A client draws them or takes them out; what it copies has none. What still comes by `grow` is as
            it was printed.
            A command tells its `out` as it prints it, while the agent waits for it as well as in the background. Claude
            Code says nothing of that before the command ends (0.52): the file its shell prints to is read, once a second
            at most and while a client is there, also where Claude Code runs in its Terminal. A command that is over
            within a second is told at its end alone, and of two that run at once with the very same words neither is.
            `log` (0.52) is the path of the file with all that a command printed, where its agent kept a part of it
            alone: `out` is that part then, whatever `cut` says. It lies on the chat's own computer.
            `about` (0.48) is what the agent runs a command for, in its own words and on one line, at most 200
            characters: "Run the tests of the parser", from what it says beside the command or in a comment over it. A
            client shows it as the step's line in the place of title and command, whatever language it is in, and the
            command itself once the step is opened or copied.
            `"found":{"files":4,"hits"?:17,"more"?:true}` (0.52) on a search, and on a command that is one and nothing else
            (`rg -n todo src | head`, `git grep`, `find`): in how many files and at how many places it found something,
            without `hits` where it names files alone, and `more` where its output was cut or let no more through. None
            where its output is not understood. {"do":"item"} gives `"hits":[{"path","line"?,"text"?,"marks"?:[[4,9]]}]`
            besides, at most 500, with how many there are beyond these as the item's `more`; `marks` are where it stands
            in `text`, from and to, in units of UTF-16.
            `"lines":{"from":120,"count":80,"of"?:612}` (0.53) on one that read a file, as far as its agent tells which: the
            first line it read, how many, and how many the file had. {"do":"item"} gives `"read":TEXT` besides, those lines as
            they were then and without their numbers. The chat keeps none of it: it is taken from the agent's own record as
            it is asked for, and where that has it no more the item says so in `error`. Claude Code's steps have it.
            `"input":true` (0.53) on a step of verb `tool`: {"do":"item"} gives `"input":JSON`, what the tool was given, name by
            name, with its longest texts cut ("…") past 64 KB. `out` stays what came back.
            `"links":[{"title","url"}]` (0.53) on a search of the web: the pages it found, http and https alone, each once, the
            first 10, and all of them, up to 100, in {"do":"item"}. A client shows them in the place of `out`, which says
            the same in the agent's words. Claude Code's steps have it.
            `"mended":STEP` (0.51) on one that went wrong, `failed` or with an `exit` other than 0: that later step of its
            turn did the same again and went well: the same command or one for the same (`about`), the same file, the
            same search; of tests and checks one at least as wide in the same folder, whatever words it was begun with.
            It comes by `set` as the later one ends. Such a step is not counted as failed and is drawn as one that went
            well; opened it says all it said.
            `"again":{"of":STEP,"times":4,"add":9,"del":5}` (0.51) on an edit of a file that was edited before in the same
            stretch: `of` is the first of them, `times` how many there are up to this one, `add` and `del` what they come
            to. A stretch ends with words, a message, a question, a command or a sub-agent. A client draws one row for
            all with the same `of`, by the last of them it holds: "Edited src/render.rs · 4 times +9 −5".
            `"background":true,"began"` for a step that goes on by itself (a sub-agent or a command started in the
            background, or moved there later): it stays `doing`, its turn ended or not, until the agent says how it
            ended; `ms` counts from `began`. A command's `out` and `exit` are then the end of what it printed. A
            sub-agent's `out` is its report alone, and none when the report is an item inside its step already. When
            the process goes, they end `stopped`. In Claude Code's Terminal they end as Claude hears of it, also in the
            middle of a turn, and a sub-agent of its that is told more works again: the step that told it is
            "Asking a sub-agent" then (0.48), and its
            `what` is what that one was begun for and then what it was told, "Rooms · Build them" (0.52). What such a step does and says may come after later turns, `at`
            and all: it belongs under its step (`in`), in the turn that started it.
            One rule finds a sub-agent at work, for every agent: "verb":"agent", `doing`, `background`, and no `in`.
            `"does":{"text":"Run the tests","since"?}` (0.48) on such a step, or on one its agent waits for, is what the
            sub-agent does now and since when, in the words `now` has for the agent itself, with no more than the ends of
            long paths ("Reading …/src/main.rs"). While it thinks and says not about what, it is the last step it is
            through with, and since when ("Searched CACHE_KEY"), as its tools take no time: "Thinking" stands only where
            it has done nothing yet (0.51). It comes of the steps inside it; of Claude Code's in a Terminal, which
            tells none, of the end of the record Claude Code keeps of each, looked at once a second and only while a
            client is there. None while that is not known, and none once it ended: a client says then that it is a
            sub-agent, and never that it works on something. `came` is what came of one that ended, in one line: why it
            failed, as its `why` says ("You've hit your weekly limit · resets 9pm"), else how its report begins; none
            where there is neither, or it was stopped, and `state` says it. A client lists those that ended beside the ones at work.
            `"agent":{"type"?:"Explore","model"?:"Opus 5.6","effort"?:"high","tokens"?:41200,"uses"?:14,"task"?,"opens"?:true}`
            (0.51) on such a step is what is known of the sub-agent: the kind it was begun as, by that one's own name; its
            model as people call it, and how hard that thinks; how many tokens it holds and how many tools it used; the
            first 300 characters of what it was given, of which the whole `item` has all. Each is there once it is known
            and may come later by `set`; none is made up, and no agent tells all of them. `opens` says that what it said
            and did can be read (`page` with `in`, below): the items in its step, where the agent tells the chat of them.
            Claude Code in its Terminal tells nothing of it; there the record it keeps of each sub-agent is read, whole,
            once a client asks, and what comes to that is told to every client from then on, as items in that step (`set`),
            for as long as the sub-agent works and a client is there. No such item stands in the conversation itself:
            none comes in its pages, in `find` or in the first part after `hello`, and after a lost connection a client
            asks for the page again. A message it was sent is a `user` item `"by":"Claude"`; what it was begun with is
            `task` alone. A sub-agent it began itself is a step in it that opens the same way.
            Claude Code tells that one ended while work of its own goes on in the background, after which it may go on by
            itself: it is `done`, "Its own work in the background goes on." in `why` and `came`, and `doing` again, as the
            same step, once it writes again.
            **A run of Claude Code's own workflow** (0.53) is such a step, "Running a workflow", `what` its name. Its
            `agent` has `"flow":[{"name":"Review","had":5,"done":2,"failed":1,"members":[{"id","what","state","began"?,"ms"?}]}]`:
            its phases in the order they began, how many sub-agents each has, how many are done and how many failed, and the
            first 60 of all by the ids of their steps. Those steps are in no page: they come with `agents` and by `set`, `in`
            the step of the run, `agent.phase` the phase, and open as any other. A run writes a journal beside its members'
            records, which is looked at every two seconds while it goes on and a client is there. A member that was at work
            as the run ended is `stopped`, and none that ended works again.
            Codex and Antigravity end the step that began one at once and the sub-agent goes on in a conversation of
            its own (0.38), so a step of theirs that was `done` is `doing` again, under the title "Asking a
            sub-agent", for as long as the sub-agent works, and once more when it is given more: with Codex the step
            that gave it that. It ends `done`, `stopped` or `failed` with its `ms`; with Codex `out` is what the
            sub-agent said last or why it failed ("Codex’s server stopped in the middle of this turn."). As that server
            is there again it is asked how each stands that worked, and a step ends once it answers, however late; those
            of one that stays away for 20 seconds end `failed`. Antigravity tells one step for all that it began, done
            once each of them is; one whose stream breaks is listened to again after 0.5, 1, 2 and 4 seconds, and then
            counts as done. A sub-agent's own sub-agents are not told.
            One goes on while a Codex in its Terminal goes back or begins a new conversation, as a command it left running
            does: its step stays, or stands above the new conversation. Before the message that gave it its work, or an
            earlier one, that Codex does not go back meanwhile ("It works now: stop it first."); in a chat of Codex's own
            it goes back once none works.
            An agent over ACP that lost sight of one ends it `stopped`: "Kimi no longer knows whether it works."
            `"stop":true` (0.29) while such a step can be stopped by itself, the conversation going on:
            {"do":"act","id":STEP,"action":"stop"} stops it (Claude Code, which knows it as a task by then; since 0.38 a
            sub-agent of Codex's, and one over ACP that its agent lets be cancelled; since 0.52 a sub-agent or a command
            in the background of a Claude Code in its Terminal, where Moonship's mod is in it). One of Codex's that had ended
            unheard is told then as it ended, and `stopped` where its server does not know it.
            What another agent wrote to it is a `tool` step, "Message from a sub-agent" with what that one was begun for,
            or "Message from another agent" with the name of its session, and the words are a `text` in it (0.48).
            `why` (0.42.1) is what let a step run that is asked about otherwise: "Allowed without asking, by
            CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS." Claude Code itself leaves that variable out of account in a
            chat, so the chat says yes to a dangerous removal by it, with no card, where Claude Code's own terminal would
            have asked nothing: only under Full Access (`bypassPermissions`), and only where nothing else asks for it.
            Where something takes the variable its effect, the card comes, and its `why` names that ("… has no effect here:
            a rule denies Bash(curl *).").
            A deletion Claude Code could not check is `refused` at once under Full Access and in Auto where the setting
            `unchecked-deletions` of that computer is `refuse` (0.52), with `"by":"settings"`, titled "Not run", with the `why`
            "Claude Code could not check what this would delete, so it was refused, as your settings say." and no `out`: no
            card comes, and a client says "refused · could not be checked" where another refused step says "not allowed". In
            a followed conversation Moonship's mod does the same before anything is asked in the Terminal.
            What Claude Code's automatic mode did not let run is `refused` too (0.53), with `"by":"auto"`, titled "Not run", its
            reason as the `why` ("Auto mode: It would empty the folder of the backups."): a client says "refused by auto mode".
            A step Codex did not run is `refused` and titled "Not run", "Not made" for an edit (0.29), never "Ran" or
            "Edited". One its own reviewer judged under Auto says so: "Refused by Codex’s reviewer" (`refused`), "Not
            run, Codex’s review failed" (`failed`) or "Not run, its review was stopped" (`stopped`), "Not made" for an
            edit, with the reviewer's words in `out`. A line the person ran with `!` in a Codex chat is a `run` step
            `"by":"you"` with no `turn`, on its own line as in a Pi chat. A thought of Pi's and of Codex's has its `ms`.
            The setup of a new workspace is a `run` step with `"turn":null`, the id "setup" and what it prints in `out`.
            Work in several repositories has one for each that has a setup, "setup", "setup-2" and so on, titled "Setting
            up server" and then "Set up server" in the place of "Running" and "Ran": they run one after the other, each in
            its own folder, and the agent starts after the last. One that failed, was stopped or may have run has a note
            under it, "setup-note", "setup-note-2" and so on ("Setup of server ended with 1."), with two actions: `again`
            ("Run Again") runs that one alone, and `start` leaves it as it is, "Start Anyway" for the last and "Go On"
            while others wait, which then run.
            **What the agent changed in its list** (0.52) is a step too, where it did so:
            `"list":{"done":3,"of":7,"changed":[{"how":"done|doing|added|next|renamed|removed","text":"Write the parser"}],"more"?:12}`
            beside `"verb":"tool"`, the `title` and `what` of which say the same for a client that has no words for it
            ("Completed", "Write the parser, started Run the tests"). `changed` names at most 8 and `more` how many there
            are besides; `done` and `of` are how the list stood then, and in the whole `item` `"list"` has all of it as
            `"tasks":[{"text","state"}]`. What changes with nothing else done in between is one step, told anew. The list
            itself is the `plan`, below, and stands as it is now.
            **An edit of what the agent knows from then on** (0.52) has `"memory":{"line"?:"Release notes are written in English."}`:
            Claude Code's `CLAUDE.md`, `CLAUDE.local.md`, a rule in `.claude/rules` or one of its notes on the project, for
            another agent its own such file. `line` is the first line that is new, in plain words; none where it only lost
            some, or its lines are not kept. A client says "Remembered: …", else "Memory changed", and leads to what the
            agent knows (`look` at `memory`).
    ask     {"of":"allow|choose|form|link","title":"Run this command?","code"?,"what"?,"where"?,"why"?,"cut"?,"partial"?,"step"?,"diff"?,"short"?,"trust"?,"folders"?,"plan"?,
             "questions":[{"id","title","header"?,"many"?,"own"?,"choices":[{"id","name","about"?,"preview"?}]}], for choose
             "choices":[{"id","name","main"?,"no"?,"standing"?}],                                for allow: the agent's own answers
             "number"?,"count"?,"skip"?:"stop","notes"?:true,"action"?:{"id","name"},
             "answer"?:{"by":"Ada's iPhone","choice"|"answers","words"?,"notes"?,"files"?}, "state":"open|answered|gone"}
            `code` (a command, a change, what a tool is given), `what` (a path, an address) go whole; past 64 KB `code`
            is its beginning with `"cut":true`, and {"do":"item"} gives it whole. `partial` is said where the agent itself
            gave only part: "The agent does not say more." `where` (0.51) is the folder a command runs in, told only where
            the agent says so and it is another than the chat's: never a guess. `why` is what the agent wants it for, in its own
            words: a client shows it before what is asked, so that a long command does not hide it, and keeps it under the
            line that an answered card leaves. `step` is the id of the step the approval is for; `diff`, for
            an edit, the change in the shape of a step's diff (`code` holds it as well, for readers before). `short` is
            for the row of the list only. A question's `title`, and the `name` and `about` of its choices, are Markdown; a
            name's are the marks within a line alone, and "(Recommended)" at its end, or that word in the language it asks in,
            is the agent's for the choice it would take, for a client to show apart. `header` (0.48) is a word or two that name the question. `preview`
            (0.48) is what a choice would look like, a drawing or some code, to be shown in letters of one width with its
            blanks and line breaks as they are: at most 8 KB, whole lines, with a line "…" after them where there was more.
            Where a question has any, a press only chooses, so that each can be looked at. They are gone once the card is
            answered or withdrawn. Claude Code gives them in a chat's own program, and since 0.52 in its Terminal where
            Moonship's mod is in it; on its screen there are none.
            `plan` (0.38) is the id of the `text` that is the plan it asks to start on, not
            there where that cannot be shown: `what` is then the file it is in, where the agent names one. While the ask
            is open a client takes notes on the lines of that text, counted from 1. They wait with the client and go
            as the answer's `words`, with a yes as with a no, before what else goes there.
            A conversation that goes on in its Terminal (`follows`) asks there, too. Answered there, a card ends
            `answered` by "Terminal", with the `choice` or `answers` where the agent tells them. Codex's and
            Antigravity's cards are answered at their own server, which takes the first answer from wherever it comes;
            a Codex sub-agent's only in its Terminal, but in a chat of Codex's own (0.23) in the chat while it shows.
            What a sub-agent asks says so in the first line of `why`, "For a sub-agent: Test investigator", and has `in`,
            the step it works on, while that is known (0.38). Such a card stays open when the turn is stopped, as the
            sub-agent works on, and is answered as any other. It is `gone` once the agent takes the question back or the
            sub-agent is stopped; Codex's and Antigravity's also as the sub-agent ends.
            Claude Code's are answered with the keys a person would
            press there, each only while the screen still asks the same: each Status report, a new question on the
            screen, or a plan written anew is a new ask, and what stands there next may not be readable. The `action`
            {"id":"terminal","name":"Show Terminal"} shows that Terminal; a card without choices is answered only
            there, its title what is asked and `why` the answers ("Tea · Coffee").
            Of Claude Code in a Terminal:
            - An approval has all that leave is asked for, where Moonship's mod is in it (0.52), however little of it the
              Terminal has room for: the whole command, the whole change as a `diff`, all that another tool is given,
              its `step`, and of a sub-agent's `in`. `why` has what the dialog says beside that, or Claude Code's own
              reason where it says nothing. The answers are the dialog's, given there by their keys as ever, each only
              while that very dialog stands there: the next that looks the same is another ask. One that the screen has
              no room for is given there. What the mod told is taken only where the screen shows the same, or the Status
              names it.
            - Without the mod, or with one of before 0.52, an approval is its dialog as the screen shows it (`code`, for
              a command the command alone, with what else the dialog says in `why`), with the answers it has there
              (their ids its numbers; "Allow", "Don’t Allow", and those that allow more whole as `standing`). It is
              never what Claude Code wrote down: that may be another command, one that still runs while a sub-agent asks
              for its own. Until the dialog is on the screen, and where the screen or the dialog itself does not show
              all of what is asked, the card has the words of the Status in `what`, and no answers. `"drawn":true`: the
              line breaks of `code` are the screen's, and no sign says that they belong to it; a command that Claude
              Code wrote down with the same signs has its own. A change to a file is a `diff` too, with the file in
              `what`, where the rows of its dialog tell the number and the sign of each line; where they leave anything
              open, they stand in `code` as they are. Words with an answer are a message of their own, sent once the
              prompt is back.
            - Claude Code's own questions stand on one `choose` card, all of them at once and whole, as in a chat of its
              own, where Moonship's mod is in it (0.52): `asked-` and the id of the call is the card's id, and what
              Claude Code wrote down of it later is the same card. They stand in the Terminal, too. The first answer
              counts: one from the chat takes the dialog there away, and one given there closes the card with everything
              that was chosen and written. An Esc there, or a stop, and the card is `gone`. Whoever is too late reads
              "Terminal answered it already.", and where Claude Code hears nothing "Claude Code did not take the answer.",
              with the card still open.
            - Without the mod, or with one of before 0.52, they (0.19.1) are a `choose` card each, one after another as
              the dialog shows them: `number` of `count` ("2 of 3"), one question `q1`, `own` always. The ids of its choices
              ("choice-2") are no words one would write: a "2" is an answer of one's own. No answer passes it over, so
              a client sends none unless its person does; with no other to go on to, `"skip":"stop"` says that this stops the
              agent. An answer that can't go ("There is an unsent answer in the Terminal.") is the request's error, and
              the card, still open, has the `action` from then on. Once all were answered from a chat they go by
              themselves; else an `allow` card shows them first: "Send these answers?", each a line of `why`.
            - A plan has the dialog's answers, and "Keep Planning", which takes as `words` what to change. They go by
              Moonship's mod where that is there (0.52), with no key pressed; words that somebody typed at the dialog
              are never taken away with it: then it is refused with "There is an unsent answer in the Terminal."
            What was answered in the Terminal is known once its dialog is over: the card's `answer` gets its `answers`
            then. Questions answered before anyone followed come as such cards, too.
            A Helper asks one thing at a time, in words of its own: a `choose` card with one question `q1`, `own` and no
            choices, and `"skip":"stop"`: an answer with nothing in it ends the turn that asked. Its opener may answer
            it first; the card's `by` is that Terminal then.
            The question whether a folder is trusted has, since 0.50 and where it is asked before a start, `folder`,
            the `address` it was cloned from, and where the person has the project on another computer too,
            `"private":[{"path":".env","size":812}]`, the files with a key in them that stayed there, with `from`, that
            computer's name, and `root`, the project's folder there. A client that reaches that computer offers a tick
            for each, all off, with that folder beside it, and says the ticked ones in the answer's `copy`.
            `"notes":true` (0.51) on questions: their agent takes words beside a choice, which stays chosen, and files, as
            Claude Code and Codex do in a chat of their own. A client offers a field for them with each question, for a
            word of explanation and for what is to be looked at, and sends them with the answer (below); alone they are
            one, too. The answered card has both by the ids of the questions: `notes`, the very words that were sent, and
            `files`, as a message has them. {"do":"picture"} with the card's `id` gives its pictures, `n` counted through
            all its files in the order of the questions.
            What an MCP server that the agent works with asks (0.51): `"of":"form"` or `"of":"link"`, with `server`, its
            name, and `title`, its words. A form has `"fields":[{"id","name","about"?,"type","needed"?:true,"value"?,"min"?,
            "max"?,"least"?,"most"?,"choices"?:[{"id","name"}]}]` in its order; none at all is a yes or a no. `type` is
            `text`, `email`, `address` (any address with its scheme), `number`, `whole`, `yes`, `one` or `many` of its
            `choices`, `date` ("2027-01-04") or `time`, a day with a time and its zone ("2027-01-04T09:30:00+03:00"); one
            that a client does not know is `text`. `min` and `max` bound a number, `least` and `most` count the letters of a
            text or the choices of `many`, `value` is what the server put in. It is answered by `form` (below), and stays
            with its `answer`'s `form`. A link has `url`, of the web, to be read whole and opened by the person in their own
            browser, never by itself, and is answered `"choice":"done"` then: done is that it was opened. A note follows
            once the server says that all is done there. `"choice":"decline"` is the no of both. `choices` and `what` are
            for clients that know neither: a yes, a no, and what to do. What a chat could not show whole (a form in a
            form, a field that has to be given and is not there, an address of another kind) the program declines, with a
            note. In a conversation that goes on in its Terminal the card has the `action` `terminal` too.
            Claude Code there tells it through a hook of Moonship's mod (0.53): the card stands in the chat while a client is
            there, and is `gone` once none is, or once the turn was stopped: the Terminal asks from then on. What a chat could
            not show whole the Terminal asks at once.
    ask     {"of":"secret","title":"npm token","fields":[{"id":"NPM_TOKEN","name":"npm token","secret"?:true,"needed"?:true}],
             "why"?,"url"?,"until":MS,"what":"Update Moonship on this device to give it here.",
             "answer"?:{"by","secret":["NPM_TOKEN"]|"choice":"decline"}, "state":"open|answered|gone"}
            (0.52) A key, a password or a token the agent needs (`moonship secret ask`). A field that is `secret` is masked,
            with an eye; one that is not `needed` may stay empty and says so. A field takes keys only once the person
            pressed it, as the card can come while they write. `url` is where it is found: a client shows its site's name,
            what stands behind the last `@` of its address, and opens it only at a press. `what` is for a client that
            knows no such card. It stands in the state's `asks` behind what else is asked, until `until` or, where no
            command waits for it any more, the end of its turn: `gone` then. What stays are the names of what was given.
            The value is in no item, no line of the state and no record; a client keeps it in memory alone while it is
            typed, out of drafts, the clipboard, search and what it tells of itself, and lets go of it as it is sent.
            **Signing in** (0.57): what the person does for the agent's own sign-in stands on a card, too, with `"signs":
            "claude|codex"`, `url`, `until` and Cancel (`decline`). It is no item of the past: it goes once it is through.
            It holds up nothing: `phase` stays as it was, and what an older client sends as the words of its Cancel is a
            message.
            Claude Code: `"of":"secret"` with the one field `CODE`, for the code that its page shows. It goes to the agent's
            program and is kept nowhere. One that it does not take comes back as a new card whose `why` has its words.
            Codex: `"of":"link"` with `types`, the code to type on the page; it says itself that it is through, so no Done
            is needed. Where the person sits at the chat's own computer (`"here":true` in the press) its page leads back by
            itself: the card is `"of":"allow"` with Cancel alone, and the page in the state's `signs`. The window in which Sign
            In was pressed opens the page once by itself, with `types` copied; other windows and the phones do both at a
            press.
            Then the message that came to nothing goes by itself. Another account than before waits for a person's Continue
            on the note. Why nobody signed in is the note's `more`, and nothing is tried again by itself.
    plan    {"steps":[{"text","state":"next|doing|done","does"?}]}    one per turn, replaced as it goes; Claude Code's list
            of tasks is told as one (0.48), but for one that was all done as the turn began. `does` (0.49): the words
            for a step while it is under way ("Running the tests"), where the agent has some
    note    {"tone":"plain|warn|bad","text","more"?,"action"?:{"id","name"},"actions"?:[{"id","name"}]}
            More than one thing to do about it: `actions`, at most three, the first of them in `action` too, for
            clients that know only that.
            The last turn failed or was cut off and nothing was said since: the note that says why has the action
            `carry-on`, "Continue" (0.49), which sends the agent a message to go on where it left off; where the
            conversation is too long to be sent again, `compact`. Where the turn failed before anything but thoughts came of
            a person's message, `carry-on` sends that itself once more (0.56.2), and the first goes from the chat with its
            turn and what that says, as with `instead`; in a chat that `follows` a Terminal both stay. A turn cut off
            with no word of why gets a note `"of":"cut-off"` that has it. Both are taken away again as soon as anything is
            said. What cut it off is said where it is known (0.51): "This computer restarted before the turn ended.", "Its
            Terminal was closed before the turn ended."
            One whose agent was at work as every program on its computer ended gets that note too where the agent's own
            record tells the turn as done, or as stopped (0.61): "This computer restarted while it worked.", "It was cut
            off while it worked." The list of the desktop offers to go on with it, and presses that `carry-on`.
            `"of":"lost"` (0.51), `warn`: Claude Code's program ended, and with it what it had at work in the background:
            "What Claude Code had at work in the background ended with it: Survey the parser, npm run dev.", with
            `"lost":[STEP,…]`, those steps, which are `stopped` now. Where a turn was cut off with them this one says that
            first, and there is no `cut-off`. It has `carry-on` however that turn ended, whose message names them too. In a
            conversation that goes on in its Terminal it comes once Claude Code opens that again (id `lost-STEP`), which
            tells its agent of them then.
            **Why a turn failed** (0.51): its note has
            `"failure":{"kind":"signin|limit|credit|busy|network|model|long|refused|server|access|files|old|other","status"?:529,
            "until"?:MS,"name"?:"5-hour limit"}`. `text` is one plain sentence, `more` the agent's own words where they say
            more, without keys, passwords and what an address was asked with. `signin`: not signed in, or no longer. `limit`: its
            plan is used up until `until`, as `usedUp` and `limit` tell; the only one whose `tone` is `warn`. `credit`: only
            money helps. `busy`: its service takes no more just now. `network`: nothing answered, or the answer broke off.
            `model`: it is not there, or not for this account. `long`: more than one request may hold. `refused`: the service or
            the model turned this request down. `access`: this account or its key may not do that. `files`: this computer keeps
            something shut. `old` (0.53): the agent does not know what a chat starts it with, and is to be updated. `actions` are what helps, the most useful first: `carry-on` and `compact` as above, and `go-on`,
            the same as `{"do":"go-on","at":"reset"}` (in `action` as `continue-at-reset`), are the program's; a client does the
            others itself: `sign-in` (0.57: for the agents that do not sign in from their chat; Claude Code and Codex have
            `sign-in-here`, which is the program's), `other-account` (Continue with Another Agent…, the other profiles of the same agent first),
            `other-model` (opens this chat's list of models), `update-agent` (0.53; the agent's own update) and `terminal` (Show
            Terminal). One of before 0.51 that sends such a
            press is answered with what to do instead. A client that did one of those goes on by the same note: `carry-on` is
            taken for as long as a failure has any of its `actions`, also where it is none of them. All of them are taken away
            as soon as anything is said, and `failure` stays. That a plan is used up is never read from an agent's prose. Since 0.54 a
            turn that failed in Claude Code's own Terminal has it too, from the record, and one its plan stopped is `"by":"plan"`
            there as well.
            `"of":"cold"` (0.49): Claude's conversation holds 200,000 tokens or more and was quiet for an hour, so that
            nothing of it is kept at hand: the action `compact`, "Compact First". Taken away as the others. None from
            0.53 on: `cold` in the state, where the message is sent.
            `"of":"model"` (0.53), plain: another model, or the same at another effort, answers from here than the answer
            before, whoever chose it: "Haiku 5.5 answers from here.", "Opus 5.6 goes on at high effort.", with
            `"model":{"from","to"}` or `"effort":{"from","to"}`, both where both changed, in the names the options have. It
            stands right before the first answer of that one. Never of a sub-agent.
            `"of":"hook"` (0.53), `warn`: a hook of the person's blocked their message, or stopped the agent: "A hook blocked
            this message: Name the ticket.", "A hook stopped it: The tests fail.", the hook's own words in it. Longer than
            200 letters, they are in `more` and the `text` has their first line. A note `"of":"why"` that is `"by":"hook"` has
            `more`, too: what the hook said as it sent the agent back to work. In a chat of Moonship's own that stands
            within the turn, as a plain note `"of":"hook"`: "A hook sent it back to work: The tests fail."
            `"of":"tries"` (0.53), plain, in the turn: "Claude answered again after 3 tries.", with `"tries":3`. One try
            alone is not told.
            `"of":"unchecked"` (0.53), `warn`, after an answer that stands as it was given: automatic mode could not check some
            of what the agent was to do, "Some actions did not run: Claude Code could not check whether they are allowed." The
            turn is `done`.
            `"of":"torn"` (0.52): a part of the agent's record that belongs here is no whole one, as where its disk was full:
            something is missing in this place, however much.
            `"id":"no-profile"` (0.62): the profile its agent is had through was removed, or cannot be read. The
            conversation is there to be read and its agent is not begun, in no other account either: "Its profile claude@work
            was removed. Nothing is sent until it is there again, or until you continue with another agent.", a `failure`
            `access` with `other-account`. What is written waits, `held` "They wait until its profile claude@work is there
            again.". While a client is there the program looks for it every two seconds. Once it is there again it begins
            anew with what that gives it, so a client's line ends there, and what waited goes at `go`.
            `"of":"no-folder"` (0.53, with that as its id): the conversation's `folder` is not there any more. Its action
            `look-again` looks at once. A client that can choose one sends `{"key","do":"act","id":"no-folder",
            "action":"folder","folder":PATH}`: the conversation goes on there, after the question of trust where that folder
            has none, and with nothing to undo; not where the chat `follows`. `"of":"other-branch"` (0.53, with that
            as its id): in a repository's own folder another `branch` is checked out than the one the last turn worked on,
            `before`, which is there still, in no other folder, and has something of its own. Its action `branch-back` has
            Git switch back, with what is not committed, or says why not. The window says that over its field and not in
            this place. Both are looked for while a client is there and nothing runs, stand as long as they are so, and are
            `gone` as a turn begins.
            `"of":"compact"` (0.29): the conversation was compacted here, `before` and `after` the tokens it
            held where the agent tells them (Claude Code). While it compacts, the state's `phase`
            is `compacting`.
            `"of":"new"` (0.51): another conversation with the agent begins under it in the same chat, and what stands
            above it is not in the agent's mind any more. `"of":"other"`: one that was there before goes on under it, as
            a person who chose it in the Terminal. The chat is called what the one under the last of them is. A client
            draws a break there, "New conversation" or "Another conversation", none with nothing said over it and one for
            several with nothing said between; its `text` is for older ones. What follows has the view to itself: the
            break stands at its top as long as that does not fill it, and what was said before is there on scrolling up.
            `"of":"why"` (0.48), with no `turn`, before a turn the agent began by itself: what it went on for ("“Run the
            tests” ended.", "“Look at the parser” sent a message.", "A hook asked it to go on."); since 0.51 with the
            `step` whose work came back, `"by":"hook"` where a hook of the person's held its answer back, and in chats
            of an agent's own too. How that work ended, how long it took and what came of it stand on its step. A client
            that knows `joins` draws no line for such a note where the turn after it has that. `"of":"recap"` (0.48):
            what the agent said the conversation stands at, as the person came back to it, in its own words behind
            "Recap: ". Claude Code's own words to the person, on a limit for one, are plain or warning notes in the turn
            they came in (0.48).
            `"of":"from"` (0.52; since 0.29 its id begins with `from-`): what stands above it was said in the conversation
            this one is a copy of, and it goes on by itself under it. `"as":"fork|own|side|continue"` is how, `chat`,
            `session`? and `agent` which one that is, `name`? what it is called and `branch`? where this one works in a
            folder of its own. A client leads there, and asks `kin` where that one is now.
            `"of":"agent"` (0.54): under it another agent goes on, `from` and `to` each `{"agent","name","profile"?}`: "Another
            agent goes on in the same chat" below.
            `"of":"message"` (0.54), plain: a message of another session of Claude Code's that was held back or not taken in
            time, from whom and why: "A message from Review is held back and was not delivered: it runs with other
            permissions." One line, which changes as that is settled.
            `"of":"asleep|waking|asks"`, id `asleep`: how an agent stands that was put to sleep (above).
            `"of":"pull"` (0.51): what came of a pull request ("The pull requests of a conversation" below).
            `"of":"clone"` (0.50), the first of a chat whose folder was cloned for it: "Cloned ada/orbit to
            ~/Developer/orbit", with `"clone":{"address","folder"}`. `"of":"copied"` (0.50): "Copied .env from This Mac".
            `"of":"made|added|place|branch"` (0.50), before all else in a chat that was begun in something new, with the
            parts under that name for an app that draws it itself: "Made ~/Developer/orbit, with Git",
            `"made":{"folder","git"}`; "Added ~/work/orbit to your projects", `"added":{"folder"}`; "In ~, without a
            project", `"place":{"folder"}`; "Made ms/login from main, in a folder of its own",
            `"branch":{"name","folder","from"}`, with `pull`, a number, in place of `from` where it began from a pull
            request, and with neither where several repositories began from different ones. In a project that was there
            already only a new branch says so.
            Before such a chat's agent starts there may be `not-copied`, a line for each, ".env was not copied: this
            repository would commit it.", with the actions `copy-again` ("Try Again") and `copy-without` ("Go On Without
            It", of several "Go On Without Them"), and `not-started`, why it got no place or its agent did not start,
            with `start-again` ("Try Again") and, where it was to have a branch, `start-here` ("Start in the Project
            Folder"). Nothing goes before one of them was pressed.
            `"of":"again"` (0.29), id `again-ITEM`: Codex left the answer it was giving for a message read into
            its turn and gave it anew; the words it left (ITEM the first of them) are `gone`, as they are not in
            its conversation: "Codex began its answer again after the message you sent."
            An approval's card shows everything it allows: a command, a file's change as a diff (a new file all its lines), any
            other tool's whole input as readable JSON, an MCP tool as "server › tool", what a command may do beside itself
            in `why` ("Runs outside the sandbox."), and in `partial` why less is shown where it must be. Of Claude Code `why`
            ends with the reason it asks for (0.42.1), in its own words ("Dangerous rm operation on critical path: /usr"), or
            that a hook or one of its ask rules wants it asked. Before that it names the place the command needs, where
            that has it ask, and, in a chat that may do everything, says that it is asked all the same (0.49).
            An "always" answer
            names every rule and folder it adds in a button's plain, short words ("Always allow npm test and rm in
            this chat"), the rules whole in the choice's `about`; more than three are not offered as one.
    turn    {"began","ms"?,"end"?:"done|stopped|failed|unknown","files"?,"add"?,"del"?,"named"?,"access"?,"ran"?,"pulls"?,
             "steps"?,"failed"?,"keeps"?:["i31","i40"],"parts"?:[{"from"?,"ms"?,"steps","failed"?}]}
            comes first in its turn. `unknown`: the agent was lost unseen; no time is shown then.
            Once it ended it says what a client needs to fold it, however much of it that client holds (0.51), and once
            more where something of it is another later; while it runs it says none of this. `steps` are its own, without
            those in a sub-agent, and `failed` how many of them are still wrong: none that was `mended`, none after which
            another of the same kind went well, none that was stopped, refused or at work as the turn ended. `keeps` are
            the `text` items that stay in sight once it is folded, in their order: its last words; the answer before
            them, where the last are only a short note after it ("The watch is on."); the answer right before a message
            that was sent into it, and the first words after one that say more than what comes next; and what an answered
            question was asked after; and the pages of MCP servers' tools (0.53). A client that finds `keeps` follows it and works nothing out itself. `parts`, where
            a message was sent into it, read, and something followed: the first is what was before, and each other has in
            `from` the message it follows, with its own time (from that message on, to the next or to the end) and its own
            counts. The line on top says the whole turn; under such a message a client folds by itself what follows it:
            "Continued for 2 m · 14 steps". Two messages right behind each other part it once, under the last.
            `"joins":TURN` (0.51) on a turn the agent began by itself, because work came back that one above had left going
            in the background, or a hook of the person's held its answer back: the first of those it belongs together with.
            To the person they are one: it was at it all the while. A message of theirs ends it, and so does a turn that
            was stopped or failed; what comes back later stands by itself, and what comes back after that joins it. The
            first of them says what all come to, `"whole":{"turns":3,"ms","steps","failed"?,"parts"?}`: from its
            beginning to the true end of the last, waiting and all, with what one of them that runs has not added yet;
            its own `ms`, `steps` and `parts` stay its own. `keeps` of each are then the words that stay of all: its last
            ones no more, once the agent went on and said more, but for an answer, which stays. A client draws one fold
            for them, by `whole`, with what set each going inside.
            `"waits":{"agents":4,"commands"?:1,"since":MS}` (0.51) on the first of them, while the last is done, nobody wrote
            since, and work goes on that will have the agent go on: its sub-agents, and tests or checks it runs in the
            background, never a server, also behind a build in one line, nor a test or a check that looks anew at every
            change of the files. The turn is not over for the person then: its head goes on counting from its
            `began`, and one line at its end says "Waiting for 4 sub-agents". It goes as the next turn begins, or five
            seconds after the last of the work ended where the agent did not go on; `whole` says how long all took then.
            What the state tells of the same ("Waiting for 4 agents", in `now`) is not said twice.
            A turn with no message before it is one the agent began by itself (Claude Code once work in the background
            is back; an agent over ACP once a sub-agent is): stopped, joined and waited for like any other.
            `"by":"plan"` (0.29) on one `failed`: its agent's plan ran out, which the chat shows as "Plan ran out" in the
            warning colour and never as a failure; a reader of before passes the field by and sees it failed.
            `"stopper":{"as":"agent","terminal"?:7,"name"?}` (0.54) on one `stopped`: a program in a Terminal stopped it, that
            Terminal or by that name: "Stopped by Terminal 7". Nothing is told where a person did.
            `"by":"message"` (0.29) on one `stopped`: a message sent into it cut it short, which Claude Code takes up
            as a turn of its own. That message then has no `turn` any more and stands before the turn it begins, as
            one sent while nothing ran, its files kept before it went; a note `"of":"cut"` in the turn it cut says
            "Cut short by the message you sent." under what that turn said. Where the turn had ended by itself as
            the message came, it is `done` and has neither. A message of 0.51 cuts nothing off: only an agent that does
            so by itself is told of so.
            A Codex turn stopped in an answer whose words Codex kept none of has a note `kept-TURN`, `"of":"cut"`,
            plain, under them: "Codex kept none of this answer, and will not know these words." Codex's words of a plan
            used up are a plain note with no `turn`, drawn in sight after the turn they end (0.29).
            `"checkpoint":{"before","head"?,"after"?,"then"?,"base"?,"branch"?}` (0.29): the files of the chat's folder as Git
            trees, kept in the repository's own object store under `refs/moonship/checkpoints/CHAT` (never a branch,
            the person's index, HEAD or stash; never pushed), when the turn began (`before`, with the commit `head`
            then) and ended (`after`, `then`, and since 0.53 `branch`, the one that is checked out then). `base` is `before` with what commits older than the turn brought in
            (a pull, a merge) and, in a folder of a larger repository, what changed outside the folder, laid over:
            the turn's own changes are those between `base` (else `before`) and `after`, `files`, `add` and `del`
            their counts, a file that was moved being one of them (0.51), with the lines that changed on its way.
            `"named":[{"path","add"?,"del"?,"how"?:"new|gone|moved","was"?}]` (0.51) beside those: the files by their way
            in the chat's folder, at most 12, those with the most lines first; `files` says how many there are in all.
            Without `how` a file was there and still is; `was` says where one that was `moved` stood; what is no text has
            no lines. Files of a turn that a version before kept have no names. Files Git ignores are not kept, nor a file over 10 MB, one that cannot be read or one
            that is no regular file or link (a pipe, a socket, a device: never opened): each is left out of the
            tree, and its commit's record names it (`named PATH`, a backslash before a backslash, line break or
            carriage return in it; `unnamed` past 20 000 names), nor the files of a repository of its own inside
            (named as its folder, `named vendor/lib/`; nothing under it, nor under a submodule's link, is written or
            removed by taking files back), nor any new file where there are more than
            20 000 of them or more than 200 MB in all (then `"unkept":true`, and a note `unkept-TURN` after the
            first turn it happens to); files are kept and written back byte for byte, no filter, line end change,
            hook or signature check of the repository's running, and no blob is taken from the index where a
            filter other than Git LFS's is set up. A checkpoint that could not be made, or whose tree holds fewer
            files than the folder's listing, is said once on its turn, in a note `unrecorded-TURN` (with `turn`)
            with the reason. A chain keeps at most
            200 checkpoints and none older than 30 days, and goes with the conversation or its workspace. No Git
            repository: no `checkpoint`; nor where the repository's work tree is the home folder or `/`, in a
            partial clone, past about a million files, or where the program cannot use its folder for temporary
            files, where a note `checkpoints-off` says so once. A
            message waits at most 5 seconds for the files to be kept before it goes (after two such waits, none for
            five minutes). A turn whose message went before they were, or that began with no message from here, has
            its files kept as it begins; they are its `before` only where they are the tree of the last checkpoint
            done before it was seen to begin, and no file of them changed in any way since that one began (the
            program keeps one at its start, at each turn's end and after files are taken back). Else, and in a
            folder resting from slow checkpoints, it has no `before`, and its note `unrecorded-TURN` says why ("its
            files were not yet kept when it began." or "its files were not kept when it began, and some had changed
            since they last were."), also in its `why` (0.29), which a client's question before going back says. A
            turn typed in the Terminal form comes in whole once the chat is back, with no `before` and a note that
            says so ("it was typed in the Terminal, where its files are not kept as a turn begins."); the files are
            kept then for the turns after it. Where the folder is in no Git repository, and its project has none
            either, the hello has `"git":false`.
            In a project with several repositories (docs/projects.md) the files are kept in each of them, four at a
            time, and every telling has all: `files`, `add`, `del`, `named` and the members of `checkpoint` are the first
            one's, that of the conversation's folder (above them all, the project's first), beside its `id`, `name`
            and `folder`; the rest are in
            `"others":[{"id","name","folder","before"?,"head"?,"after"?,"then"?,"base"?,"unkept"?,"why"?,"files"?,"add"?,"del"?,"named"?}]`,
            in the project's order. A client adds them up; one that does not know `others` shows the first. Where one
            file changed there, `file` in the same place names it by its way in the repository (0.49). A turn has
            the repositories the project had as it began. One whose files could not be kept has its reason in `why`,
            which stands behind its name ("in server: it is in a partial clone, …"), and the turn goes on: the notes
            `unrecorded-TURN-ID`, `unkept-TURN-ID` and `checkpoints-off-ID` name it, ID being the repository's; the
            first has those without, and so do all where one reason holds for each. A repository inside another is
            left alone by that one's checkpoints, and has its own. Other agents work in
            the repositories beside the conversation's own too: where files of one changed while a turn ran and
            another agent of this computer's Moonship worked in it, or in a project that has it, nobody can tell whose
            change is whose. It then has no `before`, `head`, `base` or counts, and `why`: "another agent worked in it
            at the same time." An agent that the conversation's own opened is none of those. In its own
            repository all that changed is the turn's, as in a project with one.
            The turns of a conversation that goes on in its Terminal have a `checkpoint` too (0.38), `files`, `add` and
            `del` with it, also those that ran while nobody read it: "The files of agents in Terminals" below. What
            has no `before` says so in `why` alone, with no note.
            `"access":"ask|edits|auto|full"` (0.39): the widest access the turn ran with, as the choices of "mode" name it.
            In a Terminal the records of Claude Code and Codex alone tell it.
            `"record"` (0.51), of Claude Code in a Terminal: the row of its transcript the turn begins with, where the
            turn was told before that and its id says something else.
            `"ran"` (0.39), once it ended: which tests, checks and other commands ran in it and how they ended, the
            pictures and recordings it left and what the person allowed: "What ran in a turn" below.
            `"pulls":[{"url","repo","number"}]` (0.51): the pull requests that came to the conversation with it, twelve
            at most, which a client shows under it once it ended: "The pull requests of a conversation" below.
            `"made":{"folder","name"}` (0.50), once it ended, of a conversation without a project: the folder its agent
            made in it, which could be its project as it is. A client has "foto-adlari Turn into Project…" there, where
            a turn in a project has its changed files. Of several it is the last one made. It is `null` again once the
            conversation has a project.
            A turn from before the conversation went on in another folder (0.50) has `checkpoint`
            `{"why":"its files were in ~ then."}` and neither `files`, `add` nor `del`: going back to it takes back
            words alone, and a client says that with this `why`, as wherever a turn's files are not kept.

### What a chat begins with

What an agent does unasked is kept in its profile's `arguments` and nowhere else, in the words of its own program
(`profiles/access.rs`, 0.54), so its Terminals begin with it and an earlier Moonship reads it too. A chat passes none
of those words to its agent. It begins in the mode they stand for, and its option "mode" says so before the agent runs:

| | ask | edits | auto | full |
|---|---|---|---|---|
| Claude Code | `--permission-mode default` | `… acceptEdits` | `… auto` | `--dangerously-skip-permissions` |
| Codex | `-a on-request -s read-only` | `-a on-request -s workspace-write` | `--approve-for-me` | `--dangerously-bypass-approvals-and-sandbox` |
| Antigravity | nothing said | `--mode accept-edits` | `--mode auto` | `--dangerously-skip-permissions` |

Claude Code takes `--dangerously-skip-permissions` over every `--permission-mode`, so a chat that was started with it
came back to it at each start of its program, whatever had been chosen. It is started with
`--allow-dangerously-skip-permissions` and its mode instead. A mode chosen in a chat is that chat's, also at the next
start of its program. After a restart of the computer it is kept only where it lets the agent do less than its profile.
A plan that was agreed to goes back to the mode before it, and in a chat that began in the plan's to its profile's:
Claude Code itself goes back to asking. A new conversation in the same Codex chat goes on with the access in force.
Codex and Antigravity are told a mode where the chat is their own; a conversation a Terminal shows keeps what it was
started with. Where the profile of a Claude Code says none, the person's own settings of it do (`permissions.defaultMode`,
0.55), those of a project only where they let it do less.

Opening a chat starts no agent, and taking one up from a Terminal or finding an old conversation again does not: the next
message does, with what is chosen by then. What there is to choose is told before that (0.55). What the agent said last of
its models, how hard each can think and what it may do is kept for each account
(`<state>/chats/offers/AGENT-ACCOUNT.json`: what it offers, and nothing of a conversation), and is the state's `options` at
once. Where nothing is kept, or it is older than an hour, Claude Code and Pi are asked as soon as a client looks: by a
process of their own that has no conversation, writes none down and starts no MCP server, for ten seconds at most. Until
it answers the option "model" is `locked` with a `why`, "Asking Claude Code for its models…", or, where it says nothing,
"Claude Code tells its models once it runs: send a message." What the agent says as it begins holds over all of this.

### Going on in another folder

A conversation that began without a project goes on in one once it has become that (0.50; docs/projects.md, ADR-0048).
One that is in a project goes on in another one in the same way (0.53), where `projects list` has `"turns":2`: its look has
`"in":"notes"` then, the name of the project it is in, whose own folders are not among `own`. "It works there already."
where it is to go to the very row it has.
A client asks the computer, not the chat, with two words of the Projects request:

    turn-look TERMINAL        what the page needs, and why not now: {"version":1,"can":true,"waits":"","kind":"talk|shell",
                              "agent":"Claude Code","now":FOLDER,"own":[{"folder","how":"works|made","git":true,"goes"}],
                              "project":{"id","name","work"?}?,"loose":["a.py"],"ends":["npm run dev"],
                              "goes":"stays|whole|summary","prompt":"","unseen":true?}
    turn TERMINAL KEY JSON    {"to":"own","folder"}, {"to":"new","folder","title"}, {"to":"project","id","work"?} or
                              {"to":"branch","id"}, each with "knowing":["unseen"]? → {"version":1,"state":"there|trust",
                              "terminal":7,"id":ROW,"with":[8],"warning"?}; the same KEY again hears the same and does
                              nothing twice
    turn-undo TERMINAL        {"version":1}, or why not

`own` are the folders it has of its own, the one to choose first the first: the one its agent works in, as the agent's
own program tells it, and those that it made, the last one first. A folder counts as made where it is the topmost one
that was, has no dot before its name, lies right in the home folder or beside the projects, and is younger than the
conversation; where the disk keeps no time of birth, a step has to say it. `project` is what the first of them is of
already. `goes` says how the conversation goes on there: `stays`, where its agent works in that folder and is not touched;
`whole`; or `summary`, with words that Moonship writes and that name both folders. `ends` are the commands that end with
the agent's program, `loose` the files that stay, and `prompt` what stands unsent in the program of its Terminal, which
keeps it where it is. A `made` of a turn that is not among `own` is gone, or another folder stands in its place.

`unseen` stands there where that program would end and nobody can see whether something stands unsent at its prompt, as
while a list lies over it. A page says so beside `ends` where the agent does not stay, in the words of `sleep` ("Moonship
cannot see whether something is typed there and not sent."), and its `turn` has `knowing` then. Without that, and for
`turn-undo`, which has no page, the computer refuses once with that sentence and "If nothing is, press once more.", and
nothing is made or ended. The same word asked again goes on, unless something was typed in that Terminal since.

The chat's own program carries it through, whether or not the client that asked still listens. Nothing changes until all
of it is done. With a no, or where a step fails, the conversation is where it was: whoever asked hears why, and where the
person was asked first, or nobody listens any more, a note says it ("foto-adlari is not trusted. Nothing was changed."):

1. Where nobody said yes to the folder, the card of trust stands in the conversation, with `folder`, and `"made":true`
   where its agent made it: the answer is `trust`, and the rest goes on by itself after the yes. The yes sends none of
   what waits. One Moonship just made is not asked about.
2. The agent begins there, to see that it takes the conversation up, and is told nothing yet. Claude Code begins as a
   copy of the whole of it (`--resume ID --fork-session --session-id NEW`), Pi as well (`--fork FILE`), Codex has the
   folder with its next turn (`cwd`), and every other one gets the summary with the person's next message.
3. The computer's list has it in the project: no window or phone sees it in two places, or in none.
4. The program begins anew in that folder, in its Terminal, under the same chat id. A client's connection ends there and
   it comes back with `since`, as after an update.

Meanwhile a `send` is kept as one for the folder it leaves, and whatever would reach the agent says "It goes to another
folder now: a moment." What waited already has `for` from then on.

`moved` stands in the state until something goes to the agent: then it stays there, and `turn-undo` says "It has gone on
there since, so it cannot be taken back." Which came first is settled here, where both arrive. One that is asked while
the agent still begins there waits for that. Undo gives the conversation the folder, the name its agent has for it and
the turns' files it had, puts those that came `with` it back, and removes what the going made and nobody used: the
project's entry, a new folder with nothing in it but Git's own first commit, a new branch where nothing changed. A new
branch's setup runs with the first message there.

A conversation in its agent's own program (`follows`) goes with it: Claude Code by its own `/cd`, typed at its empty
prompt behind the gate and seen to have worked, in the same process; Codex (`resume ID -C DIR`), Pi and Antigravity as
their program begins again in the same Terminal, once they are at rest as for sleep (ADR-0062). There the agent asks its
own question of trust in its Terminal, so that with `trust` a client shows that. Its follower ends at that moment, and
the next one reads in the new folder. The list tells of it, not a chat: a row without a project has
`"made":[{"terminal","folder","name"}]`, a project's `"moved":[{"terminal","folder","left","from","loose"}]`.

So that it is listed once from then on, by the name its agent has for it now and in the folder it goes on in, a small
file says which it was before: `<state>/chats/moved/CHAT.json`, or `AGENT-ID.json` of one in a Terminal. Nothing that was
said is in it, and it goes with an Undo.

### Going on elsewhere

All of a conversation can go on under another account of the same agent on its computer, as a copy (0.51, ADR-0083).
`can` has "account" where the agent's records can be copied so: Claude Code's, in a chat and in a Terminal, once
something was said. A person asks for it, and nothing starts it by itself:

    {"key","do":"carry","profile":"claude@work","go":true?}

`profile` is the id of any other profile of the same agent on that computer, "claude" for the plain one. The program
copies the agent's record into that account's folder under a new id, with all that lies beside it, and has the Core open
it in a Terminal beside its own: the same folder, workspace and name, the same model, effort and access, and a chat where
this is one. With `go` the copy goes on with "continue" at once: only where the person said so. The answer comes once that
Terminal is there, and to the same key again as long as this program runs:

    {"re":K,"ok":true,"session":UUID,"terminal":8,"profile":"claude@work"}

It is refused, with a sentence and nothing left behind: while a turn runs or something is asked ("It works now: stop it
first."), a turn its plan stopped being over; while another copy is on its way ("It goes on elsewhere already: a
moment."); for the account it is in already; where nothing was said yet or the record is not one that can be copied
("This conversation cannot go on as a whole under another account. Continue with Another Agent goes on from what was
said."); and from inside a Terminal (`moonship inside` below).

Meanwhile STATE has `carry`, afterwards `carried`, also after a restart, until a turn begins here after it. A client opens
the other one with the Projects request `resume claude SESSION`, with `chat` behind it where this is a chat: that leads to
its Terminal where it has one, and opens it anew where that was closed, since a Terminal's number does not last.

- **Nothing of the first one changes.** What runs in its background stays with it: a client names it before it asks.
- **What waited to be sent goes along**, as messages that were not sent, with their files, and waits here no more. The
  field's words stand in both.
- **Its going on at the reset is taken off**, as with "Don't Go On", also where Claude Code would do it by itself in its
  Terminal.
- The copy tells nothing of a plan's stop until a turn of its own: that was the first account's. The note of a failure
  that was that account's, a plan used up or a sign-in, has Continue (`carry-on`) there for what would have helped the
  first one.

### Going on on another computer

A conversation can go on on another computer too, with its code (0.52, ADR-0084). `can` has "computer". A client does not
ask the conversation for it but a Moonship that has the way to both computers: a window its own one, a phone the one it
is connected to. Both are Projects requests, the second a person's alone:

    projects carry-look ORDER      what would go and where to, for the question before
    projects carry KEY ORDER       has it go. KEY is 32 hexadecimal digits of the client's own: the same again is the same

    ORDER  {"from":{"on":"","terminal":7},"to":{"on":"studio","profile":"claude@work"},"private":[".env"]?,"go":true?}

`on` is the name of a computer connected to the one that is asked, and "" that one itself. `profile` is the account it
goes on through there, one of that computer's list; with none it is the one of the same id there, else the plain one.
`private` are the files with a key in them that the person said go along, by the paths `carry-look` gave. `go`:
"continue" is said there at once, where a limit had stopped it and the person said so.

    {"version":1,"agent":"claude","folder":"/…/orbit","size":81234567,"behind":["npm run dev"],
     "code"?:{"name":"orbit","branch":"feature/login","commits":2,"changed":5,"private":[{"path":".env","size":312}]},
     "place"?:{"how":"in|made","name":"orbit","folder":"~/Developer/orbit"},"why"?:SENTENCE}

    behind    what runs in the background here: it stays
    code      none where its folder is in no repository: then the conversation goes alone. `commits` that no server has,
              `changed` files that are not committed: both go along as they are
    private   files with a key in them that Git ignores, or would take into the next commit. They stay unless they are named
    place     `in` the project there that is this repository, or `made` there, in that folder
    why       it cannot go, and why: "Claude Code is not installed there."

`carry` answers `{"version":1}` once the conversation itself says that it is on its way, or with the reason why it is
not. From then on all of it is in the conversation's STATE, which every client has:

    "carry":{"to":"studio","of":"computer","way":KEY,"at":"waits|packs|sends|opens","part":0.4?,"failed":SENTENCE?,"again":true?}

    waits     a turn runs or something is asked: it goes once that is over. A message a person sends has it stay, as do
              Compact, a new conversation and going back
    packs     its record, what waits in it and its code are put together
    sends     they go there: `part` of all of it, from 0 to 1
    opens     all of it is there and is laid out: it cannot be taken back now
    failed    it did not go on, and why. With `again` a client offers Try Again, which is the request below; without,
              whoever carried it is gone, and the client asks its person anew as at the first time

    {"key","do":"carry","stay":true}      it stays here: at any time but `opens`
    {"key","do":"carry","again":true}     try again what failed

An agent that needs another computer asks its person for it, with `moonship chat carry --ask studio --why "this needs a
Mac"` in its Terminal, or as a request of its own, which a program inside may send:

    {"key","do":"carry","ask":"studio","why":"this needs a Mac"?}

Nothing moves by that. STATE has it until the person answers, also after a restart:

    "carry":{"to":"studio","of":"computer","at":"asked","why":"this needs a Mac"}

A client says who asks for what and offers two things: the question as after its own Continue on, for that computer and
with the way to the others, and Not Now, which is `"stay":true`. The name is the agent's: it may be of no computer that
is connected.

Afterwards STATE has `carried` with `of` "computer", `to` as that computer is called, the `session` and `profile` there
and, where not all is as it was here, `said` with a sentence: "main has other work on that computer, so it continues
on main-2." A client opens it with `resume claude SESSION`, asked of the computer `to`, with `chat` behind it where this is a
chat. Its field, and what is said of a message sent here after all, are as after going on under another account.

What goes along and what does not:

- **The conversation is the same one there**, with its sub-agents' records, its plan, its tasks and its pages. Its folder
  is the other one, in every line that tells where it is; what was said is not touched, and the agent is told once, as it
  begins there, which folder it was and what stayed.
- **Its code is as it was**: the branch with its commits, also those no server has, what is staged, changed and new.
  Nothing there is written over. A folder there that has the branch and nothing else takes it; one with other work leaves
  it to a new workspace, whose branch has another name where that name has other commits there.
- **No login goes along, no key** that was not named, no file that Git ignores, and nothing that runs.
- **What waited goes along** as after going on under another account, without its files.

Whoever carries it speaks with the conversation by these, which are no client's: `{"do":"carry","look":true}` →
`{"look":{…}}`; `{"do":"carry","to","way","has":[COMMIT],"private","go"}` →
`{"parts":{"told","talk","code"},"at":MS,"session"}` once it is packed; `{"way","read":PART,"from":BYTE}` →
`{"data":BASE64}`; `{"way","opens":true}`; `{"way","went":{…}}`, which names that session as `of`;
`{"way","failed":SENTENCE}`, which is answered as its person says. And with the other computer by `carry-fits`,
`carry-part`, `carry-open` and `carry-over`. Another conversation that begins in its place, as by `/clear` in its
Terminal, goes nowhere: then it stays.

### Another agent goes on in the same chat

Another agent of its computer can go on in a chat (0.54), with all that was said there: `can` has "agent". Another account
of the same agent goes the way above, where the agent's records can be copied. A person asks for it, never a program in a
Terminal:

    {"key","do":"agent","to":"codex","model"?,"effort"?,"mode"?,"ends"?:true}   → {"re","ok":true,"agent":"codex","name":"Codex"}

`to` is an agent or one of its profiles (`codex@work`); `model`, `effort` and `mode` hold from its first answer on, else its
profile's do. It is refused in a sentence while a turn runs or something is asked, for the one that is there already, and
where that agent is not installed or not signed in to a chat. What the agent there has at work in the background would end
with it: the answer names that first, `{"re","error":"This would end: npm run dev.","ends":["npm run dev"]}`, a client asks its
person, and the same request with `"ends":true` goes ahead.

The chat is the same one after it: the same Terminal and id, title, draft and messages that wait. Its program begins anew
with the environment of the other profile, so a client's line ends there and the next `hello` has another `epoch`, `agent`
and `name`. What was said stands above a note `"of":"agent"`, "Codex goes on from here.", and goes along with the first message
to the new one, as `--as continue` gives it; nothing is sent before that. Each agent keeps the conversation it has: `had`
names it, and one that comes back takes its own up again and is told what was said while it was away, and no more.

The note has the action `undo-agent`, "Undo", until something is sent to the new one: it takes the change back, and the note
goes. No message above it can be gone back to or edited, as the agent there now never had it.

A conversation that goes on in its agent's Terminal (`follows`) becomes a chat of the other agent: that is opened in the place
of the Terminal, in the same tab, with all that was said, and the Terminal is closed once the chat is there; the answer has
its number, `"terminal":12`, and the old conversation stays to be resumed. A client says so before it asks. What waits to be
sent there is to be sent or taken out first. With `"error"` nothing was changed.

### Films and sounds

A film or a sound is told beside the pictures (0.54): `media` on an answer that names it, on a message that went with it, and
in a turn's `ran` for what its steps recorded and its answer does not name. At most 20 of each:

    {"n":0,"file":"/work/orbit/out/demo.mp4","name":"demo.mp4","type":"video/mp4","play":"film|sound","bytes":18234567,
     "ms"?:42000,"w"?:1280,"h"?:720,"as"?:"out/demo.mp4"}

`play` says which it is, `as` how the words of an answer write it: a client plays it there, and any other under the words. It
is one by its name (.mp4 .m4v .mov .webm .mkv, .mp3 .m4a .aac .wav .ogg .oga .opus .flac .aif .aiff), a file on the chat's computer that was
there as the answer was whole. How long it is, and how large, is what the file itself says at its beginning or its end;
without `ms`, `w` and `h` nobody knows. A client that cannot play one shows it as a file.

    {"key","do":"media","id":ITEM,"n":0,"from":0,"most"?:262144}
                       → {"re","type","bytes","from","stamp","data":BASE64}: that stretch of it, at most 384 KB, without `most`
                         256 KB, and an empty `data` at its end. A player asks from wherever it is, and no more once it is
                         gone; nothing is sent that was not asked for. Another `stamp` than before says that the file was
                         written anew: a client begins again
    {"key","do":"media","id":ITEM,"n":0,"still":true}
                       → {"re","type","bytes","data"}: a picture of the film, as that computer can make one (macOS itself, else
                         `ffmpeg` or `ffmpegthumbnailer` there), or an error: then it is drawn without

`id` is the item that has `media`, or the turn for that of its `ran`. "This file is gone." where it is. No other file is given by
it than those that were told.

### What ran in a turn

The program of the conversation makes a turn's `ran` from its steps (0.39, ADR-0058), never from what the agent says, and
asks nobody for it: `chat/ran.rs`. A client works nothing out: it says the words of `line`, the worst that is still true.
`moonship chat read` says them after what the turn changed.

    {"line":"failed|stale|running|then|none|unfinished|unknown|passed|untested|commands|pictures|answers",
     "about"?:"tests|build|types|lint|format|checks","was"?:"passed|failed","then"?:"cargo fmt","n"?:42,"of"?:43,
     "runs"?:[{"step","kind":"tests|build|types|lint|format","what":"cargo test --workspace","at"?:{"id","name","what"},
               "how":"passed|failed|running|unfinished|unknown|none|refused","passed"?,"failed"?,"skipped"?,"exit"?,"ms"?,
               "began"?,"stale"?:true,"then"?,"why"?:"piped|joined|untold","hid"?:"tail","times"?:3,"in"?}],"more"?:2,
     "others"?:6,"othersFailed"?:1,"pictures"?:3,"clips"?:[{"step","path","bytes"?}],"media"?:[MEDIA],
     "answers"?:[{"ask","said":"yes|always|no","what","by"?}],"allowed"?:2,"refused"?:1,"unseen"?:true}

    line        the first of these that is true, and what a window says
    failed      a test failed: "1 of 43 tests failed" (`n`, `of`) or "Tests failed"; else a check: "Build failed", "Type check
                failed", "Lint failed", "Format check failed", by `about`
    stale       files changed after it: "Tests failed before the last change" where it `was` failed, and after `running`
                "Tests passed before the last change" where it `was` passed, with no tests "Build passed before …"
    running     tests go on in the background: "Tests still running"
    then        they passed, and a command that writes files ran after them, with nothing here to tell whether it changed one:
                "Tests passed, then cargo fmt ran". So it says, where a file changed since their line began, of any after them
                in that line that may have written it, as all of a line ends at once
    none        no test met the filter, in none of the runs: "0 tests ran", never "passed"
    unfinished  stopped, killed, or past a time limit: "Tests did not finish"
    unknown     "Tests ran, result not known"
    passed      "42 tests passed" where every run told its number and none can have run a test of another's again, else
                "Tests passed"; with no tests "Build passed", "Checks passed" for several kinds
    untested    "No tests ran", before the checks that passed: files changed, tests exist here, the turn ended by itself
                and nothing in it was out of sight, as what is below is
    commands    "Ran 6 commands"
    pictures    "3 pictures, 1 recording"
    answers     "2 allowed, 1 not"

`runs` are at most 12, `more` those left out; the first is the one the line speaks of. Of the same command the last run
stands, `times` how often it ran, and one that failed until a run at least as wide after it came to an end that is
known, or until later commands named each test as passed that it named as failed (0.48). One that began nothing, as its
program, its folder or its script was not there, is no run. A script or a target
called `check` is a run of tests where what it printed tells of some, else a command like others. `exit` is there only
where it is the run's own, `ms` where the step ran nothing else. Where it is not, the last words of its tool say how it
ended, as far as they are in sight and can be nobody else's: behind `tail`, behind a search that leaves every line of
one that failed, beside others in its line. An `unknown` one, of which they do not say it either, says `why`: its
output was `piped` through the program `hid`, which hides how it ended; it was `joined` with others in one line; the
agent told no exit status (`untold`). It says none where its tool ended well, though what is in sight of its output
says that no test ran, and where it still ran as its chat was closed or forked, so that nobody tells how it ended.
`running` counts from `began`. A `refused` one never ran. `what` begins with `cd FOLDER && ` where that folder is not
the chat's. `clips` are at most 4 recordings of Moonship's browser that were there by then, by their path on this
computer, and `media` (0.54) the same as "Films and sounds" above has them; a picture it took is one of its step's `pictures`. What only drives that browser (`moonship browser …`)
counts as no command. `answers` are the last 5 of the turn's cards for something to be allowed, `allowed` and `refused`
count them all; the words of a standing answer are its `what`.

In a project with several repositories a run has `at` where it was of one of them: that one's `id` and `name`, as a
turn's `checkpoint` has them, and `what` without the `cd` that leads there. A client says these in the place of the
run's own `what`, "cargo test" and "in server", which stays as it was for a client of before. It is the repository of
the folder the run began in, whichever folder of it that is, or of the one an option of its own sends it to
(`npm --prefix ../server test`). None is told where that folder is in no repository of the project, as above them all,
where nobody knows it, and where the run's words name something of another one too: what it says itself stands then.

Out of sight is a program or a script that nobody knows, a line that cannot be taken apart (`$(…)`, a loop, a
here-document, one of more than 16 KB or 200 commands), a tool whose name does not say that it only looks, a line of the
person's own that may have run tests, a command whose output tells of tests though it is none, as that of a commit whose
hook ran them, and what a sub-agent ran where its agent does not tell the steps: Codex, Antigravity, and Claude Code in a
Terminal. Of these last `unseen` is there, and a client says so at the end. Out of sight is what a hook runs, too, by those
there are as the record is made: one in the settings of Claude Code, in Codex's `hooks.json` or `config.toml`, or in a
plugin that is on in either, that may run tests while a turn goes on or as it ends, and any of the repository's that Git
runs as it commits, merges or pushes, where the turn did that.

It comes with `files`, `add`, `del` and `named`, in one `set`, and again when what went on in the background ended, for a turn of
more than 200 steps once a second at most. In a Terminal it waits for the files, at most ten seconds. A turn that ended in
a chat before 0.39 has none, nor has one with nothing to tell, and then nothing is known of it: no client says "No tests
ran" there. A client of before passes both members by.

It is made once and kept, as only the program that saw a step end knows when that was and where it began. A fork has it as
the chat it comes from had it, a turn from before 0.39 none, and what Undo brings back has its own again. A conversation
taken from its Terminal into a chat gets it from the agent's record there and from the looks kept of its files (below).

### The pull requests of a conversation

A conversation has the pull requests that its turns opened (0.51), those of others that they brought commits to, and
those that somebody added to it. The program finds the first in the commands themselves and in what they printed
(`chat/pulls.rs`), never in what the agent says: a command `gh pr create` or `glab mr create`, however it is wrapped,
with the address on a line of its own in its output; none of a line where another command may have printed it, as a list
of them, nor one that was there before ("already exists"). Of a `git push` it reads which branch went where, and has the
pull request where a workspace of this computer has it on that branch. Each stands on the turn it came with, in `pulls`:
the one that opened it, or brought commits to it first, or the last one as it was added; also after the conversation is
followed anew and its long output is not read again.

How they stand is in the state, for all of the conversation, twenty at most: those that may still change first, the last to
come first among them.

    "pulls":[{"url","repo":"team/orbit","number":3,"own"?:true,"turn"?:"i12","title","state":"open|draft|merged|closed",
              "author","branch","base","head","updated","add","del","checks":{"of","passed","failed","running"},
              "conflict"?:true,"review":"none|required|approved|changes","next"?:"resolve|ready|fix|merge",
              "methods":["squash","merge","rebase"]}]

`turn` is the one it stands on. `own` is there where the repository is the one the conversation works in: a client
writes "#3" then, else "server #3". Without `state` nothing is known of it: it is being read, the person has turned the
look at pull requests off, or it is on another server than GitHub; a client shows its number, which leads to its page.
`checks` leaves out what was skipped or cancelled. `next` is the one step the pull request's own page has for it, what
stands in the way first: a conflict, a draft, failed checks, else the merge; it is left out while others are waited for,
where the person may not do it, and where the page has another step. `methods` are the ways its repository allows, its
usual one first.

No chat asks GitHub by itself; one that a person points at is asked about once a minute at most (`pull` with "about").
It says which it has in sight, in a file that the Core's look at the pull requests of the workspaces reads
(`projects/pull_facts.rs`, docs/shipping.md), and that look takes them along in one request for all. One more look is
taken as one is opened, as one comes in sight that nobody read for five minutes, and after a command that may have
changed one (`git push`, `gh pr merge|edit|close|reopen|ready`). While checks run and somebody has them in sight they
are read every half minute. One that is merged or closed is not read again, one without news for two weeks only as its
chat is opened, and none where the settings have `pull-watch = off`.

What comes of one is told in the conversation, once each, as a note `"of":"pull"` at its end: "Checks passed on #3 at
8d5f74b.", "Checks failed on …", "#3 was merged into main.", "#3 was closed without being merged."

    note    {"tone":"plain","of":"pull","text","url","repo","number","own"?:true,"says":"passed|failed|merged|closed","commit"?,"when"}

`commit` is the whole name of the commit whose checks came out, `when` the time that was, in milliseconds since 1970, by
GitHub's clock where that tells it. A client leads from the words to the pull request and to the commit, and may offer
the step that helps under a note that says `failed` as long as the state has `"next":"fix"` for that `commit`. Checks
are told as the first of them failed or as all have passed, and again where they ran anew for the same commit and came
out once more. No note comes into a turn that runs: it waits for its end; and in a chat that nobody had open it comes as
somebody opens it. How a pull request stood when it was read for the first time is no news. The agent is told nothing by
a note; it is told by the watcher, where the person opened the eye on the pull request's page. What was told is kept
beside what is the conversation's, in the state folder's `chats/pulls/AGENT-SESSION.json`: a conversation followed anew
has its notes where they stood, though the agent's record knows none.

What is done with one is asked with `pull` ("What a client asks").

### The files of agents in Terminals

The files of a turn of Claude Code, Codex, Pi or Antigravity in a Terminal are kept whether or not anybody has the
conversation open (0.38), in the store of the chats' own checkpoints, under `refs/moonship/checkpoints/AGENT-SESSION`.
`moonship chat keep`, one program beside the Core, keeps them. The Core starts it with the first agent that works, tells
it on standard input who begins to work and who rests, a line of JSON each, and lets it go five minutes after the last.
It ends by itself once it did what it was told; the next one, also a new version's, waits for that and goes on. No agent
waits for it, and nothing it does is in the Core's own loop.

What it knows is a **stretch of work**, from an agent's first sign that it works to the one that it rests, with what it
asks in between: `<state>/chats/files/AGENT-SESSION.json`, `{"stretches":[…]}`, the newest 200, each with the Terminal,
the folder, `from` and `to` in milliseconds, and `before`, `head`, `after`, `then`, `base`, `files`, `add`, `del`,
`named` as a turn's `checkpoint` and counts have them. It goes 30 days after the last change, or with the workspace. Whoever reads the
conversation finds the stretches of a turn by the times the agent's own record gives it. While it cannot be read nothing is
written over it and it does not go: what an agent changes is tried again for a second, and files go back once it reads (0.62).

In a project with several repositories the files are looked at in each of them, all at once, as the work begins and as it
ends. `stretches` are those of the conversation's own (above them all, the project's first), and `"others":[…]` beside
them has the same ones of the rest, by Terminal, `from` and `folder`. A turn's `checkpoint` tells them in its `others` as
a chat's does, and `rewind` with `all` takes them back in each or in none. A repository that joins the project while an
agent works is looked at from the next stretch on, and goes back as far as that; one taken out of it is told no more.

- `before` is the folder as it was looked at right after the work began. What changed by then or during that look, or
  right after its end before that was looked at, is named in `unsure`: whose change it was nobody can tell, so it stays
  where files go back.
  When a file last changed is told by the time the system keeps of it (`ctime`), which no program sets. Looked at later
  than two seconds after the beginning with a file changed since, it has no `before`.
- A message sent from the chat waits for its files at most five seconds, as in a chat; they are its turn's `before`. An
  agent's own program can hold one typed there the same way, where it begins a turn: `moonship chat keep AGENT SESSION`,
  run in the conversation's folder, says nothing and ends with 0 once they are kept, after four and a half seconds at
  the latest, and at once where none are kept. After one that took longer, none waits there for five minutes.
- `why`, where a turn has no `before`: "its files were not yet kept when it began.", "its files were not kept when it
  began, and some had changed since they last were.", "another agent worked in this folder at the same time.", "you ran a
  command while it worked.", "it worked in another folder.", "its files were not kept when it ended.", or why none are
  kept in that folder at all. What it changed is shown all the same. Of one of several repositories its name is said in
  the place of "this folder". A turn nothing is known of, as one of an earlier
  version, has no `checkpoint`. Two agents whose projects have a repository in common both work there, wherever each
  began, and no files go back in it while another one does.
- Going back takes only what the turns that go had changed. A file that changed after one of them ended, before the next
  began or since the last, stays as it is and is named, and so does one that is `unsure`. So does one no checkpoint
  holds, as it is too large or not a regular file, where it changed since the first of those turns began, and each
  repository inside the folder. What a person changed while the agent worked counts as the turn's: it goes back with it,
  and Undo brings it again. A copy of the conversation that a going back opened has the stretches of the turns it came
  with.

### A page in an answer

An answer (`text`) may show a page (0.51): a chart, a table that sorts, a mock-up, which an agent wrote as an HTML file into
the folder of its conversation's pages. It names it on a line of its own, and the text stays as the agent wrote it, with that
line: each client reads it there.

    ::moonship-visual{file="latency-7c1e.html" title="Latency by region"}

It is such a line where all of this holds, and words like any other else:

- It is the whole line, with at most three spaces before it and blanks behind, at most 512 characters, and stands in the
  answer itself, in no list, quote or block of code. The first eight of an answer count.
- Between the braces stands `name="value"`, with blanks between two. Names are `[a-z]+`; one given twice makes it words, and
  one nobody knows is passed over. A value holds no quote, backslash or control character.
- `file` is a name, never a path: 1 to 128 characters, the first a letter or digit of any script, then those, `.`, `_` and
  `-`, with `.html` at the end and no `..`. None that Windows keeps for devices. `title` may be missing: then it is the
  file's name without its end.

While the words still come, a last line that may become one is held back. Where an answer is copied, quoted, read aloud, told
in a list or by a notification, the line is left out with one blank line beside it; in an export it is
`[Page: Latency by region]`. `crates/moonship/tests/markdown/pages.json` has what every client makes of which text.

What is said of an answer that is read aloud, and which of its words is lit meanwhile, is alike on every client that reads:
`crates/moonship/tests/aloud/cases.json` has the rules and what is said of which answer.

A client asks for the page with `visual`, below, and is given the whole document, ready for a view of the web: nobody adds a
policy or a style to it. Its page is the one in the folder of this conversation, or, where that has none of the name, the last
that a step of it names: a conversation that went on as a copy shows the pages of the one it was. It is never read through a
link. A folder of pages goes thirty days after somebody saw one of them last, once its conversation is kept nowhere any more:
neither by its agent nor by a chat here, and no conversation that is kept names the folder, as a copy of it does. That is
looked at once in thirty days, and anew the next day where one of these could not be read: a folder goes only once all were (0.62).

`moonship chat show FILE [--title WORDS]` takes a page of any agent over into that folder, with the pictures beside it, and
prints its line. It runs in a Terminal whose agent has a chat, or in a chat of Moonship's own. The name it gives comes from the
page's bytes: the same page shown again is the same file. Where the person turned pages off (`chat-pages = off` in the
settings, "Pages in answers" in Settings › Chat) it refuses, the guide and Claude Code's mod come without a word of pages, and
the ones in earlier answers are shown as before.

What a page can do, on every client:

- It has no origin of its own, no cookies, nothing that is kept, no camera, microphone, place, clipboard or download; it sends
  no form and opens no window.
- It loads scripts, styles, fonts and pictures from `cdn.jsdelivr.net`, `unpkg.com`, `cdnjs.cloudflare.com`, `esm.sh`,
  `fonts.googleapis.com` and `fonts.gstatic.com`, and from nowhere else.
- Pictures of the computer it was drawn on are in the document already, where its markup and its styles name them by a path:
  at most 32, of 8 MB each and 16 MB in all. What is none by its bytes, and what is hidden, is not. A page that names one is
  `sealed`, whether it is there or not: no script runs in it, and it loads nothing.
- It goes nowhere: a client refuses all but its first load. A press on an `http(s)` link in it is the client's to follow, as
  one in an answer, at most one a second; `#part` stays inside.
- No tag written in it has a browser look up a name or go to a place beforehand, for which a policy has no word: what a
  `<link>` is and what a `<meta>` orders stays only where the policy governs what comes of it, and is `x` in the document else,
  and a frame in it is empty. So a page no script runs in reaches the places above and no other, and a sealed one none.
- **A script in it can tell any place what stands in the page**: it can make such a tag itself, with what it knows in the name
  of a host, and it can call out (`RTCPeerConnection`), for which no policy has a word either. Calls are taken from the page's
  own window, but a frame the page makes has them again. Whether a script runs in it is told with the page: `"runs":false`
  where it has none or is `sealed`, and then its policy lets none run, whatever else is in it.

So who draws a page in its place goes by what its view can do, and by `runs`; an answer that does not have it counts as `true`:

- A view in which looking names up, connecting beforehand and calls are all switched off draws every page by itself. Such a
  switch counts once it was tried. Calls go with the first line of the document's first script, said in every frame before
  what is in it. For the rest Chromium has a preference for its network prediction and `--dns-prefetch-disable`. A `WKWebView`
  needs two things: a `WKContentRuleList` that refuses every address and then lets the six places through, which holds for
  what a tag has it do beforehand as well; and a proxy of the client's own that lets nobody through but to those places
  (`WKWebsiteDataStore.proxyConfigurations`, macOS 14 and iOS 17), as WebKit connects to where a link leads that a script
  presses before it asks its delegate whether to go there.
- In any other view, as that of Android, a page with `"runs":false` is drawn by itself. One with a script is, too, while the
  conversation has full access: its `mode` stands at the choice with `"access":"full"`, in which its agent reaches any place
  unasked. Else its card stands there with Show Page: one press draws the pages of this conversation.
- The window on a Mac draws pages in their places (0.52) with a `WKWebView` and such a proxy, and holds to the second rule all the
  same: one with a script waits on its card for Show Page unless the conversation has full access. On Linux it shows cards.
- A whole page of HTML that an answer has as code (it begins with `<!doctype html` or `<html`) shows there too in the window on a Mac
  (0.52), once somebody presses Show Preview in the head of its block; Show Source has the code again. The window makes it of the
  code itself, sealed as one with a picture is: no script runs, nothing comes from the web, and its paths lead to no file.
- Every view says that line in every frame where it can, whatever else it does: a script for the start of each document, for all
  frames and in the page's own world (`WKUserScript`), one for the start of a document from any origin
  (`addDocumentStartJavaScript`), or `Page.addScriptToEvaluateOnNewDocument`.
- Drawn in its place a page is never the document of its view either: it stands in a frame, `sandbox="allow-scripts"` with
  `srcdoc`, of a small document of the client's own that holds nothing else. So an empty frame that it makes is of another
  origin, and gives it nothing back of what was taken from its own window. The words of such a frame are at no address: where
  the client does not say `<base href="about:srcdoc">` before them, it goes to a `#part` of the page itself.
  In a view that lets no script in (`allowsContentJavaScript`), WebKit leaves `srcdoc` out as it reads a document, and the frame
  stays empty: there a script of the client's own makes it, once the document around it is read.
- Opened large in a browser, every page runs what it has: a person has pressed Open, as they open a link. It stands there in a
  frame of no origin with the same policy, reads no file and nothing of another page, and a link in it opens beside it. What
  its script can tell a place it can tell from there as well.

Its colours are names, which have values for light and dark in the document: `--background`, `--foreground`, `--card`,
`--popover`, `--primary`, `--secondary`, `--muted`, `--accent`, `--destructive`, each with the one of the words on it
(`--card-foreground`), `--success`, `--warning`, `--info`, `--border`, `--input`, `--ring`, `--code-background`, `--chart-1` to
`--chart-6`, with `--radius`, `--font-sans` and `--font-mono`. A client with colours of its own sets them as the text of
`<style id="moonship-theme">`, `:root{color-scheme:dark;--background:#…;…}`, from a script world the page cannot reach, and
nothing loads again. From there too it reads how high the page is, which the page is never asked: 160 points until that is
known, then what it holds, at least 80 and at most 4,000 in a window and 1,600 on a phone, above which it scrolls inside. One
that grew ten times in a row, each within half a second, grows no more.

**The page of an MCP server's tool** (0.53). A server may have a page for what a tool of its answers (MCP Apps: `_meta.ui`
with `resourceUri` on the tool, `text/html` as the resource). Moonship reads it as the server is tried in Settings › MCP, or
signed in to there, keeps it by its hash beside its own list, and the tool in that list has `"app":"HASH.app"`. As such a tool
ends well in a chat, a page is written into the folder of the conversation's pages from the server's, with what the tool was
given and what it answered in it, and a `text` item `STEP-app` under the step shows it with the line above. From there on it is
a page as any other, under the same rules: on its card until Show Page unless the conversation has full access, a card on
Linux, sealed as it says there. It is told its tool's input and result, and the colours. It reads nothing of the server and
opens no link by itself. A page that names other places than those above is not kept, and a server that was never tried here has none.

**Such a page may call tools of its server**, the one it came from and no other. The item has `"app":{"server","tool"}`, and
who draws it hands a call on as `page-tool` (below). Where the agent does everything unasked the tool is called at once; else
an `ask` like any other stands for it, "Allow orbit › add?", with **Allow in This Chat**, which holds for that tool until
another conversation begins. After a no the same page is refused that tool for half a minute without asking. A tool that is
there for the agent alone (`_meta.ui.visibility` without `app`) is none of a page's. The call is a step under the page, with
what it gave. The server is not reached through the agent, whose program has no way for that: Moonship begins it as it tried
it, keeps it for the page's next calls and ends it ten minutes after the last. One that only the agent is signed in to says
so in words.

In the page the script around it (`chat/visuals/apps.js`) says a call in an event of its `document` that can be cancelled,
`moonship-asks`, with JSON as its `detail`: `{"hello":true}` as the page begins, and `{"id":N,"tool":NAME,"given":{…}}`. Who
draws an item with `app` cancels both, which says that it is handed on; the page is then told that tools can be called. The
answer goes back as `moonship-answers`, `{"id":N,"result":{…}}` or `{"id":N,"error":"words"}`. Where nobody takes the event,
as in a browser or on a card, the page is told that it cannot reach its server from there.

### What a client asks

Every request has a `key` the client makes up (a UUID; the program takes 1 to 96 letters, digits, `.`, `_`, `-`); the same
key again gives the same answer and does nothing twice. A `send`'s key stays with its message, so this holds after a
restart of the program too. Answers: `{"re":KEY,"ok":true,…}` or `{"re":KEY,"error":"Words a person can read."}`; what a
request changed is told before its answer.

So it is where the program follows an agent in its Terminal, whose journal goes with it: the keys of what that agent has are
kept past the follower, in `<state>/chats/typed/AGENT-SESSION.json`, a line `{"key","id"}` for each and no word of it, until
thirty days after the last. The `id` is the one the message had then; the next follower shows it as the agent's record has
it. Until its key is there, a message is kept as one that may have arrived (`unsure`). One that was not typed for sure is the
one exception: `failed` in the next follower, it goes in its own place once its key comes again.

A Terminal may show another conversation by the time a request comes there, as after a lost connection. Where one goes on
in its Terminal (`follows`), a client names the session it means, as the Core tells it of the Terminal, in `"for"`: any
other conversation there refuses the request (0.19.1). Versions before take it for whatever is there.

A conversation may work in another folder by the time a message comes there (0.50), as a window that was away still shows
the one it had. So a client says with every `send`, and every `answer` that has `words`, which folder its screen shows:
`"in":FOLDER`, the `folder` of the last state it has. A message for another folder is kept and does not go: the answer is
`{"re","ok":true,"id","held":"folder"}`, and the message a `user` item that is `waiting`, with `"for":FOLDER`, the one it
was written for. It has no turn in the queue and holds up no other; neither `go`, the end of a turn nor a yes sends it,
only `now`, the Send that stands on it, with `"in"` the folder the conversation works in: with another it says "It works
in /home/dev/orbit now, and this was written for /home/dev." A client says both folders beside that button. The same
holds for a Helper's. Words with no `in`, as a client of before sends them, go as they always did.

Since 0.38 such a conversation takes `rewind`, `undo` and `clear` as well, below, and the agent's own program does them
(ADR-0055): it opens a copy of the conversation up to before the message, the one of before, or a new one. None is cut.
The answer comes once it shows that one, within ten seconds, and names it: `"session":ID`. What a client keeps by the
conversation, as the words in its field, goes along there. While `going` is told, a `send` is taken and goes to what is
shown then; it is `failed`, "The conversation stayed as it was, so this was not sent.", where that does not come, or
"The Terminal shows something else now." where a person opened another one there by hand. What waited in the queue
before waits on, held as it was, and leaves `undo` there. Any other such request is refused, "A moment: the conversation
changes now." What was not done is an `error`, with `"offer":"terminal"` where the agent's own Terminal is where to
look, or `"set-up"`: a client has a button for it beside the words. A program inside a Terminal may ask none of this.
The way back is kept past the follower, in `<state>/chats/back/AGENT-SESSION.json`, until a message goes, it is undone,
or thirty days: the next follower has the note with `undo`, or a note `cut-…` "Going back was cut short. The
conversation is as it was.", its files put back. Where the program opens the copy after all, later than it was waited
for, the note with `undo` says so then.

The copy is called as the conversation was (0.55.1), also where its agent made that name itself: Claude Code makes one
for a first message alone. To their person the two are one. `<state>/chats/left/AGENT-SESSION.json` of the one it was
says what the copy is called by its agent, and `projects conversations` lists that one alone, for as long as nothing is
said in the other. A chat of its own that goes on in a copy keeps the same.

A Helper's chat takes `send`, `stop`, `answer`, `option` with "mode", `drop`, `go`, `draft` and what reads. A message is
words alone, at most 16 KB, and so is an answer: files and longer words are refused, and stay with the client. It goes to the
Helper's record at once, whatever its `when`, and waits there while a turn runs, asks or is held. `edit`, `move` and `now`
are refused: a client that lets a person change what waits takes it back with `drop` and sends it again, as the last.

    {"key","do":"send","text","files":[FILE_ID],"when":"now|after","place"?,"instead"?:ID,"hold"?}   now: read at the agent's next step; after: in the
                                                                     queue, at `place` there from 0 where given (0.29),
                                                                     else last. A person's client may name a file already
                                                                     on this computer in `files` as {"path","name","type"}
                                                                     (0.29), a file of at most 50 MB as an upload is; a
                                                                     program in a Terminal sends upload ids only. One
                                                                     that cannot be read where the agent runs is refused,
                                                                     before the send and again before it goes from the
                                                                     queue (0.29). Every agent is given a picture of at
                                                                     most 5 MB whole, kind and size looked at before it is
                                                                     read; a larger one goes by its path with words that
                                                                     say so ("orbit.png, 12 MB, is given by its path."),
                                                                     also in a note of the conversation; an agent that
                                                                     takes no pictures gets each by its path, as any other
                                                                     file. Whole goes a PNG, a JPEG, a GIF or a WebP
                                                                     alone (0.48): no model is shown another kind, and
                                                                     its provider refuses the message. HEIC, HEIF, AVIF,
                                                                     TIFF and BMP, told by the file's own header whatever
                                                                     `type` says, go by their paths, with a note, too
                                                                     ("photo.heic is given by its path: no agent is shown
                                                                     a picture of its kind."): a client that can makes a
                                                                     JPEG of one before it sends it. `instead` (0.48),
                                                                     the id of a message that is `failed` or `unsure`,
                                                                     or whose turn failed before anything but thoughts
                                                                     came of it (0.56.2, that turn goes too):
                                                                     that goes from the chat once this one is there.
                                                                     Refused, and nothing sent, where
                                                                     it is neither any more: "It arrived after all, and
                                                                     was not sent again.", "It is on its way already.",
                                                                     "It was sent again already, or dismissed."
                                                                     `"hold":true` (0.48), with "after" and `place`: it
                                                                     was taken out of a queue that was held, and goes back
                                                                     as it was. It waits there and lifts no pause, and
                                                                     where that ended as the last was taken out, the queue
                                                                     is held again, for the same reason; where the others
                                                                     went on meanwhile, so does it. For the Undo of
                                                                     Don't Send, and for an edited message put back. One
                                                                     with a `place` alone is no new message either: it
                                                                     lifts no pause (0.48; it did before).
                                                                     `"anew":true` (0.51, where `can` has it): the
                                                                     message begins a new conversation, as `clear` does,
                                                                     and is its first: both, or neither. Its `when` is
                                                                     now. In a Terminal the note and the message, as
                                                                     `sending`, are told at once, `going` with them, and
                                                                     the answer, with the new `session`, comes once the
                                                                     Terminal shows it, as for `clear`; the message is
                                                                     typed then. Where that does not come both are
                                                                     `gone`, and the error is for the client to put the
                                                                     words back into its field; one that went away
                                                                     meanwhile finds the message `failed`. Refused, and
                                                                     nothing changed, where `clear` is, and while a
                                                                     message waits, as that was written for the one
                                                                     before. With nothing said yet in the one that goes
                                                                     on it is sent as any other, and so it is with a
                                                                     `key` that was taken before.
                                                                     `"options":[{"id":"model","value":"opus"}]` (0.52,
                                                                     where `can` has "options"): what it goes with, of
                                                                     `model`, `effort` and `mode`, where that is other
                                                                     than the conversation has. A person's client alone
                                                                     may say it, and only what STATE offers: an effort is
                                                                     one of the model's that holds as it goes. The agent
                                                                     takes each right before the message, as with
                                                                     `option`, and it holds from then on. In a Terminal
                                                                     that is between two answers: such a message waits
                                                                     for the end of the turn, and `now` says so. One that
                                                                     cannot be had holds the queue, and `held` says
                                                                     which: "“Opus” could not be chosen for the next
                                                                     message. Choose it in the Terminal." `go` has it
                                                                     tried again, an `edit` or `drop` of that message
                                                                     ends it
    {"key","do":"stop"}                                              ends the turn; after ten seconds without an end `can` gets
                                                                     "hard", and "stop" with "hard":true ends the process,
                                                                     which in a Terminal comes back (0.52);
                                                                     `now` says so in words from then on (0.49).
                                                                     `"take":"unread"|"all"` (0.55, where `can` has
                                                                     "recall"), from a person's client: what the agent had
                                                                     not processed as it was stopped is the answer, and
                                                                     stands in the conversation no more, nor in the
                                                                     agent's: → {"re","ok":true,"text","files"}, several
                                                                     with an empty line between, for the field, before
                                                                     what stands there. That is each message it had not
                                                                     read, and with "all", which a client says whose field
                                                                     is empty, the one that began the turn too, where
                                                                     nothing but thoughts came of it: as Esc has it at the
                                                                     agent's own prompt. Without either, or where it had
                                                                     read them, there is no `text`. Answered once the turn
                                                                     is over, 10 seconds at most. Where the client is gone
                                                                     by then the words wait in the queue. In a Terminal it
                                                                     goes for what is on its way there, too, sent in that
                                                                     moment: it is out of the prompt, or of the queue,
                                                                     before Esc is pressed. Antigravity keeps
                                                                     what it was given for its next turn: it gives back
                                                                     only the message that began one
    {"key","do":"answer","ask":"i40","choice":"allow","words"?}      the first answer counts; the second is told whose did
         `words` go with the answer where the agent takes them there, as with Claude Code's "no"; else they are the
         person's next message, sent as any other. Nothing said is dropped.
         `"copy":[".env"]` (0.50) with a yes to a folder: those of the question's `private` that are to come along. The
         program names them in `wants` and the client that said so brings each: only what was ticked on it, from the
         `from` and `root` that stood beside the tick, whatever `wants` and the card say by then, as any program of
         that account can answer where the chat's does. After `copy-again` it brings what that note names, and shows
         where from.
    {"key","do":"answer","ask":"i41","answers":{"q":["a"],"r":["own words"]},"notes"?:{"q":"a deep one"},"files"?:{"q":[FILE_ID]}}
                                                                     `notes` and `files` where the card has `notes` (0.51):
                                                                     what goes beside the choices of each question, at most
                                                                     ten files each, named as in `send`. A plain list of
                                                                     files goes with the first question that is answered.
                                                                     The agent reads the words, and under them a line with
                                                                     the path of each file. What cannot go is the request's
                                                                     error, and the card stays open
    {"key","do":"answer","ask":"i42","form":{"name":"Ada","count":2,"tags":["a"],"fast":false}}
                                                                     (0.51) what a server asked for, each field by its id:
                                                                     words, a number, true or false, the ids of choices;
                                                                     one left empty is not there. One that does not fit is
                                                                     the request's error, which names it ("How many: At
                                                                     most 9."), and the card stays open
    {"key","do":"answer","ask":"i42","secret":{"NPM_TOKEN":"…"}}      (0.52) to a card of keys, or `"choice":"decline"`: each
                                                                     field's value by its `id`. All goes or nothing, and
                                                                     the card stays open where it was refused: "Give
                                                                     database password too, or decline.", "npm token: It has
                                                                     more than one line. …", never with what was given
    {"key","do":"answer","ask":R,"answers":{"q1":["Blue"]}}          (0.52) to an agent this one began that asks, by the `ask`
                                                                     of its entry in `helpers`: words of one's own, 16 KB at
                                                                     most. Answered once it has them. `"answers":{}` passes
                                                                     it over, which ends the turn that asked. A program's is
                                                                     refused: an agent has `moonship reply`
    {"key","do":"waited","id":"release-742"}                         (0.52) the person did what that entry of `waits` says:
                                                                     answered once the computer's Core has it, also where
                                                                     it was over already. A program's is refused
    {"key","do":"secret","fields":[{"name":"npm token","id"?,        (0.52) from a program of this chat's own Terminal and
     "secret"?:false,"needed"?:false}],"why"?,"url"?,                nobody else: asks the person for these on a card
     "stands"?:SECONDS}                                              `"of":"secret"`, which stands for so long (20 minutes,
                                                                     an hour at most). `id` is the name the file is to
                                                                     have, else made of `name`. Answered once the card is
                                                                     over: → {"re","ok":true,"saved":{"NPM_TOKEN":PATH}}, a
                                                                     file each, or {"re","ok":true,"ended":
                                                                     "declined|time|over"}. The same names again go on
                                                                     waiting at the card that is open, are told at once
                                                                     what was given while no request waited, and that they
                                                                     were declined for the rest of that turn
    {"key","do":"bring","path":".env","data":BASE64} {"key","do":"bring","path":".env","failed":"studio is not connected."}
                                                                     (0.50) one of `wants`, as `projects left-file` of the
                                                                     other computer gave it, or why it does not come. The
                                                                     program writes it into the clone for this person alone,
                                                                     never over a file and only where Git leaves it out
                                                                     there. Where nothing comes for a minute it takes the
                                                                     rest for failed by itself
    {"key","do":"option","id":"model","value":"opus"}                from the next turn on, or at once where the agent can.
                                                                     Words that are to be planned are sent once "mode" was
                                                                     answered. A window of before 0.38 sends them at once:
                                                                     a window's `send` within a quarter of a second after
                                                                     planning was refused to it is refused for the same
                                                                     reason
    {"key","do":"begins","access":"ask|edits|auto|full|"}            (0.54) what new chats and Terminals of this chat's
                                                                     profile may do unasked from now on, as `moonship
                                                                     profiles set ID access` writes it; "" leaves it to the
                                                                     agent's own settings. This chat stays as it is, and
                                                                     its option tells the new `begins`
    {"key","do":"edit","id":"i44","text","files"?} {"do":"drop","id":"i44"} {"do":"go"}   the queue; go: send the held ones;
                                                                     `"as":"one"` (0.51, where `can` has "together") sends
                                                                     all that waits as one message, each under the one
                                                                     before with an empty line between, their files
                                                                     together: the first of them, whose `with` names the
                                                                     keys of the others, which are gone. A command to the
                                                                     agent and a scheduled task's words stay messages of
                                                                     their own. While a turn runs they wait for its end so.
                                                                     Refused while somebody changes one of them;
                                                                     `files` (0.29) as in `send`, in place of its own;
                                                                     drop also takes back (0.29) a `sending` message that
                                                                     waits with a `why` for the agent to be in front again,
                                                                     while nothing of it is typed: else "It is not waiting
                                                                     any more."; and (0.48) one that is `failed` or
                                                                     `unsure`, which goes from the chat with the notes on
                                                                     it. An `unsure` one that proves to have arrived is
                                                                     there again, `sent`; and (0.55, where `can` has
                                                                     "unsend") one that is `unread`: the agent is asked for
                                                                     it, and its words are the answer, `text` and `files`,
                                                                     for the field. Refused where it is too late, "Claude
                                                                     Code has it already, so it cannot be taken back.",
                                                                     with Codex, which gives what its server has only as it
                                                                     is stopped ("Codex has it already and gives it back
                                                                     only when it is stopped: press Stop."), and in a
                                                                     Terminal where only its own keys do it ("Take it back
                                                                     in the Terminal: press ↑ there.")
    {"key","do":"change","id":"i44","by":"iPhone"} {"do":"change","id":"i44","end":true}   (0.50, where `can` has "change")
                                                                     somebody edits it, for all to see: nothing of the
                                                                     queue goes until `edit` or `drop` of it, or `end`,
                                                                     which leaves it as it was. So it does once the client
                                                                     that said it is gone. Of one that somebody else
                                                                     edits, `change` and `edit` are refused, "It is being
                                                                     changed on iPhone."; the same name may go on over
                                                                     another line. `edit` keeps the files it still waits
                                                                     for, and with `"awaits":[]` lets go of them. It keeps
                                                                     what the message goes with, too, and with `options`
                                                                     (0.52) puts others in their place: `[]` is none, so
                                                                     that it goes with what the conversation has by then
    {"key","do":"move","id":"i44","place":0}                         (0.29) a waiting message to another place in the queue,
                                                                     from 0; past the end it goes last
    {"key","do":"send",…,"secrets":[{"name":"NPM_TOKEN","value"}]}   (0.53, where `can` has "secrets") keys that go with a
                                                                     message and stand nowhere in it: `text` has
                                                                     `⟦NPM_TOKEN⟧` in the place of each. At most 8, a name
                                                                     as a shell takes it, each once, a value of at most
                                                                     4,096 bytes on one line; else an error without the
                                                                     value. The program writes each into a file of its own
                                                                     that only its account reads, kept for a day and no
                                                                     longer than the conversation, and the agent gets
                                                                     where it lies. The message's item keeps the places
                                                                     and has `"secrets":["NPM_TOKEN"]`: a client draws each
                                                                     as a chip with its name, and one of before shows the
                                                                     place. No item, state, log or search has the key or
                                                                     its path. "edit" takes them for a waiting message
                                                                     alike, and leaves those it has. A `draft` has
                                                                     `"secrets":[{"name","tail":"1234"}]` and never the
                                                                     value: on another device the chip says that the key is
                                                                     to be pasted again, and a send without it is refused
    {"key","do":"now","id":"i44"}                                    (0.29) a waiting message goes now: into the turn that
                                                                     runs where `can` has "steer", else as the next turn,
                                                                     past a held queue. "It is not waiting any more." where
                                                                     it went meanwhile
    {"key","do":"draft","text","quotes"?:[QUOTE],"files"?:[FILE]}    (0.29) what stands in the field, as the client has it
                                                                     now: its words at most 1 MB, its quotes' words at most
                                                                     1 MB together, and the `draft` line it makes at most
                                                                     3 MB as it is told (a 0.28 phone drops a line of 4 MB);
                                                                     else an error, and nothing is kept or told. Told to
                                                                     every client as `draft` and kept beside the
                                                                     conversation, so a window, a phone or the same window
                                                                     after a restart or an update finds it, with `anew`
                                                                     where the next message begins another (0.51): beside a
                                                                     Terminal by the agent's conversation, for its next chat,
                                                                     without its files (0.38); where the Terminal changes to
                                                                     another conversation, behind what was left there (0.62).
                                                                     One that cannot be read is never written over. A client says it
                                                                     a moment after the person stops typing, and at once
                                                                     when the field is emptied or sent. A client whose draft
                                                                     was refused keeps it as its own: a `draft` told later
                                                                     does not take its place. A window holds its quotes to
                                                                     1 MB together: one past that goes as a file of its own,
                                                                     as a long paste does
         QUOTE: {"from":"src/render.rs, lines 12 to 30","text","code"?:"rust"}, where it was taken and what; `code` (a
         language, or "") where it is code. A message is sent with its quotes in its `text`, each a Markdown quote
         ("> " lines) whose first line says in bold where it is from, code fenced inside it, then the person's words.
         FILE: as an item's `files`: {"name","type","bytes","path","w"?,"h"?}, files on this computer; "pasted":412 (its
         lines) for a long paste kept as a file, which a client may show as words again
         Both may have "mark" (0.52), "[parser.rs, lines 12 to 30]" or "[photo.jpg]": these very words stand in `text`, at
         the place it belongs to. A client that knows them draws them as one thing with its name, another shows the words;
         where they are gone from `text`, the quote or the file goes along as one without. In the message a quote says its
         mark before where it is from ("> **[parser.rs, lines 12 to 30]: src/parser.rs:12-30**"), and where several pictures
         go each mark says which it is, as the agent is given them without their names: "[picture 2, after.png]"
    {"key","do":"take","text":"and the tests"}                       (0.49, where `unsent` says "take") these words stand in
                                                                     a client's field now: they go out of the Terminal's own
                                                                     prompt. Where others stand there by then, an error, and
                                                                     they stay: nothing is lost, at worst it is in both
    {"key","do":"page","before":"i12","count":40}                    → {"re","items":[…],"more":true}; no `before`: the end;
                                                                     at most 200, and at most about 1 MB of them, the
                                                                     newest: `more` says what is left
         "folded":true (0.48)                                          about `count` of what a client shows that folds
                                                                     finished turns, back to where one begins, with its
                                                                     `part` as in the first line; before them the turns and
                                                                     sub-agents' steps they came in that began earlier
         "turn":"t-1f…" (0.48)                                         all of that turn, at most 200 items at a time, the last
                                                                     of them first: with `more`, the next are asked for
                                                                     `before` the first that came
         "in":"i32" (0.51)                                             what lies in that step of a sub-agent, and nothing of
                                                                     what others it began do in turn: the newest `count`,
                                                                     or those before `before`. A client asks only where
                                                                     the step says `"agent":{"opens":true}`: an older
                                                                     program passes `in` by. Empty where the sub-agent
                                                                     wrote nothing yet; an error in plain words where its
                                                                     record is gone ("What this sub-agent said and did is
                                                                     no longer on this computer.")
    {"key","do":"agents"}                                            (0.52) every sub-agent the conversation had → {"re",
                                                                     "agents":[ITEM…],"more"?:true}: their steps as items,
                                                                     the one that began last first, at most 200. One that
                                                                     another began has that one's step as `in`; a Claude
                                                                     Code in a Terminal is not asked for it, the notes it
                                                                     keeps are read, and such a step is in no page. What
                                                                     becomes of any of them is told by `set`, for as long
                                                                     as a client is there. An older program answers with an
                                                                     error: a client then lists those it holds

    {"key","do":"find","words":"redirect","before"?:ID,"out"?:true}  (0.49, where `hello` has "find") the items that say these
                                                                     words, the newest first → {"re","found":[{"id",
                                                                     "kind","at","line","turn"?,"in"?,"times"?,"said"?,
                                                                     "out"?}],"more"?,"before"?}: of each the line that has
                                                                     them, short, and how many `times` it has them where
                                                                     that is more than once; the `turn` it is in, also what
                                                                     a sub-agent did; and when a message was `said`, in ms
                                                                     since 1970, where that is known (`at` is an order).
                                                                     What a command printed and the lines an edit changed
                                                                     are looked through with "out" alone (0.52): then `out`
                                                                     of an item is how many of its `times` are in that, the
                                                                     last ones, and `line` is of it where the step itself
                                                                     does not say the words. With
                                                                     `more` it did not come to the beginning: asked again
                                                                     with the `before` it told. "of":"user" looks through
                                                                     the person's messages alone, and with no `words` finds
                                                                     every one of them, each by its first line behind what
                                                                     it quotes, or by what goes along with it; with that
                                                                     (0.52) "text"?, the first 200 letters of it on one
                                                                     line where that is more, "answer"? or "asked"?, the
                                                                     last the agent said in the turn it began, or asks
                                                                     since, in a sentence, and "steps"?, how many that took;
                                                                     of one sent into a turn, what was said next

    {"key","do":"item","id":"i32"}                                   → {"re","item":ITEM} whole, up to 4 MB; past that its
                                                                     longest parts cut, and `cut` says so
    {"key","do":"picture","id":"i32","n":0,"from":0}                 → {"re","type","bytes","from","data":BASE64}: the
                                                                     picture `n` of a step's or an answer's `pictures` or a
                                                                     message's `files`, from the byte `from` on, at most 192 KB at a
                                                                     time; asked again with the next `from` until `bytes`
                                                                     are there, and an empty `data` is its end. `bytes`
                                                                     may differ from the item's. "The picture is no longer
                                                                     there." once its file is gone
    {"key","do":"pull","of":URL,"what":"fix|resolve|ready|merge|link|unlink|about","how"?,"head"?}
                                                                     (0.51, where `hello` has "pulls") what is done with
                                                                     a pull request of `pulls`.
                                                                     "fix" and "resolve" → `{"re","text"}`: the words that
                                                                     ask the agent to mend its failed checks, with the
                                                                     end of their logs, or its conflict; a client puts
                                                                     them in its field, to be read before they are sent.
                                                                     "ready" ends a draft. "merge" merges it, in the way
                                                                     `how` ("merge", "squash", "rebase") and only at the
                                                                     commit `head` the person saw; a client asks first,
                                                                     and names the way. "link" adds one to the
                                                                     conversation by its address, on its last turn,
                                                                     "unlink" takes one off, for good or until it is
                                                                     linked. "about" → `{"re","about"}`: what
                                                                     any issue or pull request on GitHub is, by either
                                                                     address, `kind` "pull" with what `pulls` has of one,
                                                                     or "issue" with "title", "state":"open|closed",
                                                                     "author", "updated", "comments":4 and "labels". An
                                                                     `error` says in a sentence why it was not done.
                                                                     Never for a program inside a Terminal
    {"key","do":"paths","of":["i31","i32"]}                          (0.48, where `hello` has "paths") which files these
                                                                     answers (`text` items, and from 0.51 on a
                                                                     sub-agent's step for its report in `out`; at most
                                                                     40) name in plain words → {"re","paths":{"i31":[{"words":
                                                                     "src/feed.rs:120","path":"/w/orbit/src/feed.rs",
                                                                     "line"?:120}],"i32":[]},"names"?:true}. `words`
                                                                     stand so in the text, `path` is whole, and the file
                                                                     was there as it was asked: such words are a link to
                                                                     it. Folders are not told, nor what stands in blocks
                                                                     of code. A client asks for the answers it shows,
                                                                     once each and once more when its turn is over.
                                                                     With "names" (0.51) also what is only the end of a
                                                                     path or a name alone was looked for, "feed.rs",
                                                                     "chat/talk.rs:7", and what stands in a pair of
                                                                     backticks, whole: a client makes links of these too,
                                                                     and code that is not told is no file. A file is
                                                                     found by what the turn touched, else in the folders
                                                                     its commands worked in, by its name in the
                                                                     repository, in the project's others, and in the copy
                                                                     a sub-agent works in. No folder is opened for that
                                                                     of a command that was refused or waits for a yes,
                                                                     nor one on another computer. Where several are
                                                                     called so there is "several":[PATH…] (the likeliest
                                                                     first, at most 12, "more"?:N beside them): a client
                                                                     asks which and never opens one unasked. A `path` beside
                                                                     `several` is the one of just these words, where the
                                                                     turn worked on others of them only. Beside "paths"
                                                                     stands "pulls"?:{"i31":[{"words":"#12","url":…}]}
                                                                     (0.51) of the answers that name an issue or a pull
                                                                     request on GitHub by its number: "#12" of the
                                                                     repository the conversation works in, or of one it
                                                                     has a pull request with that number in,
                                                                     "team/orbit#12" of any. A client makes links of
                                                                     these words where they stand by themselves in plain
                                                                     words, never in code or in another link. The address
                                                                     is `…/pull/12` where it is known to be one, else
                                                                     `…/issues/12`, which GitHub leads on from
    {"key","do":"visual","file":"latency-7c1e.html","have"?:STAMP}   (0.51, where `hello` has "visuals") the page an answer
                                                                     shows → {"re","visual":{"file","stamp","path",
                                                                     "sealed":false,"runs":true,"html":"<!doctype html>…"}}:
                                                                     the whole document, which nobody adds to. `runs` says
                                                                     whether a script runs in it. `stamp` is another
                                                                     where the page or a picture in it changed; with the
                                                                     one a client `have`s it gets {"file","stamp",
                                                                     "same":true}. A long one comes in parts: `html` is its
                                                                     beginning, `next` where the rest begins and `of` how
                                                                     many bytes it has in all; asked with "stamp" and
                                                                     "from":NEXT, until there is no `next`. An answer with
                                                                     another `stamp` than asked for is the beginning of the
                                                                     page as it is by now. {"file","why"} where there is
                                                                     none: `gone`, also not yet: a client asks again after
                                                                     1.5, 4 and 10 s; `large`, over 512 KB without its
                                                                     pictures; `not-text`; `outside`, no name of a page's
                                                                     or a link that leads elsewhere
    {"key","do":"save-plan","id":ITEM,"over"?:true}                  (0.53, where `can` has "save-plan") the plan of an item
                                                                     with `plan` as a file into the chat's folder, named
                                                                     after its heading → {"re","name":"add-a-login.md",
                                                                     "in":"orbit"}. Where another file has the name nothing
                                                                     is written and `"there":true` says so: `over` writes
                                                                     over it, which a client asks the person first
    {"key","do":"page-tool","id":ITEM,"tool":NAME,"given":{…}}       (0.53) the page of an item with `app` calls a tool of
                                                                     its server → later, as a person may be asked first,
                                                                     {"re","result":{"content":[…],"structuredContent"?,
                                                                     "_meta"?,"isError"?}} of at most 384 KB, or why not,
                                                                     in words the page can read. Not from inside a Terminal
    {"key","do":"visual","folder":true}                              (0.51) the folder a page for this conversation goes
                                                                     into, made where it is not there → {"re","visual":
                                                                     {"folder":PATH}}. `moonship chat show` asks so
    {"inside":true}                                                  this client speaks for a program in a Terminal:
                                                                     from then on it may read, send and stop only
    {"key","do":"commands"}                                          → {"re","commands":[{"name":"/review","about","hint",
                                                                     "from"?,"path"?,"short"?}]}: `about` is all that it
                                                                     says of itself, `from` whose it is, "project", "you",
                                                                     "plugin NAME" or "agent" (its own), `path` the file
                                                                     that says what it does, `short` what the agent's own
                                                                     menu says of it (0.51), each where it is known;
                                                                     of a `.claude/commands` that is a link out of the
                                                                     project, what stands in it alone
    {"key","do":"commands","path":PATH}                              (0.54) → {"re","path","text"}: what the file of one of
                                                                     these says, without its head, for a client that puts
                                                                     the words themselves into its field. PATH as the list
                                                                     has it, and no other file; at most 64 KB
    {"key","do":"file","name","type","bytes"}                        → {"re","file":ID} at once, at most 50 MB
    {"key","do":"part","file":ID,"data":BASE64}                      → {"re","ok":true,"got":BYTES}; in order, each under 3 MB;
                                                                     `send` takes a file once all its bytes are in
    {"key","do":"act","id":"i50","action":"continue-at-reset"}       the action of a note
    {"key","do":"act","id"?,"action":"sign-in-here","here"?:true}    (0.57) the agent signs in, or its card is shown again
    {"key","do":"act","id":"i61","action":"stop"}                    stops a step that says `"stop":true`, and nothing
                                                                     else (0.29); an older program answers with an error
    {"key","do":"go-on","at":"reset|off"}                            → {"re","at":1797…}: reset sends “continue” once
                                                                     the plan of `usedUp` starts anew, only while that
                                                                     stopped turn is still the last thing: no turn the
                                                                     model answered, no message of anyone's, nothing waiting, no stop since,
                                                                     the same profile, the same conversation of its
                                                                     agent's (its `session`, as the agent tells it, and
                                                                     as it says at the time: `/clear`, `/new`, going back
                                                                     or a copy in its place each take it off); else it is
                                                                     taken off unsaid. Off and any stop take it off.
                                                                     Refused without `usedUp` and its `until`, with
                                                                     `passed`, while a message waits, or a day after the
                                                                     reset (0.29). The note action
                                                                     continue-at-reset does the same. The “continue” it
                                                                     sends has "by":"Moonship at the reset"
    {"key","do":"goal","text":"all tests pass"}                      what the agent is to work on until it holds (0.53),
                                                                     where `can` has "goal"; an empty `text` ends the one
                                                                     that stands. It goes as a message, as if typed
    {"key","do":"task","id":TASK,"act":"pause|resume|run|remove"}    (0.54, where `can` has "task") one of `tasks`: the
                                                                     state follows. A client asks before it takes one
                                                                     away. "This task is gone.", or the words of
                                                                     Scheduled Tasks. Not from inside a Terminal
    {"key","do":"repositories"}                                      (0.54, where `can` has "repositories") what the whole
                                                                     conversation changed in each repository of its work →
                                                                     {"re","repositories":[{"id","name","folder","branch"?,
                                                                     "files"?,"add"?,"del"?,"pull"?:{"url","repo","number",
                                                                     "title"?,"state"?}}]}: from the files its first turn
                                                                     there found to those its last one left, as far back as
                                                                     they are kept; `branch` the one checked out now
    {"key","do":"compact"|"clear"|"form","form":"terminal|chat"}     compact and clear are refused while the form is
                                                                     terminal: bring the chat back first; the form
                                                                     changes only while nothing runs, unless `can` has
                                                                     "terminal"; a compact may carry "words" (0.29):
                                                                     what Claude Code is to keep, and Pi (0.38).
                                                                     Back in the chat
                                                                     (0.29) it holds the conversation its Terminal
                                                                     held: where one was begun or taken up there, a
                                                                     note `note-…` "A new conversation began in the
                                                                     Terminal.", its items from the start and its
                                                                     `session`; the one before stays to resume.
                                                                     Claude Code's own record of that very process,
                                                                     read each second while it runs, counts as its
                                                                     report does: where they differ, the later by its
                                                                     own time; the same conversation only where the
                                                                     record says so, and none where it left it to the
                                                                     background. Where
                                                                     nothing tells, a note `untold-…` says so for that
                                                                     return and the chat goes on at no reset; an
                                                                     answer within a minute still takes the other up
                                                                     while no message went since. While the chat's
                                                                     agent still works in the one before, it goes on
                                                                     in the other once quiet, and what is sent waits
                                                                     with `held` saying so. Against a Core of before,
                                                                     the note `untold-earlier` says so once. While the
                                                                     form is terminal, a panel's request the agent's
                                                                     own program would answer is refused: bring the
                                                                     chat back first
    {"key","do":"rewind","id":MESSAGE,"files"?:true,"all"?:true}     (0.29, where `can` has "rewind") back to before a
                                                                     message that began a turn: it and all after it go
                                                                     (`gone`), the agent goes back too (Claude Code from
                                                                     the record before it, Codex with `thread/rollback`,
                                                                     Pi, since 0.38, as the next message goes),
                                                                     and → {"re","ok":true,"text","files"} the message's
                                                                     words and files, for the field. With `files`, the
                                                                     folder's files first go back to the turn's
                                                                     `before`, what stood there kept as a checkpoint
                                                                     first; Git is asked all it must be before the
                                                                     first file changes (an error then: nothing
                                                                     changed). A file not kept then or now, one the
                                                                     ignore rules of then or of now ignore, one below a
                                                                     link or a file where a folder was, one a sparse
                                                                     checkout keeps out, and one that changed
                                                                     meanwhile stays and is named; where the record of
                                                                     then could not name all it left out, so does each
                                                                     file it does not hold; one that
                                                                     cannot be written stays as it was, is named too,
                                                                     and the undo still brings all back; new files left
                                                                     out of either checkpoint stay, and the note says
                                                                     so. Refused while another agent works in the
                                                                     folder, in any Terminal of this computer's
                                                                     Moonship, as its Core tells (the error names it),
                                                                     and where that cannot be told within 2 seconds.
                                                                     If the agent then cannot go back, the files are
                                                                     put back first and the error says how that went.
                                                                     With `all`, those of every repository of the
                                                                     turns that go (`others`): in each or in none, "server
                                                                     could not be taken back: … Nothing was changed."
                                                                     Without it those of the first alone, as a client
                                                                     asks that shows no other, and the note says that
                                                                     the others stay. One that no checkpoint of before
                                                                     is known of stays, and the note says why. In those
                                                                     beside the conversation's own, where other agents
                                                                     work as well, only what the turns that go had
                                                                     changed goes back, file by file, as in a Terminal
                                                                     below: what changed between them or since stays, and
                                                                     is named where a turn had changed it too. One in
                                                                     which none of them changed a file is let be. `undo`
                                                                     brings back what went, and no more. Whatever ends the
                                                                     program in between, the next one has all of the
                                                                     conversation, or has gone back with an `undo` that
                                                                     works, and its agent is where the conversation is
                                                                     (0.62). Where the disk takes none of it, both stay as
                                                                     they were: "Could not keep it on disk."
                                                                     A note `back-…` says what
                                                                     happened, with the action `undo`; refused while it
                                                                     works or asks, or a message is on its way. While
                                                                     the files go back, or come again with `undo`, a
                                                                     `send` is refused, and what is let go else (one that
                                                                     waited, as its turn comes or by `now` or `go`, or a
                                                                     line typed in the chat's Terminal) goes once that is
                                                                     over, as above where it goes on in its Terminal. In
                                                                     a conversation that goes on in
                                                                     its Terminal (0.38) only what the turns that go
                                                                     had changed goes back, file by file: what changed
                                                                     since or between them stays and is named, and so
                                                                     does what changed in one whose files are not all
                                                                     known
                                                                     Since 0.55 it reaches as far as the agent's own
                                                                     program does. One without a `key`, typed in the
                                                                     Terminal while the chat had that form, where `can` has
                                                                     "typed". One sent into a turn (it has a `turn`), where
                                                                     `can` has "midturn": what the agent did before it stays,
                                                                     and so do the files, always, as nobody kept how they
                                                                     were just then; with `files` it is refused. And with
                                                                     `"stop":true`, where `can` has "anytime", also while it
                                                                     works or asks: it is stopped first, as Stop does it,
                                                                     in a chat of its own its program ended where it has
                                                                     not stopped after 3 seconds, and the conversation goes
                                                                     back once it rests; "Claude Code did not stop, so
                                                                     nothing was changed." after 10. A client asks before,
                                                                     and says so there. One that is `unread` is taken back
                                                                     with `drop`, and none goes back over the beginning of
                                                                     another conversation. A Claude Code that runs goes back
                                                                     within its program and keeps its session, and with it
                                                                     what works in the background but for what the messages
                                                                     that go began, which is stopped; one of before that does
                                                                     not know how, one that cannot, behind a compaction, and
                                                                     one that does not run begin again from the record before
                                                                     the message, as they did
    {"key","do":"undo"}                                              the last going back, while no message was sent
                                                                     since, nor one that waited went (also the note's
                                                                     `undo`); its files only
                                                                     where each is still as the going back left it: a
                                                                     file changed or made since stays, and a note
                                                                     `undone-…` names those it left as they are
    {"key","do":"continued","chat":CHAT,"ends"?:true}                (0.29) chat CHAT of this computer, begun with `--as
                                                                     continue` from this one, says so: a note
                                                                     `continued-CHAT` names its agent, once. Since 0.52
                                                                     every copy of this one says so as it opens, as it is
                                                                     called otherwise and as it `ends`, and `came`
                                                                     follows. Checked against CHAT's journal; any client
                                                                     may say it
    {"key","do":"kin"}                                               (0.52, where `can` has "kin") the conversation this
                                                                     one began from and those that began from it →
                                                                     {"re","from"?:KIN,"came":[KIN]}, the newest first, at
                                                                     most 60. KIN: {"chat","as":"fork|own|side|continue",
                                                                     "at":ITEM,"agent","name"?,"folder"?,"profile"?,
                                                                     "branch"?,"terminal"?,"when"?,"ended"?,"session"?,
                                                                     "gone"?}: `at` is the answer it goes on from,
                                                                     `terminal` the one here that has it now, `when` it was
                                                                     used last. One that `ended` opens again by `agent` and
                                                                     `session` (`moonship projects resume`); of one that is
                                                                     `gone` its agent has no record any more. One in which
                                                                     nothing was said is told only while it is open, and
                                                                     kept for no more than a day after that
    {"key","do":"brief","since"?:true,"of"?:CHAT}                    (0.52, where `can` has "brief") what was said in it, in
                                                                     words for another agent, as `--as continue` gives them
                                                                     along → {"re","text","turns","name","branch"?}:
                                                                     Markdown of at most 48 KB, of how many messages of the
                                                                     person's, and what the conversation is called. With
                                                                     `since`, of a copy: what was said in it since it began,
                                                                     for the one it is a copy of. `of` names one of `came`,
                                                                     which may be closed. Nothing is sent by it: a client
                                                                     puts the words in a field. `last` (0.53) is
                                                                     {"answer","ran"?,"well"?}: what the agent said after its
                                                                     last step, up to 4 KB, and how the tests and checks ended that ran
                                                                     last, in words, with whether they passed
    {"key","do":"export","as":"page|markdown","from":0,              (0.52, where `can` has "export") all of it as one file
     "stamp"?:STAMP,"thoughts"?:true}                                for a person → {"re","name","type","bytes","stamp",
                                                                     "from","data":BASE64}, in pieces as `picture`: the next
                                                                     is asked for with `from` where the last ended and with
                                                                     its `stamp`, within a minute. A page is HTML with its
                                                                     pictures in it and no script, which asks for nothing.
                                                                     What was done is folded under what was said, as a chat
                                                                     shows it, its thoughts only where they were asked for;
                                                                     a home is `~` in it, and a key that was typed or
                                                                     printed is hidden
    {"key","do":"fork-check","at":ITEM,"as"?:"side"}                 (0.29, where `can` has "fork-check") whether a
                                                                     chat can begin as a copy of this one after ITEM,
                                                                     as `--from` would begin it with the same agent:
                                                                     asked before its tab opens, so that one that
                                                                     cannot opens none and the error says why. Claude
                                                                     Code's answer is looked up where it stands: after
                                                                     a going back, in the conversation the copy not
                                                                     made yet comes from (the head's `fork`), else in
                                                                     any the journal names that has the record of the
                                                                     message after it (a message typed in the Terminal
                                                                     by `u-RECORD`). Pi's (0.38) by the row of its
                                                                     file that turn or the message after it is named
                                                                     by (`t-ROW`, `u-ROW`), or, for a turn of a chat's
                                                                     own, by when it ran

The agent's own panels (0.29). Each is asked only where `can` has its word ("status" in every chat; "memory" and "rules"
for Claude Code and Codex; "agents" for every agent that keeps its sub-agents in files, which are all but Pi and Cline,
since 0.38, and for Claude Code alone before; "mcp", "context", "shell", "background", "thinking", "review" where the
agent has them; "servers", since 0.40, for every agent that tells a chat no state of its MCP servers); an older program
answers that it does not know the request, and a client leaves the panel out. These answers may come after others: by
their key, once the agent or a look at its files has answered, within 20 seconds, else "Claude Code did not answer. Try
again." (the agent's name) or "The files did not answer in time. Try again." One that hangs is not begun a second time
beside itself: the next is told so at once. A look is read anew each time; a change counts once for its key. The window
names the panels in a chat's "…", under Agent, and in its View menu: Status, Context, MCP Servers, Instructions
("memory"), Allowed Commands ("rules"), Sub-agents ("agents"), To-dos, Review….

What fills a conversation is told by Claude Code alone, by kind: "context", in a chat of its own and, while Moonship's
mod is there (0.38), in its Terminal. An agent that tells how full it is and not what fills it has "room" (0.38) in place
of it, never both: Codex, Pi, OpenCode, Gemini CLI, Qwen Code and Kimi in a chat, Codex and Antigravity in their
Terminals, Pi in its Terminal while Moonship's extension is there, and any other once it told its total, as a Claude Code
in its Terminal without the mod once it compacted by itself. A chat over ACP whose turn ended without one has the word no
longer until it does. A client shows the total from the state (`context`, `usage`) and says what is not told, "Codex says
how full it is, not what fills it.", and of a Claude Code that `follows` "Without Moonship's mod Claude Code says how
full it is here, not what fills it.": no kind is made up. Without either word the panel is not offered. The word may come
and go, so it is read from every state.

The MCP servers of a chat's agent are looked at alike with "mcp" and with "servers" (0.40), never both. Claude Code in a
chat of its own and Codex tell how each server stands: "mcp". So does a Claude Code in its Terminal with Moonship's mod
since 0.53, where one is turned on, off or connected again between two turns; signing in is its Terminal's, `/mcp`, as the
server's `why` says. Without the mod it and every other agent tell
nothing: "servers". Their rows come from the list of the computer that has the chat (Settings › MCP Servers) and from the
agent's own settings, and have no `state`, which an earlier client would take for a failed one: it does not know the word
and leaves the panel out, as before. No answer has a value of a server, its command or its address.

Until the chat has said what it can, a line over the field says "Reading the
conversation…", and a panel asked for meanwhile waits for it.

    {"key","do":"look","at":"status"}                                → {"re","agent","version"?,"email"?,"plan"?,"folder",
                                                                     "place","branch"?,"session"?,"model"?,"effort"?,
                                                                     "mode"?,"profile"?}: `place` is the folder from home
                                                                     with ~; "status" is in every chat's `can`
    {"key","do":"look","at":"context"}                               → {"re","used","of","compacts"?,"kinds":[{"name",
                                                                     "tokens","later"?}],"files"?:[{"path","shown",
                                                                     "tokens","link"?}]}: what fills it by kind, as
                                                                     Claude Code counts it; `later`: loaded when it is
                                                                     used; `link`: below. `compacts` is where it compacts
                                                                     by itself, a little before a size, and beside it
                                                                     stand since 0.52 the `sizes` ([150000,200000,…]) one
                                                                     may choose for the model, with the `size` that was
                                                                     chosen, none where Claude Code goes by the model:
                                                                     `/autocompact 300k` or `/autocompact auto`, sent as a
                                                                     message, counts at once. Or `variable`, the name of
                                                                     the one that says it instead, which no choice changes;
                                                                     neither from a Claude Code that does not tell. With
                                                                     "room": {"re","used"?,
                                                                     "of"?,"usage"?}, as the state has them now, no
                                                                     `kinds` and nothing where none was told yet; the
                                                                     agent is not asked and not started for it
    {"key","do":"look","at":"mcp"}                                   → {"re","servers":[{"name","state":"on|off|signin|
                                                                     starting|failed|ready","where"?,"why"?,"version"?,
                                                                     "tools":[{"name","about"}],"can":["toggle",
                                                                     "reconnect","signin"]}]}
                                                                     Since 0.40 a server has as well: `list`: true of one
                                                                     of the computer's list, "Your list" (its `where` stays
                                                                     "dynamic"); `from` "message|start|chat": it is there,
                                                                     or is as the list has it now, from the next message,
                                                                     once Moonship starts the agent's program again (typed
                                                                     in a shell, it has its own servers only), or in a new
                                                                     chat; `until`, the same three: it is off or out of the
                                                                     list, and goes then. And beside `servers`: `soon`:
                                                                     those of the list the chat has not yet, with "mcp",
                                                                     without a state; `tells` with "servers": what the
                                                                     agent's own program shows their state by in its
                                                                     Terminal, "/mcp|/mcps", or "" for nowhere; `commands`:
                                                                     true where the agent takes no address and one was left
                                                                     out; `none`: why it has none of the list; `problem`:
                                                                     why the list does not read
    {"key","do":"mcp","server","act":"on|off|reconnect"}             → the servers as `look` gives them, after the change
    {"key","do":"mcp","server","act":"signin"}                       → {"re","url"?,"waits","finish"?}: the page to sign in
                                                                     on; `waits`: the agent waits for the browser, or for
                                                                     the address it ends on; `finish` (0.40): that address
                                                                     is taken by `finish`, of Claude Code without the word
                                                                     as well. `returns` (0.54) is where the sign-in comes
                                                                     back to, as `http://localhost:54545/callback`: a client
                                                                     on another device opens `url` in a view of its own
                                                                     and, as that goes to an address that begins with
                                                                     `returns`, does not load it but gives it whole to
                                                                     `finish`
    {"key","do":"mcp","server","act":"finish","address"}             → the servers, once signed in
    {"key","do":"look","at":"memory"}                                → {"re","files":[{"path","shown","kind","about",
                                                                     "there","lines"?,"link"?}],"targets":[{"path","shown",
                                                                     "name"}]} in the order the agent reads them; `link`:
                                                                     the file is a link out of the folder it is listed
                                                                     from, and this is where it leads ("" for nowhere): a
                                                                     client shows it as a link and does not open it on a
                                                                     press. One that is `there` without `lines` is not
                                                                     read here, and `about` says why (0.62): over 2 MB, or
                                                                     it cannot be read now
    {"key","do":"remember","file","text"}                            → the memory files, with "added": a point added at the
                                                                     end of `file`, which must be one of the targets;
                                                                     refused where that would make it too large to be read
                                                                     here (0.62)
    {"key","do":"look","at":"rules"}                                 → {"re","rules":[{"rule","list":"allow|ask|deny|folder|
                                                                     unread","file","shown","where","fixed"?,"why"?}]}:
                                                                     `unread` with `why`, never changed: a settings file
                                                                     that is not strict JSON, a line of Codex's rules
                                                                     with more than one rule or one not read whole
    {"key","do":"forget","file","list","rule"}                       → the rules, without that one, named by what it says:
                                                                     cut out of the file where it stands, with its comma
                                                                     and the white space that went with it, every other
                                                                     byte as it was; refused, the file untouched, where
                                                                     the rule is written twice in its list

A change (`remember`, `forget`) is made to the file a link leads to, so that the link stays one: one in the agent's own
folder wherever it really is; one in the project only where it really is in the project too, whether a link of its own
or a linked folder on its way leads there (the project is the repository, or the folder where the repository is the home
folder or above it); one above the project within the project its link is in; or a file the panel lists. A link that
leads nowhere or elsewhere is refused, and so is a file this user may not write ("settings.json is read-only, so it was
not changed."). One change to a file at a time; a file another program changed meanwhile is read and changed again. A
file of more than one name (`CLAUDE.md` and `AGENTS.md` as one, hard linked) is written where it is, so that it stays
one file; any other is written beside it and put in its place. What a change left beside a file
(`.<name>.moonship-<pid>-<n>`) goes at the next change to it, once its program has ended or five minutes after.
    {"key","do":"look","at":"agents"}                                → {"re","agents":[{"name","about","kind","path"?,
                                                                     "shown"?,"model"?,"tools"?,"link"?}],"folder",
                                                                     "untold"?,"new"?,"why"?}: the project's, the
                                                                     person's, then the agent's own ("built-in", told by
                                                                     Claude Code alone), as the agent's own folders have
                                                                     them (0.38): what is in no file is not listed.
                                                                     `folder` is where a new one goes. "untold":true:
                                                                     the agent does not say which work now, so that none
                                                                     at work is not that none works. "new":false: where
                                                                     a new one would go is not sure (Antigravity), and a
                                                                     client offers none; or none is made there, and
                                                                     `why` says it: a folder of the project's that is a
                                                                     link out of it is listed by what stands in it
                                                                     alone, and nothing is written through it. A link to
                                                                     the main checkout, as Moonship puts one into a
                                                                     workspace, stays in the project. The person's own
                                                                     folders may be links
    {"key","do":"new-agent"}                                         → the sub-agents with "made": a new file in that
                                                                     folder, `.claude/agents` or `.codex/agents`, in
                                                                     the form the agent reads
    {"key","do":"look","at":"review"}                                → {"re","git","on"?,"branches"?,"commits"?:[{"sha",
                                                                     "title"}],"changed"?}
    {"key","do":"review","target":"changes|branch|commit|custom","branch"?,"sha"?,"title"?,"instructions"?}
                                                                     Codex reviews it; what it finds comes as items
    {"key","do":"shell","command"}                                   the line runs in the chat's folder as the agent's own
                                                                     `!` runs it, and the agent is told it: a `step` item
                                                                     with "verb":"run","by":"you"; Claude Code takes the
                                                                     line and its output with the next message, as Pi
                                                                     does. A message is never run, for any agent. A client
                                                                     sends it only for one line whose `!` the person
                                                                     typed into the empty field; a text with a line
                                                                     break, or one pasted, quoted or brought back, is
                                                                     sent as words
    {"key","do":"shell","stop":true}                                 stops the line that runs
    {"key","do":"background"}                                        the command the agent runs now goes on in the
                                                                     background (Claude Code): since 0.51 also in its
                                                                     first three seconds, the answer to this then comes
                                                                     once Claude Code could put it there
    {"key","do":"option","id":"thinking","value":"on|off"}           Claude Code thinks before it answers, or not; kept in
                                                                     the head as `thinking`
    {"key","do":"option","id":"fast","value":"on|off"}               the same model answers sooner and costs more (0.51),
                                                                     where the model has it: "Fast Mode" of Claude Code
                                                                     and of Codex. A note says why where it was asked
                                                                     for and not given
    {"key","do":"option","id":"ultracode","value":"on|off"}          Claude works with many agents by itself (0.51), where
                                                                     Claude Code has it for the model. Both are switches
                                                                     beside the model, `shown` ("Fast", "Ultracode")
                                                                     while on, kept in the head by their names, and hold
                                                                     for this conversation and its copies alone
    {"key","do":"name","text":"Mend the parser"}                     what this conversation is called (0.52), where `can`
                                                                     has "name", which it has once something was said in
                                                                     it. The answer has the `name` it goes by then, at
                                                                     most 120 letters in one line. An agent that keeps
                                                                     names is given it and has it in its own list:
                                                                     Claude Code its own title, in a Terminal by
                                                                     `/rename`, also while an answer runs; Codex and Pi
                                                                     as their own programs do. Refused there, all stays
                                                                     as it was. Of another agent the journal keeps it,
                                                                     `"named":true` in the head, and what that agent
                                                                     calls the conversation later is no other name.
                                                                     A new conversation in the same chat has none
    {"key","do":"name","anew":true,"how"?,"profile"?}                → {"re","name","by":"Claude Code"}: a name made of
                                                                     what was said since the conversation began, by the
                                                                     program that writes commit messages for this person,
                                                                     beside the conversation and with no tool. Nothing
                                                                     goes by it before it is sent back as `text`. `how`
                                                                     is what the person wants of every name, `profile`
                                                                     whose program writes it: without, that of the
                                                                     conversation itself, so that what was said goes to
                                                                     no other account, and for an agent that writes
                                                                     nothing beside a conversation the first here that
                                                                     does. It may take two and a half minutes
    {"key","do":"clear"}                                             also for a chat of Claude Code or Codex of its own
                                                                     (0.29), and of Pi (0.38): a new conversation
                                                                     begins, said by a note;
                                                                     refused while Claude Code runs anything in the
                                                                     background, with what it runs and how to end it, and
                                                                     while a message waits for its files to be kept
                                                                     (0.52), which was sent into the one that is there.
                                                                     A client asks for it only where `can` has no "anew"
                                                                     (0.51): there `/clear` and New Conversation change
                                                                     nothing by themselves. The field says that the next
                                                                     message begins one, with Bring Back beside it, and
                                                                     that message asks for both

A chat begun as a copy of another of this computer, up to the end of a turn (0.29): `chat:AGENT --from CHAT --at ITEM`
(ITEM an answer, or a turn) forks it, the same agent going on from its own copy of the conversation (Claude Code
`--resume --fork-session --resume-session-at`, Codex `thread/fork` with the turns after left out, Pi, since 0.38,
`--fork FILE`); `--as side` makes it a side question, beside the chat (what is said there does not go back); `--as continue` lets any agent go on with it,
told what was said with its first message (a short conversation whole; of a long one the first message and the last turns,
each turn between in a line; with each what it changed, how its tests ended and what the person decided in it, and with one
that was cut off what it had done until then; at most 48 KB, and the files as they are now); `--as own` forks it into a workspace of its own, a new branch
`ms/fork-…` at the turn's commit with its files laid over, in a project with several repositories in each of them, as
`moonship projects create` makes a piece of work; one that is in the project since that turn begins as it is committed. A copy the same agent goes on with has the model and the
effort chosen in that chat, unless its start says others; its mode is that of every new chat (rule 7), not that chat's.
`--draft TEXT` puts words in its field, unsent; `--first TEXT` sends them. Its hello has
`"from":{"chat","at","as","agent","name","session","title"?,"branch"?}`, the last three since 0.52, and `draft` until a
message is sent in it. The two know of each other (0.52): `came`, `kin` and the note `from` above.
A window goes to a copy only while the person is still where they asked for it as the answer to `fork-check` comes. Who
went to another tab, page, computer or window meanwhile stays there: the copy opens all the same and is in the list, a side
question beside its chat (0.42).
Since 0.38 CHAT may be the chat of a conversation that goes on in its Terminal, for each of these. Its id, in the hello,
is one for as long as the agent's program there runs, whichever follower serves it. The new chat's program asks that one
what was said, `{"key","do":"copy","at":ITEM,"from":N}` → `{"re","items":[…],"copy"?:{…}}`: the items from the `from`th on,
at most about 1 MB of them, and with the last ones what the copy begins with. Nothing is typed in the Terminal, and the
agent there may work on.
Pi always copies all of a file, and closes the last line of the one it is given. So the conversation's own is only read:
what is on the way to the answer goes into a file of the new chat's (`chats/CHAT/pi.jsonl`), of which Pi makes its copy as
it starts, and which goes then. The head's `file` is where Pi said that it keeps the chat's conversation.
Antigravity forks nothing: `--as continue` only. The journal's `title` of a copy says where it comes from: "Fork of …",
"Continued: …", and "Side question" until something is said in one, which it is called by since 0.52, "Side: is it safe?".
`moonship chat rewind ID MESSAGE [--files]`, `undo ID` and `turns ID` do the same from a shell outside Moonship. `brief ID
[--since]` prints a brief, and `export ID [--as page|markdown] [--thoughts] [FILE]` writes the file (0.52): under its own
name into the folder it is asked in, never over another, and to standard output for `-`.

What one turn changed is reviewed as Changes reviews a commit (`Review`, tag 45): its source the byte 3 where a commit's
is 2, then the two trees as byte strings (20 bytes each, or 32 where the repository names objects by SHA-256), `base` or `before` and `after`. A host
before 0.29 refuses the request; one whose repository no longer has a tree says "not found".

## Rules that keep trust

1. Nothing is sent twice. `user` items are written before they go out, carry the key as the agent's own message id where it
   has one, and are `sent` only when the agent echoes or starts them. Lost in between: `unsure`, with "Send Again". A
   message waits until the agent before is proven gone.
   What a person asks is done once it is on the disk, and answered then (0.62; before, a message alone): a `send`, and
   each change of what waits, that the disk does not take is the request's error, "Could not keep it on disk.", with
   everything as it was. Whoever sent the words has them still, and the same request does it once there is room. So a draft
   is spent, a copy beside a Terminal goes, and an answer that has words with it is given only once those words are kept.
   One that waited and cannot be kept as it is to go waits on, the queue held: "The next message could not be kept on disk."
2. An answer counts once, whoever gives it. Cards stay as a line: "Allowed cargo bench · you, on the iPhone".
3. However a turn ends (done, stopped, failed, lost), every open step and stream in it ends with it, a step as `stopped`
   (0.51: also where the turn failed, of which the step at work knew nothing), and so does every card of a turn that did
   not end done. A card still open when the turn is done belongs to work in the background: it
   stays, the chat says it waits, and it is answered like any other; it goes when the agent cancels it or ends. Steps in
   the background and what is inside them go on past their turn, a card in one as well when the turn is stopped (0.38):
   they end when the agent says how, or with its process.
4. After a failed turn the queue is held, until a later turn ends well or a person sends what waits.
5. An "always" answer is given only where the agent itself offers one, in its words, and for this conversation where it
   has that: never written to the person's settings files unless the choice says so.
6. Approval never by Return alone, and a card that appears while someone types takes no key for 1.5 seconds.
7. Modes are the agent's. A new chat starts in the mode of the person's own settings for that agent.
8. A lost agent is said, with what is known. After a crash the open turn is finished from the agent's own transcript where
   there is one; otherwise it ends as `unknown`.
