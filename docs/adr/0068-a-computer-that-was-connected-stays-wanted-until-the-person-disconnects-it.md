# A computer that was connected stays wanted until the person disconnects it

A link to another computer is a process of its own (ADR-0010), so that it goes on when the window is quit. What a person wanted of a computer was kept nowhere: it was read from what that process had left. It tried again after a break, but one whose first try failed ended for good, and so did one that ssh had once refused. A process that was killed was begun again by nobody. As a window started it began only two kinds: those of a login that had ended (ADR-0052) and those another version of Moonship had begun.

On 25 December 2026 a window was ended with **Force Quit** from the Dock. macOS ends an app that way with its whole coalition, which is every process it began and all that those began, whatever session or process group they are in. The links to three computers ended with it, and each had to be connected by hand.

From 0.42.1 what the person wants is kept, and everything else follows from it:

- **One word beside the profile.** `bridges/.NAME.link` says `connected` from Connect on, and `disconnected` from Disconnect on. It is written before anything is begun or ended, so that whoever looks meanwhile goes by it. Its name begins with a dot, as that of the identity beside it does, and an earlier Moonship passes over both. A computer without the word is wanted where it was connected once and its link's last state does not say that the person ended it: that is what an earlier Moonship leaves. A computer that was only added is not.
- **A wanted link that nobody holds is begun by any window**, as it starts and while it runs, where it looks once a second in any case. The lock of a link decides between two that are begun at once, as before. One whose process ends right away is begun again after 4 seconds, then 8, up to a minute.
- **A wanted link never gives up.** What fails says why, and is tried again: after a tenth of a second, then doubling, up to an eighth of the time it is away and half a minute at most. Where that computer answered and refused, it is two minutes, then five, then ten, as many servers shut out who is refused often. A network that changed and a computer that woke have it tried at once, for one that was refused four times in ten minutes at most. A person who presses is not counted: that is tried now.
- **Two things wait for the person.** Another host key, or another Moonship than the one that was pinned: whether that is the same computer nobody else can say. It is tried once more where this computer came to another network, as a café's router can answer at the address one has at home. And a profile that cannot be read; the other computers go on without it.
- **What a person sees.** Such a computer says **Retrying…** everywhere with why the last try failed, and has **Try Again** beside it. **Connect** stands where they disconnected it, or never connected it. No notification is sent for one that comes back.

The links and the Keeper are begun **apart from the window**, so that a force quit ends the window alone. The Keeper of the window that was first after a log-in was in its coalition too, and with it the Core, every Terminal and every agent. So was the program that shows an agent in a Terminal as a chat, which holds the messages that wait for it:

- **On a Mac launchd begins them**, by a job of its own each: that has a coalition of its own, whatever began it. It is the way a Keeper that was asked for from afar was begun before (ADR-0020). The job runs `moonship apart`, which begins what is wanted as a process of its own and ends, and is taken away again at once: nothing is installed. It names the app as the one it belongs to, as Apple asks of a job (TN3179). Others on a Mac can look at a job, so it names only a file that this user alone reads, with the words, the folder and the environment of the window; one that a killed window left goes with the next. So a Terminal has the same environment as before.
- **On Linux systemd does**, in a scope of its own beside the app's unit, where the window is in one: `systemd-run --user --scope`, which every desktop with systemd has. There it is `systemd-oomd`, KDE's System Monitor and `systemctl --user stop` that end an app's unit whole. The Force Quit of GNOME's and KDE's windows ends the window's process alone.
- **Where neither can, they are begun as before**, as children of who asks: with nobody logged in at the screen, without systemd, and with a `MOONSHIP_RUNTIME_DIR`, as a test's, whose processes stay with who began them.

On a Mac each of them also **answers for itself, and for all that it begins**. Where a program wants the person's folders, the network at home or the microphone, macOS goes by the process that is responsible for it, which is by itself whoever began the first of them: the window. Once that has ended, each program answers for itself alone, is asked about in its own name, and has nothing of what the person allowed Moonship. So it was in every Terminal whose first window had been quit, and `moonship apart` ends at once. So the Keeper, a link and the chat's program begin their own program once more, in the same process, as one that is responsible for itself. They are the app's own program, and stay: what the person allows Moonship holds in its Terminals and for its links for as long as they run. The call for it, `responsibility_spawnattrs_setdisclaim`, is in none of Apple's headers; Chromium, LLDB and Qt Creator make it as well. Where a Mac has it no more, all goes on as it was.

How a network change is known: on a Mac the system posts `com.apple.system.config.network_change`, which a process hears on a file descriptor; on Linux a netlink socket tells of routes that come and go. That the computer slept shows in the clock on the wall, which goes on meanwhile, beside the one that does not: while a link waits it compares the two every five seconds.

## Considered options

- **Begin again only what a force quit ended**, by what stood in its state: mends that one case. A first try that failed after a log-in, an install or an update left a dead link all the same.
- **Keep the word in the profile's own file**: an earlier Moonship refuses a profile with a word it does not know, and then lists no computer at all.
- **Keep it in the runtime folder**, beside the link's state: that goes with a restart of the computer, which is one of the ends it must outlive.
- **Have the Core or launchd look after the links**: the Core of a computer nobody works at would dial for ever, and a job for each link needs one more thing to be kept, renewed and removed for each computer. A window looks once a second already, and without one nobody misses a link.
- **Have the Core begin the links**, as it does the far ends (ADR-0067): it is out of the window's coalition once the Keeper is. But a link is wanted also where no Core runs, or one of a login that has ended, in which ssh has no account; an earlier Core would refuse; and it would need a word of its own for what launchd does for both.
- **Leave the job loaded for as long as the Keeper lives**: launchd would end it at the log-out, which it outlives on purpose (ADR-0052).
- **Give the job the environment itself**: anybody on that Mac could read a key that stood in it.
- **Have `moonship apart` stay for as long as what it began**, which then is responsible: nothing undocumented, but one more process for each of them, and launchd would end it at the log-out.
- **A coalition or a cgroup made by Moonship itself**: macOS makes one for launchd alone, and systemd wants to be the only one that writes in its tree.
- **Never stop at a changed key either**: ssh itself refuses it, and trying on would only hide what the person has to see.

## Consequences

- A computer that is off is dialed for as long as it is wanted, every half minute: one ssh process for the time it takes to fail.
- `moonship bridge connect` in a shell still ends at the first failure and says why. It says too that Moonship goes on trying, and how to stop that.
- An earlier Moonship that disconnects a computer does not write the word: after an update that computer is connected once more.
- A Keeper that runs already stays in the coalition or unit it was begun in, that of a window which may be long gone. The first one begun after the update is outside: after a restart of the computer, or a log-out. The links are begun anew with the update.
- A Keeper of an earlier version answers for itself from the update on, as it hands over to the new one. The programs that ran before keep what they had. macOS may ask once more, in Moonship's name, about a folder that only a program in a Terminal had been allowed.
- Every Terminal is in the Keeper's own scope on Linux. Where memory runs out and systemd-oomd ends that scope, they all end, as before; a scope for each Terminal would leave the others.
- Tried on 25 December 2026. On Linux an app's unit was stopped with one Moonship in it begun as before and one begun apart: Keeper, Core, program and link ended in the first and went on in the second.
