# What a log-out of a Mac leaves behind is begun anew, at a press

Moonship's Keeper and Core live on past the window on purpose (ADR-0005), and so past the end of a login: a log-out closes every program with a window and leaves the two running. Whoever logged in again and opened Moonship found every Terminal as it had been, and in each a program that nobody knew. `id -un` said `501`, ssh "No user exists for uid 501", Git and `gh` could not sign in, and no signing identity was found. Quitting and opening the window mended nothing, since the window finds the Core that runs. The links to other computers had stayed behind in the same way and tried for ever with an ssh that has no account, and so had the server that a person's Codex share (ADR-0023), which runs the commands of every Codex conversation.

A login, to Moonship, is the number that macOS gives each: the audit session. A process keeps the one it was born with through every exec, and so through every Handoff.

From 0.38 the window notices it, and mends what it can without losing anything unsaid:

- **The window compares its own login with the Core's as it starts**, for this Mac alone. macOS tells the number of any process of the same person, so an older Core needs to say nothing and the protocol stays as it is. Only a window that is itself in a login at the screen speaks.
- **It asks, and says what ends**: the programs and the agents at work by name, and where something was typed to an agent in its Terminal and not sent, as far as Moonship reads its screen (Claude Code's, Codex's and Pi's). It promises what a Restore brings and no more: the tabs, and the conversations of the agents that told how to open them again. What does not come back it names too: the conversation of an agent that told no such way, or whose folder is gone, the tab of a temp project, tabs with files, changes or web pages, which are the window's own, and the text in the Terminals. **Later** leaves a row at the foot of the list that leads to the same question. It comes by itself once for each start of the window.
- **Start Again goes the way of an update's restart**, and waits for edits and drafts as that does. What was written for a commit, or for a pull request that is not open yet, is kept for the next window, as the words of new work are, and holds nothing up. The window quits. A helper of its own ends the Core and the Keeper as `moonship shutdown` does, waits until both are gone and opens the App, whose new Keeper takes up the kept layout. A helper that is killed leaves the layout whole, and it is never taken up twice, as it says whose it is (ADR-0002). Where the Core does not end, the App opens all the same and the question is there again, with the reason.
- **A Core that holds no Terminal gives way at once**, unasked: there is nothing to lose.
- **No Core begins in a login that has ended.** A command in a Terminal there would leave the next one behind again; it says to open Moonship instead.
- **A link that another login left behind is ended and connected anew as the window starts**, unasked: what runs over there goes on. One the person disconnected stays so. A link whose own login has ended says so and ends, instead of trying for ever.
- **Codex begins its own server anew, at Codex's own command** (`codex app-server daemon restart`), and only while no turn runs there, no question stands and no command was left running. The window looks as it starts, before it brings Terminals back, and once a minute after that, as Codex's updates begin a server in the login its updater is of; a chat looks before it joins. The new server is given what the first Terminal gave the old one of Moonship, and the environment of the login it is in for the rest. A turn that begins in the moment between the look and the command goes on to its end: Codex's command would cut it after a minute, and is ended long before.

## Considered options

- **Move the Keeper into the new login**, as a Handoff moves it to a new version: a Handoff keeps the process, and with it the login. And the Keeper is not what needs the account. The programs in the Terminals do, and each of them would stay where it was begun, with nothing that says so any more.
- **End Moonship at the log-out**: a night's work would end with it, also where macOS ended the login by itself. What runs goes on, unless something in it needs the account.
- **Start again without asking**: right for a link, and for a Core with nothing in it. In any other an agent may be at work, on what needs no account.
- **Say it in every Terminal, or give each new Terminal to a second Keeper in the new login**: two Keepers with one layout, and a person who has to know which Terminal is which.
- **Ask, once, with one press that mends it** (chosen).

## Consequences

- Measured on macOS 27.3. After a login had ended, the Keeper, three links and Codex's server all told the login of before (100020), the new window and its Keeper 136016. A job of launchd's in the person's background session, as over SSH, got one of its own (100051); one in the session at the screen, where `launchd.rs` starts a Keeper that is asked for from afar, had 136016 like the window. A shell that Terminal.app starts has the window's too.
- A Core that was started over SSH while nobody was logged in at the Mac is noticed as well. Its account is known there and ssh works, but the login keychain is locked. The question says only what is true of both: that some sign-ins may not work.
- `getpwuid` finds nobody in a login that has ended. That is how a program notices it of itself; it is asked twice, a second apart, before it is believed.
- Measured with Codex 0.177 and 0.179: at rest the restart takes a quarter of a second, its own program in a Terminal connects again by itself and goes on in its conversation, and a chat of its own finds the server again. A chat that follows a Terminal's Codex ends when the server goes, as ever: this is one more reason to do it before Terminals are brought back. Where Codex does not tell what it is at, or has no such command, its server is left as it is.
- Every other agent runs under its Terminal, Antigravity with a server in its own program, and ends with it. Nothing of them is left behind.
- Linux leaves a program its account when its person logs out. Nothing of this is there.
- An app that is not in a bundle, as a development build, does not ask: it cannot open itself anew, just as it cannot update itself. `moonship shutdown` and opening it again does the same.
