<!-- Safari works out each picture of a moving AVIF anew from the last whole one on, and is too slow for a long one. So Safari (the only one that knows inverted-colors) gets one of its own, with a whole picture every sixth, and a telephone gets upright ones. What knows no AVIF at all shows a picture that stands still. The addresses are whole ones: not everything that shows this page completes them. -->
<p align="center">
  <a href="https://bgnresearch.com/moonship/#film">
    <picture>
      <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/top-up-safari.avif">
      <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/top-up.avif">
      <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/top-safari.avif">
      <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/top.avif">
      <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/top.webp" width="100%" alt="Moonship’s window stands over a calm sea at night, before a huge moon. The window breaks like glass, and the agent’s words go on. A wall of text falls into the sea, and bars grow out of a chat. A handle draws the night over a bright day. Towers grow out of a telephone. At the end the name stands in the water: One chat. Whatever happens.">
    </picture>
  </a>
</p>

<h1 align="center">Moonship</h1>

<p align="center">
  <b>All your coding agents in one window.</b><br>
  Claude Code, Codex, OpenCode, Pi, Antigravity and Gemini CLI.<br>
  On your Mac, on Linux, on every computer you connect and on your phone.
</p>

<p align="center">
  <a href="https://github.com/burakgon/moonship/releases/latest/download/Moonship.dmg"><b>Download for macOS</b></a>
  &nbsp;·&nbsp;
  <a href="docs/linux.md"><b>Install on Linux</b></a>
  &nbsp;·&nbsp;
  <a href="https://bgnresearch.com/moonship/#film"><b>Watch the film</b></a>
  &nbsp;·&nbsp;
  <a href="CHANGELOG.md">What’s new</a>
</p>

<p align="center">
  Free and open source. No account. No telemetry.
</p>

## Agents that ask each other

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/argue-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/argue-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/argue-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/argue.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/argue.webp" width="100%" alt="Night, a calm sea, a huge moon. Claude is sure that the database is slow, and asks three other agents. Their windows land on the water. Codex says no. Pi says no. So does Gemini. Claude looks again, all three say yes, and it mends what was really wrong.">
</picture>

Tell Claude to ask the others. Codex, Pi and Gemini answer, each in a chat of its own under yours and on its own plan, and you can read every word they said. In a terminal it is one line: `moonship ask codex "Which edge case did I miss?"` [Commands and MCP](docs/agent-tools.md)

## Plan used up? Keep going

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/limit-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/limit-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/limit-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/limit.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/limit.webp" width="100%" alt="The lights of the night go out: the weekly limit is used up. Continue as Work is pressed, the window turns round, and the same conversation goes on under another account.">
</picture>

Have two accounts of one agent, or five, and see what each plan has left. When a Claude Code plan runs out, the whole conversation goes on under another account with one press. Or it waits for the reset, and goes on by itself.

## Kill it. Nothing dies

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/kill-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/kill-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/kill-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/kill.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/kill.webp" width="100%" alt="Somebody types kill -9 and the number of the window. It breaks like glass and falls into the sea, and the agent’s words go on in the moonlight, until a new window comes back round them.">
</picture>

The window only shows your agents. They run in a small process of their own that holds them and does nothing else.

| What happens | Your agents and programs |
|---|---|
| You quit Moonship, or force it to quit | go on |
| `kill -9`, on the window or on the engine | go on, and every screen is as it was |
| Moonship updates itself | go on as the same processes |
| The connection to another computer breaks | go on there |
| The computer restarts, or its power goes out | Tabs, folders and conversations come back. A turn that ran is cut |

Each line is a test, and `tools/survives.sh` runs them on your computer. [What survives, and what does not](docs/survives.md)

## Move a chat to another computer

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/move-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/move-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/move-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/move.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/move.webp" width="100%" alt="A laptop has 4 % left. The conversation lifts off its screen and flies over the sea to a large display under the moon, and the laptop sinks.">
</picture>

**Continue on studio…** takes a conversation with Claude Code there with everything it knows, and its code too, also what you have not committed.

## Leave your desk

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/phone-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/phone-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/phone-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/phone.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/phone.webp" width="100%" alt="An agent asks whether it should put the shop live. A telephone rises out of the water with the same conversation, Now is chosen and Answer is pressed, and a light runs over the sea to the computer.">
</picture>

The same chats, live on your iPhone, iPad or Android phone. Answer a question on the train, read the diff, push, start the next thing. Sign in to Tailscale in the app and it works from anywhere, without a VPN.

## Answers, not essays

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/answers-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/answers-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/answers-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/answers.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/answers.webp" width="100%" alt="Another wall of text? It rises out of the sea, falls over and breaks into letters. Ask why: the bars of a chart grow out of the window into the night. Ask where: a globe comes out and hangs beside the moon, and a hand turns it. Ask for dark mode: the handle on a page draws the night over a bright day.">
</picture>

Ask to be shown, and an agent answers with a page: a chart you point at, a globe you turn, a table you sort, a screen you try. It stands inside the chat, on your phone too, and everything on it can be pressed. [Try a few in your browser](https://bgnresearch.com/moonship/#live)

## Take it back

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/back-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/back-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/back-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/back.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/back.webp" width="100%" alt="Make the pay button pop, somebody writes, and the agent rewrites the whole app in Rust. A storm of code stands round the window. Edit from Here is pressed, and the storm goes back to where it came from.">
</picture>

Edit any message and go on from there, also while the agent works. The files go back too, if you tick that. Undo brings everything back.

## One sentence. Every computer

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/connect-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/connect-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/connect-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/connect.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/connect.webp" width="100%" alt="Connect studio, pc and my iPhone, somebody writes. Two displays and a telephone rise out of the sea, and lines of light run between all of them.">
</picture>

Tell an agent “Connect studio, pc and my iPhone”, and press Allow. The work of all your computers stands in one list, and your phone reaches every one of them. It goes over the SSH you have, and no server of ours is in between.

## One task. Four agents

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/race-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/race-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/race-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/race.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/race.webp" width="100%" alt="Two windows are the sails of two boats. They race over the sea at night, one with Claude Code and one with Codex, and at the finish both answers lie side by side.">
</picture>

Give the same words to up to four agents, each on a branch of its own. Compare what came out, keep the best one, and the others go.

## See who needs you

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/need-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/need-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/need-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/need.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/need.webp" width="100%" alt="Twelve windows lie on the sea like a fleet, with blue lights on their masts. Three turn amber. Two keys lead from one to the next, each gets its answer, and all the lights are blue again.">
</picture>

One list has every agent on every computer. Blue is at work, amber waits for you, with its question under its name. **⌘J** takes you to the next one that waits, and **⌘Return** lets it go on. [The list](docs/tour.md#see-who-needs-you)

## And then

<table>
<tr><td width="210"><b>Chat or terminal</b></td><td>The same conversation both ways. Change over whenever you like, also in the middle of an answer. <a href="docs/tour.md#as-a-chat-or-in-a-terminal">Chats</a></td></tr>
<tr><td width="210"><b>Review it and ship it</b></td><td>Diffs with notes on their lines for the agent, commits, the pull request with its checks and threads, and Merge. <a href="docs/tour.md#review-it-and-ship-it">Review</a></td></tr>
<tr><td width="210"><b>Tests told straight</b></td><td>“42 tests passed” is read from the commands themselves, never from what the agent says.</td></tr>
<tr><td width="210"><b>Keys stay out of the chat</b></td><td>An agent that needs a token asks on a private card. The chat keeps only its name.</td></tr>
<tr><td width="210"><b>A browser for you and them</b></td><td>Chromium beside the terminal. Point at an element on your site and say what should change. <a href="docs/browser.md">Browser</a></td></tr>
<tr><td width="210"><b>MCP servers, written once</b></td><td>Every agent on the computer has them, with a switch for each. <a href="docs/agents.md#mcp-servers-for-every-agent">MCP</a></td></tr>
<tr><td width="210"><b>Say it</b></td><td>Dictate with a Whisper model on your own computer.</td></tr>
<tr><td width="210"><b>On a clock</b></td><td>The same task every weekday at nine, with every window closed.</td></tr>
<tr><td width="210"><b>Dev, Test, Build</b></td><td>⌘R, and ports of its own for every workspace, so two of them run at once.</td></tr>
<tr><td width="210"><b>Find anything</b></td><td>⌘P looks through projects, conversations, files and commands on all your computers.</td></tr>
<tr><td width="210"><b>Up to date by itself</b></td><td>Moonship and your agents, on every computer, while your programs go on.</td></tr>
</table>

[**All of it, one after the other**](docs/tour.md)

## Performance

Rust, Metal and a terminal engine of its own. A 99 MB log is through in 0.29 s, where Ghostty takes 0.38 and Terminal.app 2.25.<sup>[1](#measured)</sup>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/images/measured-dark.png">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/images/measured-light.png" alt="Output: a 99 MB log in 0.29 s, where Ghostty takes 0.38 and Terminal.app 2.25. Processor for it: 0.40 s, Ghostty 1.12, Terminal.app 2.63. Memory with one terminal: 56 MB, Ghostty 264, Terminal.app 59. With twenty: 58 MB, Ghostty 441, Terminal.app 345. At rest with twenty terminals: 0.002% of a core, Ghostty 0.31%, Terminal.app 0.003%. Size: 3.5 MB, Ghostty 67, Terminal.app 7.6. Updates: 21 of 21 programs still running after Moonship's, none after Ghostty's or Terminal.app's.">
</picture>

The engine is some 9,600 lines of Rust that forbid `unsafe` code. Given the same bytes as Ghostty’s own, it was the faster one on each of nine kinds of output:<sup>[2](#engine)</sup>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/images/engine-dark.png">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/images/engine-light.png" alt="Moonship's engine against libghostty-vt 1.1.0, in MB/s. Plain text: 7,188 against 2,894, 2.5× as fast. Chinese and Japanese: 3,384 against 1,427, 2.4×. Emoji, flags and accents: 495 against 216, 2.3×. Box drawing: 3,940 against 1,828, 2.2×. A log mixing them all: 1,245 against 733, 1.7×. A row redrawn in place: 2,296 against 1,480, 1.6×. Turkish: 1,372 against 934, 1.5×. Color and bold: 690 against 532, 1.3×. The mixed log, 4 KiB a write: 933 against 736, 1.3×.">
</picture>

[More about the engine](docs/tour.md#its-own-terminal-engine) · [Every reading, and how to take it](docs/benchmarks/README.md)

## Get it

<table>
<tr><td width="210"><b>Mac</b></td><td>macOS 26 or later on Apple silicon. <a href="https://github.com/burakgon/moonship/releases/latest/download/Moonship.dmg">Download</a>, open, drag it to Applications.</td></tr>
<tr><td width="210"><b>Linux</b></td><td>x86-64, Wayland or X11. <a href="docs/linux.md">Install</a></td></tr>
<tr><td width="210"><b>iPhone and iPad</b></td><td>You build the app from source for now. <a href="mobile/README.md">How</a> · <a href="mobile/KULLANIM.md">Türkçe</a></td></tr>
<tr><td width="210"><b>Android</b></td><td>You build the app from source for now. <a href="android/README.md">How</a></td></tr>
<tr><td width="210"><b>Your other computers</b></td><td><a href="docs/bridges.md">Add one</a> by its SSH address. A press puts Moonship on it, and that is all it needs.</td></tr>
</table>

The Welcome page finds the agents you have and whether they are signed in, installs a missing one with its makers’ own line, and takes over your Ghostty or iTerm2 look. Moonship signs in nowhere for you: your agents use your own plans, as they do in a terminal.

## Build it yourself

On Linux, see the [package, build and test instructions](docs/linux.md). On macOS, use Rust and Xcode, whose `actool` makes the icon.

```sh
cargo build --release
sh tools/bundle.sh target/release/moonship target    # target/Moonship.app
```

The first build downloads the pinned Chromium Embedded Framework and checks its SHA-256. [Signing, tests and the rest](docs/tour.md#build-it-yourself)

How Moonship works, and why, is in [GLOSSARY.md](GLOSSARY.md) and [docs/adr](docs/adr), and what comes next in [docs/roadmap.md](docs/roadmap.md). What you miss belongs in an [issue](https://github.com/burakgon/moonship/issues).

<a id="measured"></a><sup>1</sup> Moonship 0.1.5, before Chromium was part of the app, beside Ghostty 1.4.0 and Terminal.app 2.15 on an Apple M5 Max with macOS 27, in December 2026. Size and memory are of that version alone: today’s app takes about 340 MiB on disk. [How it was measured](docs/tour.md#measured)

<a id="engine"></a><sup>2</sup> The engine of Moonship 0.1.5 and libghostty-vt 1.1.0 on the same Mac, without window, pseudo-terminal or drawing. [How it was measured](docs/tour.md#engine)

## License

Copyright © 2026 BGN Research. [GNU Affero General Public License v3.0 only](LICENSE). Companies that cannot accept its terms can buy a commercial license from BGN Research, with no per-seat pricing and no activation. Contributions are welcome under a Contributor License Agreement: [CONTRIBUTING.md](CONTRIBUTING.md).
