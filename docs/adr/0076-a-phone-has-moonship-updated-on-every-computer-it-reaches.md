# A phone has Moonship updated on every computer it reaches, and a program alone updates itself

A phone could see that a computer had an old Moonship and do nothing about it. The App on a Mac updated itself while somebody sat before it. A server's Moonship, which is one program that a window put there, updated itself not at all: a window had to be connected with it, and somebody had to press **Update** there. The agents of a computer had an update that its Core keeps (ADR-0069), but the phone did not ask for it.

A person who is not at any of their computers has all of them in the phone. So Moonship and the agents of each are brought up to date from there, on one page, with one press for all of them.

- **Moonship is an entry of the same book.** The Core of a computer keeps updates of agents, runs one after another in a Terminal that nobody sees, and tells every window and phone how each stands. An entry of the kind `moonship` is its own update: `{"kind":"moonship","profile":"moonship"}`. It waits for no agent, since every Terminal runs on. Only what is asked in that Terminal brings it in sight.
- **How it stands is asked as an agent's version is**: `Versions` for the profile `moonship` tells the one that is installed, the newest there is, and whether this Moonship can bring it. One that somebody built, or that a package manager put there, says so in a sentence, and no button is offered. A Core of before answers with a failure: then the version that it said on connecting is all that is known.
- **`moonshipUpdates` tells that a computer can do this.** The flag stands beside those of the agents' updates.
- **`on` names another computer.** A Moonship of before 0.47 cannot do it for itself, and one that is off the phone's reach is reached by a computer that is connected with it. So an entry may name one, and it is updated from here as `moonship bridge install NAME` does it. As that is a person's to ask for, it is refused to a program that runs in a Terminal.
- **A program alone has a list of its own to go by.** Every release has the programs for other computers, and now a list of them, `servers.txt`: its first line says what it is and which version, and each other line a system, a size and a SHA-256. It is signed with the key of the Linux packages. The first line is part of what is signed, so that no other signed file passes for it. The program is unpacked beside the one there is, is run once to say its version, and takes its place by a rename. The Keeper and the Core then go on as it, with every Terminal.
- **Moonship checks that signature by itself** (`signature.rs`, Ed25519 as in RFC 8032). `openssl` checks one of a file only from 3.0 on, which older servers do not have, and a Mac has none that can. It is a check alone: nothing is signed with it, so nothing in it is a secret, and time tells nothing.
- **The window goes on as the new version by itself, once nothing is lost by it.** The Core and the Keeper are the new ones at once, and the window that is open still the one of before; the direct way of a phone goes through the window's own process. Nobody may be there to press **Restart**. So the window that finds an update that somebody asked for from elsewhere restarts where no edit is unsaved, no draft is begun, no page of its browser would be lost and nobody has used it for a minute. Until then its button stays as it is, and the phone is told that the window waits. It opens again behind what a person works in.

## Considered options

- **Have the phone type `moonship update` into a Terminal.** It is what remains for a computer of before that no other one reaches. It shows a Terminal's lines where a person wants to know whether it is done.
- **Update by itself, always.** The App does so as it quits (ADR-0007). A server has work of a person on it, and a change of its Moonship is theirs to ask for. (Decided otherwise in the same version, with a switch for each computer: ADR-0078.)
- **Have the phone fetch the program and send it.** It has the slowest line and the battery, and would have to keep a program for each system.
- **Restart the window at once.** What somebody writes in it would be gone, or they would see it vanish in the middle of their work.

## Consequences

- An update of Moonship on this computer and one of an agent never run at the same time: they are of one book.
- A phone that is connected by the direct way loses it for the seconds in which the window restarts, and comes back by itself (ADR-0068).
- The first update of a program alone to 0.47 still needs a window or a computer beside it: those of before cannot do it.
- A release without `servers.txt` leaves programs alone at the version they have, and says that the new version could not be found.
