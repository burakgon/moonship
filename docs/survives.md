# What you started survives

What becomes of your programs, your chats and your words when something ends under them. Each place in the table is a test that anybody can run:

```sh
tools/survives.sh
```

It builds Moonship's tests, runs these alone, and prints this table with yes or no, the version and the day. It takes minutes, shows no window, needs no agent and no account, and leaves your own Moonship alone. A dash stands where no test shows anything.

Beside the table stands a test by chance. It makes some computers of its own, each in a folder, on which a person opens, names, splits and closes things with names that nobody would think of, and talks with agents; then the engine falls, an update comes, the system shuts down or the power goes, also in the middle of what the person does and again while things come back, and all is compared with what was there before:

```sh
python3 -I tools/test-soak.py target/debug/moonship --seconds 600
```

It takes a Moonship as `cargo build` makes it. That of a release hears nothing of a test, and takes an engine that ends again and again within a minute for one that cannot come up.

With `--damage` one of Moonship’s files is changed by chance too while nothing runs, as by a broken disk. Moonship has to come up all the same, and nothing may be other but what was in that file.

| What happens | Programs and their screens | Chats | Words not sent | A message that waits | Version | Day |
|---|---|---|---|---|---|---|
| You quit Moonship | Go on, their screens as they were | Go on | In the field again | Goes once the agent is free | 0.42.4 | 2026-12-25 |
| Its window is killed | Go on, their screens as they were | Go on; what was sent just then is there once | In the field again | Goes once the agent is free | 0.42.4 | 2026-12-25 |
| You force it to quit, as from the Dock | Go on, their screens as they were | Go on; what was sent just then is there once | In the field again | Goes once the agent is free | 0.42.4 | 2026-12-25 |
| Moonship updates itself | Go on as the same processes; no output is lost or repeated | Go on, and take the new version once they are quiet | In the field again | Goes once the agent is free | 0.42.4 | 2026-12-25 |
| Its engine is killed | Go on; screens and history are rebuilt | Go on; nothing is sent twice | Stay in the field | Goes once the agent is free | 0.42.4 | 2026-12-25 |
| Its background program is killed | End. Tabs, splits and folders come back, agents in their conversations where they can; the text is gone | Come back; a running turn is cut, and nothing starts by itself | In the field again | Held, and goes at Resume | 0.42.4 | 2026-12-25 |
| The computer restarts | End. Tabs, splits and folders come back, agents in their conversations where they can; the text is gone | Come back; a running turn is cut, and nothing starts by itself | In the field again | Held, and goes at Resume | 0.42.4 | 2026-12-25 |
| The power goes out | End. Tabs, splits and folders come back as they were two seconds before; the text is gone | Come back; a running turn is cut, and nothing starts by itself | In the field again | Held, and goes at Resume | 0.42.4 | 2026-12-25 |
| The disk is full | Go on. The last tabs kept stay kept, and the present ones are once there is room | Go on; a message that cannot be kept is not sent, and says so | Stay in the field, which says so | – | 0.42.4 | 2026-12-25 |
| You log out of your Mac and in again | Go on in the login that ended. One press ends them there and brings the tabs back, as after a restart | Come back at that press | In the field again | Held, and goes at Resume | 0.42.4 | 2026-12-25 |
| The connection to another computer breaks | Go on there; a line on its way arrives once | Go on there; nothing said is lost or sent twice | In the field again, and said to be not sent | Waits there | 0.42.4 | 2026-12-25 |

*Words not sent* are those in the field of a chat. What you typed at an agent's own prompt in a Terminal belongs to that agent: it stays as long as the agent runs, and is gone where the programs end.

*A message that waits* in the chat beside an agent's Terminal goes as the table says while that agent runs. Where the programs end, the next chat of the conversation has it again, not sent, with its words, and **Send Again** sends it. One that was just being typed as the power went says that it may have arrived, unless the agent's conversation has it. None is sent twice by itself.

On a full disk a message waits on as it was. What you change about it, and what you send then, is not done, and the chat says that it cannot keep it: your words stay in the field until they are kept.

An agent comes back in its conversation where Moonship knows which one it has: it finds that of Claude Code, Codex and Antigravity, and Pi tells it. A Claude Code that you opened and did not write to yet is there again too, where you [set it up](agents.md#set-your-agents-up), and else a shell in its folder. OpenCode does not, as of its version 2.6.7: its Terminal comes back as a shell in its folder, as any other does, and **Resume a Conversation…** opens its conversation again. [Without a project](projects.md#work-without-a-project) the tab of a shell does not come back, nor does OpenCode’s; its folder stays. An agent that comes back in its conversation does so there too, and where its folder is away it says so and starts in no other.

The tabs of before a restart wait on the disk in a place of their own until each of them is back. What ends in between, a crash, a second restart or the power, costs none of them and brings none back twice. An agent whose folder is away or whose profile was removed comes back asleep in its place and says so, and Return wakes it once that is there again: it never goes on in another folder or through another account. A tab that cannot come back now is named in the notifications with the reason, and is tried again the next time Moonship opens. If the file of your tabs is damaged, all of it that can be read comes back, the notifications say that some may be missing, and the damaged file is kept. Where your tabs cannot be written for more than a few seconds, as in a folder that takes no files, the notifications say so for as long as that lasts.

Your list of projects, with their names, order, repositories and ports, is flushed to the disk before a change counts as made, and so are Moonship’s settings. Each change is read back before it is written, so that the next start has what this one had. Where a disk, another program or an earlier version left one of the list’s files cut short or damaged, or took it away, Moonship goes on with all of it that can be read and with the copy it flushed last, keeps the files as they were beside it, and says so once in the notifications. One entry that cannot be read costs no other. Where the list cannot be read at all, as while the disk it is on is not there yet, Moonship writes nothing over it, says why, asks for it again by itself and has your projects again once it can. If that does not help, New Work offers to go on with the last copy or with a new list, and keeps the old file. [How to go back to one](projects.md#storage-and-compatibility).

What a window keeps for you is held to the same: the words of new work, what you typed in a file and did not save, your notes on lines, the views you saved of pull requests, the windows and tabs that stood open, which drawers of the list you shut, and the profiles of the browser. Each is replaced as a whole. What cannot be read in one costs no more than itself, and where something would be lost with it the file stays beside the new one, with `.aside-1` behind its name. A file that cannot be read at all is not written over, and is asked for again. Where the disk does not take what you type, that is said where you type it, for as long as it is so.

Moonship runs as you alone. Started with `sudo` in your home it refuses: what it wrote there would be root’s, and your own Moonship could not open it any more. Where an earlier version left such files, it says so, with the command that gives them back to you. Where something else stands in the place of a file of its own, as a folder or a link that leads nowhere, that is kept beside it under another name, and every other file is kept as ever. A link of your own in the place of its whole folder stays: where the disk it leads to comes only after the start, Moonship waits for it and begins nothing in its place.

Before an update takes over what runs, it is asked whether it begins on this computer and whether it can read all that Moonship keeps for you: your projects, tabs, settings and notifications. Where it cannot, nothing changes. Moonship goes on as the version it is, and says why, with the name of the file.

Where its engine does not come up, as after an update that does not run on this computer, Moonship goes another way by itself. After three times it begins without the names, the order and the splits of your tabs, and after three more it goes on as the version before, where that still stands beside the new one, with all of them again. They are missing only where Moonship came up without them: a notification then says so, and where they are kept. Another one says which version could not start, and that one does not come again by itself. Where nothing helps, it is tried every half a minute. Your programs run on all the while, each in its project.

Moonship may be moved while it runs, as from Downloads into Applications. What it starts next comes from its new place, and so does what an update puts there; once you open it there, all of it goes on from there. Where it was deleted, your programs run on, and the next Moonship that you open takes them over. Of two copies on one computer each has its own updates: installing one leaves the terminals of the other alone.

A Mac clears its temporary files now and then, and Linux does once you have logged out everywhere. Where that takes the folder by which Moonship is found, Moonship makes it again within a second or two, and what you open then finds everything that runs. What is open all the while stays connected.

The files that you may write yourself, `settings` and `profiles` in `~/.config/moonship`, are changed as they are on the disk at that moment, so that what you saved in an editor meanwhile stays, and every other line keeps its bytes. One that is a link into a folder of yours stays a link, and one that can only be read is left alone. While a file cannot be read nothing in it is changed: the settings are those that were read last, and no agent starts in an account that it was not meant for.

So it is with what Moonship keeps beside them: your computers and your phones with what each may do, who gets alerts, your MCP servers, the keys of the services that listen and the folders that you trust. While one of these cannot be read, nobody is let in or put out on a guess, and nothing is written over it. An entry that does not read costs itself alone, and stays where it is.

As a Mac goes down it ends your agents first, and Moonship some seconds after them. The system says so before it ends the first one, and from then on Moonship notes nothing: each agent is back in its conversation after the restart as you left it, and a chat says that the restart cut it off, not that its agent failed.

Where your computer has no terminal left for all of them, as a Mac gives 511 to all programs together, those that have none wait: Moonship says how many and why, an agent sleeps in its place until Return wakes it, and the others come back the next time Moonship opens.

Nothing that was over before rings once more for that it is back. What you had not read yet waits to be read as it did, and is as old as it was. What the restart cut off stands in the list as that, without a sound.

What an agent had at work in the background, its sub-agents and commands, ends with its program, whatever ends that. The chat of Claude Code names each of them, says whether the computer restarted or its Terminal was closed, and **Continue** has it go on with them.

Those that were at work then go on with one press: **Continue 6 Cut-Off Chats** at the foot of the list, of all connected computers together, and in Search. Under it stands what cut them off, and on which computer: *Cut off by a restart on studio*. Each is told to go on where it left off, as **Continue** in its chat does it; where a message of yours waited, that goes. Before that press nothing does. The × leaves them as they are, each with its own Continue, and one that cannot go on says why.

When Moonship updates itself, the version before stays beside the new one until that has come up. One that cannot start on your computer gives its place back: the version before opens again, and the programs in your terminals run on all the while. Where it opens and its window goes on saying that its background program does not answer, quit it and open it again: the third time it is the version before that opens. Where your disk is full or the power goes in the middle of it, a whole Moonship is there, the old one or the new. [More about updates](agents.md#by-themselves-on-every-computer).

An agent you [put to sleep](agents.md#put-to-sleep) sleeps on through all of these, and there the text is not gone: its last screen stands in its Terminal as before, with its history, and Return wakes it in its conversation. Both are kept on the disk while it sleeps. On a full disk an agent is not put to sleep, and Moonship says why.

## When something is wrong behind the window

Moonship’s window opens whatever is wrong behind it, shows what it can and goes on trying. What lasts longer than two seconds stands at the foot of the work in one sentence, and the sentence goes by itself once the cause is gone. Your tabs are there again then, without a press.

| It says | What it is |
|---|---|
| Bringing your tabs back… | They are on their way, and take longer than usual. |
| Your tabs are not back yet: … | Moonship could not bring them back, and says why. It asks again by itself, and at once with **Try Again**. Everything else can be used meanwhile. |
| Moonship’s background program does not answer. | It hangs, or nothing is there that could answer. Where it came up before and hangs now, **Start It Again** ends it and begins another. Your programs run on, and what you typed meanwhile arrives. |
| Moonship’s background program keeps ending. | It is started again each time. |
| Moonship cannot use its folder … | It says which folder and why. In one where others can write, somebody else could answer in Moonship’s place, so it is not used until it is yours alone: `chmod 700` and the path does that. One that others could only look into is set right without a word. |
| Moonship’s background program does not start: … | It says why. |

What you type meanwhile is kept and arrives once, in its order. What cannot wait, as **New Work**, says the same sentence. Where a connection broke just as a tab was asked for, nobody can know whether it opened: Moonship says so and opens no second one.

After ten seconds **Copy Details** copies what somebody who helps you will ask for: the versions, what was tried and what came of it, and the end of Moonship’s log. It goes to your clipboard and nowhere else.

Where the list of projects does not come, or cannot be read, the reason stands at its head with **Try Again**, and what it showed before stays. A list that cannot be read has **Use the Last Copy** and **Start a New List** there too, where either can be done: the file as it was stays beside the new one. A window that has nothing else to show says all of that in its middle, and not that there are no projects yet.

### When Moonship ends as it opens

If Moonship ends by an error while it opens, it opens again by itself. If it ends twice in a row like that, something that it opens with is the cause, and the third time it opens with the list alone: no session in front, no other window, no browser, and no other computer until you look for them. Its middle says so. Nothing is lost by that, and what runs goes on, also for your phones.

Where that one ends as well, something in the list itself is the cause, as a name in letters that your system cannot draw. The next one draws plain letters alone, with a dot for each other sign. The names stay as they are.

Press a session in the list to work in it. **Open as Before** opens Moonship anew with everything, and so does the next time you open it. **Copy Details** copies what Moonship noted as it ended, or where a part of macOS ended it, what macOS noted.

## What is imitated

- **Restarts**: a computer of the test's own, which qemu plays with the kernel and the files of the Linux computer it runs on, ends every program and starts again. Where there is no such computer, the test ends every program and starts Moonship again, and the script says so. How a Mac goes down is another matter: it says so first, then asks some programs to end and waits for them, and ends the rest. The tests do that in the same order. A real one was restarted by hand, in a virtual Mac with its own disk: from the Apple menu, by command and by cutting its power, with Claude Code, Codex and Antigravity at work in it.
- **The power cut**: that computer is ended from outside two seconds after the last change. What it had handed to its disk by then counts as kept: whether a real disk holds what it took is not shown.
- **The full disk**: a small disk of the test's own that is filled to the last byte, in memory on Linux, a disk image on a Mac.
- **The forced quit**: macOS ends with an app all that it began, and a test that let it would end whatever the test runs in. So the test reads what macOS counts to the window, finds the programs and the connections outside, and kills the window. On Linux it checks that systemd is asked for units of their own. By hand it was tried on Linux with a unit made for it, and on a Mac with an app made for it.
- **The log-out**: a test says which login a process is of, and nobody is logged out. By hand it was tried on a Mac with a Moonship that ran in another login than its window.
- **The other computer**: a second Moonship on the same one, with a stand-in for ssh whose process is stopped or killed.
- **The agents**: stand-ins that speak each agent's protocol. No account is used.
