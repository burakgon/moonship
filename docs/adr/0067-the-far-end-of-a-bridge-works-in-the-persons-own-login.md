# The far end of a Bridge works in the person's own login

What sshd starts on a Mac is in a background session, where the login keychain is locked. The Keeper, and with it the Core and the Terminals, is in the login at the screen since 0.19 (ADR-0020). The far end of a Bridge was not: it was the program that sshd had started, and it does work of its own. It runs `gh` and Git, asks the agents' programs for their versions, their models and what their plans have left, and reads the keys of speech. So on a Mac whose `gh` keeps its sign-in in the keychain, as it does unless told otherwise, each page of the phone that asks GitHub failed, while the window beside it worked. Claude Code said "signed out" to it, and that was written over what the Core had read two minutes before.

From 0.41.1 the program that sshd starts only carries bytes, and the far end is the Core's:

- **It asks the Core for one**, over the Core's socket, where it finds itself in a background session. The Core starts `moonship bridge serve` as its own child, which is in the Core's login by that, with this very connection as its input and output, and keeps nothing of it. What starts it and waits for its end is a thread: the Core's loop never does.
- **Where that is no better, it serves by itself**, as before: on Linux, in a login at the screen, with nobody logged in there, with a Core that is older or refuses, and with one that has begun none within five seconds.
- **Who asks does not change.** Requests that only a person makes are judged by who started the far end, and what the Core starts would count as a person's. So the Core begins one for a person alone, by the same table as every other request. And it keeps with the child which process is at the other end of its connection, as the system names it, and when each of the two began: asked who the child is, or anything below it, it tells who that one is now. One that is gone is nobody's. Nothing that a program says, sets or passes has a part in it.
- **What sshd told goes along by name**: the gates that the sender judges by itself, which are a number, and the address it comes from. The Core reads each as what it is and passes on nothing else. The address has a name of its own, as the programs over there would take `SSH_CONNECTION` for being over SSH themselves.
- **It lives as long as the connection.** Whichever of the two programs ends, the other does. The Core's next version has the same children, and is told of them and of whom they are for. After a Core that was killed they go on and are judged by the processes, as what they were begun for: a person's.
- **"Signed out" is said where the sign-in was asked.** A far end that stays in the background tells the last reading of a plan, with its time, or that the sign-in cannot be read there, and writes neither over what was kept.

## Considered options

- **Give `gh` its token from the Core**: mends one program of several. Git's helper, Claude Code and the keys of speech each have an item of their own in the keychain.
- **Unlock the keychain in the background session**: needs the person's password, for each connection.
- **Let the Core do that work itself**, by a request for each: the Core has one loop, which must never wait for GitHub, and the far end is a program of its own already.
- **Start the far end through launchd**, as a Keeper is that is asked for from afar: the right login, but a job for each connection, and nobody's child, so that the Core could not tell whom it is for.
- **The Core starts it, and what sshd started carries** (chosen).

## Consequences

- Two programs for each connection over SSH to a Mac, and each byte is copied once more there. A Terminal's echo over it took 0.11 ms, and 0.10 ms without (macOS 27.3, the median of fifteen times a hundred round trips each, on a busy Mac).
- What a far end runs has the Core's environment and not sshd's. A Terminal opened from afar begins as before: at home or where it is asked to, without what names an SSH connection.
- Going back to a version of before this is refused while a phone or another computer is connected over SSH to that Mac: it could not be told of their far ends.
- An orphan of a Terminal, as `( … & )` leaves one, was a program to its own Moonship and a person to another one whose folder it named. It is a program to both now, by the session it kept.
