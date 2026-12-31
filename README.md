<!-- Safari works out each picture of a moving AVIF anew from the last whole one on, and is too slow for a long one. So Safari (the only one that knows inverted-colors) gets one of its own, with a whole picture every sixth. A telephone gets square ones (-up), which are as wide as it is and nearly twice as large to look at. What knows no AVIF at all shows a picture that stands still. The addresses are whole ones: not everything that shows this page completes them. -->
<p align="center">
  <a href="https://bgnresearch.com/moonship/#film">
    <picture>
      <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/chart-up-safari.avif">
      <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/chart-up.avif">
      <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/chart-safari.avif">
      <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/chart.avif">
      <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/chart.webp" width="100%" alt="A chat in Moonship. Claude answers with a wall of text. “Show me.” The words come loose, fly out of the window and pour into the bars of a chart, which stand far above it. Then the chart lies in the chat.">
    </picture>
  </a>
</p>

<h1 align="center">Moonship</h1>

<p align="center">
  <b>One chat. Every agent. Every computer.</b><br>
  Claude Code, Codex, OpenCode, Pi, Antigravity and Gemini CLI in one window,<br>
  with all your accounts, on your Mac, on Linux and on your phone.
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

## It draws the answer

Say “show me”, and an agent answers with a page: a chart you point at, a globe you turn, a table you sort, a screen you try. It stands right in the chat, on your phone too, and everything on it can be pressed. [Try a few in your browser](https://bgnresearch.com/moonship/#live)

## Let them argue

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/argue-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/argue-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/argue-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/argue.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/argue.webp" width="100%" alt="“I say it is the database”, Claude says. “No”, says Codex: “The database takes 4 ms.” “No”, says Gemini: “38 prices, 38 requests.” “So one request for all 38?” asks Claude. Yes. Yes. And what they found out stands in the chat.">
</picture>

Tell Claude to ask the others. Codex and Gemini answer, each in a chat of its own under yours and on its own plan, and you can read every word they said. In a terminal it is one line: `moonship ask codex "Which edge case did I miss?"` [Commands and MCP](docs/agent-tools.md)

## Claude to Codex. Same chat

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/switch-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/switch-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/switch-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/switch.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/switch.webp" width="100%" alt="In the menu of a chat with Claude Code somebody presses Go On Here with Codex. The words of the chat wind round Claude’s mark, it bursts, and out of it comes the mark of Codex with the same words. It gives them back to the chat and mends the fault.">
</picture>

**Go On Here with** hands a chat to another agent right in the middle of it. All that was said stays above, the new one is told of it with your next message, and **Undo** gives the chat back. [What the other one knows](docs/agents.md#another-agent-in-the-same-chat)

## Undo the agent

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/undo-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/undo-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/undo-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/undo.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/undo.webp" width="100%" alt="“Make the pay button pop.” The button pops now, says the agent, and I also rewrote the rest of the app in Rust. Rust eats the window. Edit from Here is pressed, all of it flakes off, and the message stands in the field again.">
</picture>

Edit any message and go on from there, also while the agent works. The files go back too, if you tick that. Undo brings everything back.

## Three accounts. One window

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/accounts-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/accounts-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/accounts-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/accounts.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/accounts.webp" width="100%" alt="Personal has 0 % left, and the lights go out in the middle of a line. Continue as Work is pressed, and the line is written to its end. Then three accounts work side by side, each with a ring that shows what is left.">
</picture>

Your own Claude, your employer’s and a client’s, all at work at once, and you see what each plan has left. When one runs out, the whole conversation goes on under another account with one press. Or it waits for the reset, and goes on by itself. [Accounts](docs/agents.md#a-conversation-under-another-account)

## Every computer. One sentence

<picture>
  <source media="(max-width: 700px) and (inverted-colors: none), (max-width: 700px) and (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/computers-up-safari.avif">
  <source media="(max-width: 700px)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/computers-up.avif">
  <source media="(inverted-colors: none), (inverted-colors: inverted)" type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/computers-safari.avif">
  <source type="image/avif" srcset="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/computers.avif">
  <img src="https://raw.githubusercontent.com/burakgon/moonship/main/docs/film/computers.webp" width="100%" alt="One sentence connects two computers and a phone, and lines of light run between them. A conversation flies from a laptop to another computer, line by line, and the laptop falls shut. Ten thousand pointers whirl into the test. “Put it live?” comes to the phone and is answered there, and the last bar of the orders grows out of it to a million.">
</picture>

Tell an agent “Connect office-mac, home-pc and my iPhone”, and press Allow. The work of all your computers stands in one list, and your phone reaches every one of them. They find each other by themselves, encrypted from end to end, and no server of ours is in between.

- **Continue on office-mac…** takes a conversation with Claude Code there with everything it knows, and its code too, also what you have not committed. Shut the laptop.
- **On your iPhone, iPad or Android phone** are the same chats, live. Answer a question on the train, read the diff, push, start the next thing.

[Computers](docs/bridges.md) · [iPhone and iPad](mobile/README.md) · [Android](android/README.md)

## Quit it. They go on

The window only shows your agents. They run in a small process of their own that holds them and does nothing else.

| What happens | Your agents and programs |
|---|---|
| You quit Moonship, or force it to quit | go on |
| `kill -9`, on the window or on the engine | go on, and every screen is as it was |
| Moonship updates itself | go on as the same processes |
| The connection to another computer breaks | go on there |
| The computer restarts, or its power goes out | Tabs, folders and conversations come back. A turn that ran is cut |

Each line is a test, and `tools/survives.sh` runs them on your computer. [What survives, and what does not](docs/survives.md)

## And then

<table>
<tr><td><b>Four agents, one task</b></td><td>Give the same words to up to four agents, each on a branch of its own. Compare what came out and keep the best.</td></tr>
<tr><td><b>See who needs you</b></td><td>One list has every agent on every computer. <b>⌘J</b> takes you to the next one that waits, and <b>⌘Return</b> lets it go on. <a href="docs/tour.md#see-who-needs-you">The list</a></td></tr>
<tr><td><b>Chat or terminal</b></td><td>The same conversation both ways. Change over whenever you like, also in the middle of an answer. <a href="docs/tour.md#as-a-chat-or-in-a-terminal">Chats</a></td></tr>
<tr><td><b>Review it and ship it</b></td><td>Diffs with notes on their lines for the agent, commits, the pull request with its checks and threads, and Merge. <a href="docs/tour.md#review-it-and-ship-it">Review</a></td></tr>
<tr><td><b>Tests told straight</b></td><td>“42 tests passed” is read from the commands themselves, never from what the agent says.</td></tr>
<tr><td><b>Keys stay out of the chat</b></td><td>An agent that needs a token asks on a private card. The chat keeps only its name.</td></tr>
<tr><td><b>A browser for you and them</b></td><td>Chromium in a tab of its own, beside your agent or alone in the window. Point at an element on your site and say what should change. <a href="docs/browser.md">Browser</a></td></tr>
<tr><td><b>Simulators and emulators, live</b></td><td>An iPhone, a Pixel or a watch runs your app beside the agent that writes it. Touch it with the pointer or from your phone, or have the agent try it. <a href="docs/devices.md">Devices</a></td></tr>
<tr><td><b>MCP servers, written once</b></td><td>Every agent on the computer has them, with a switch for each. <a href="docs/agents.md#mcp-servers-for-every-agent">MCP</a></td></tr>
<tr><td><b>Say it</b></td><td>Dictate with a Whisper model on your own computer.</td></tr>
<tr><td><b>On a clock</b></td><td>The same task every weekday at nine, with every window closed.</td></tr>
<tr><td><b>Dev, Test, Build</b></td><td>⌘R, and ports of its own for every workspace, so two of them run at once.</td></tr>
<tr><td><b>Find anything</b></td><td>⌘P looks through projects, conversations, files and commands on all your computers.</td></tr>
<tr><td><b>Up to date by itself</b></td><td>Moonship and your agents, on every computer, while your programs go on.</td></tr>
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
<tr><td><b>Mac</b></td><td>macOS 26 or later on Apple silicon. <a href="https://github.com/burakgon/moonship/releases/latest/download/Moonship.dmg">Download</a>, open, drag it to Applications.</td></tr>
<tr><td><b>Linux</b></td><td>x86-64, Wayland or X11. <a href="docs/linux.md">Install</a></td></tr>
<tr><td><b>iPhone and iPad</b></td><td>You build the app from source for now. <a href="mobile/README.md">How</a> · <a href="mobile/KULLANIM.md">Türkçe</a></td></tr>
<tr><td><b>Android</b></td><td>You build the app from source for now. <a href="android/README.md">How</a></td></tr>
<tr><td><b>Your other computers</b></td><td><a href="docs/bridges.md">Add one</a> by its SSH address. A press puts Moonship on it, and that is all it needs.</td></tr>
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
