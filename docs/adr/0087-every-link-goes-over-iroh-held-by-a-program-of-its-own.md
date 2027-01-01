# Every link goes over iroh, held by a program of its own

Moonship had three ways between two devices. Computers reached each other over the system's OpenSSH (ADR-0010). A phone reached a Mac over QUIC of our own, Moonship Direct, while the window was open there. A phone reached a Linux computer over SSH (ADR-0011). Each of them knew the other side by an address, one at a time, and what ran over it ended when the network under it changed. SSH runs over TCP, which waits for each packet that is lost: on a line that loses two in a hundred, a word typed beside a large file came back after four seconds.

From 0.58 a link between any two of them goes over [iroh](https://github.com/n0-computer/iroh), which finds a device by its key and speaks QUIC with it over every way there is at once.

- **One connection to each other device, found by its key.** A device says where it is found: the addresses it has now, in its own network, in a Tailscale network, or as its router shows it, and its name in the local network. Whoever looks for it tries all of them at once and proves by the key that it is the right one. Terminals, chats, files, pages and screens are streams of that one connection. When a network goes away or a better one comes, it goes over with all that is open.
- **It says where it is now, and goes where it leads now.** Each device tells the others over the connection itself whenever it is found elsewhere. The quickest way is taken, one through Tailscale only where nothing else leads there or much slower. After the other side has left an address the next way that is found is taken at once: iroh by itself stays with the one before, which is as quick and leads nowhere. Where a way dies without a word, another connection is begun from an endpoint of its own beside it, since iroh sends the first packets of a new one only where the last one went, and what is open is begun anew on that.
- **`moonship-link` holds it, a program of its own.** It is built from `link/`, with a workspace and a lock file of its own, as what draws diagrams is (ADR-0054). The window, the Core and the Keeper contain nothing of iroh. The program knows of Moonship only who may come in and what to begin for them, `moonship link take`, which it hands the bytes to. It runs as long as somebody may come in or another computer is saved here, also with no window open, and goes on over an update of Moonship unless it was changed itself. Then the new one waits until the one before has said to every device that it leaves, and takes its key and its port. On a phone it is a library in the app.
- **Nobody connects anything anew.** A phone says its key as it says who it is, over whatever it is connected by, and hears this computer's way in the answer. A computer that is reached over SSH hears the key of the one that connects and says its own way. From then on both go this way first. What a phone is told is told again whenever the computer is found elsewhere.
- **SSH and Moonship Direct stay.** SSH puts Moonship on a computer that has none, and carries the link where nothing but SSH gets through, or where the other side has a Moonship of before 0.58. On a phone a sign-in over SSH begins beside the search where that takes longer than a moment, 0.6 seconds on an iPhone and 1.2 on Android, and whoever is there first is taken; between computers it follows a search that led nowhere for 2.5, and that way is left out until it was tried again beside the link. Direct still pairs a phone with a Mac, with its code and its six digits.
- **A phone that only listens may sleep.** Both sides of a connection say each second that they are there, and what nothing is heard on for three is looked for anew: whoever looks at a Terminal is not to wait for it. Each such word wakes a phone. An Android app that is out of sight and hears its agents for the alerts takes the way that it took before, Direct or SSH, on which something is said every 12 or 15 seconds; where neither leads there it has a connection of its own over iroh, on which both sides speak every 4 or 5, the least that iroh lets anybody choose. What the app had open in front is let go two minutes after it left it.
- **No account, and no server of ours.** iroh's public servers are not used: nothing is published and nobody is asked where a device is. Two networks that both let nobody in find each other over Tailscale where a person has that (ADR-0077), or through a router that lets Moonship open a port. `link/src/router.rs` asks the router for it, always for the same port, again until it opens one and wherever the network is another, and has it shut the port as Moonship leaves: iroh by itself asks once as it begins, where a Mac lets the question fall, and for another port each time. Where the provider gives one address to many homes no port leads in, and none is opened. For all others a person can name a relay of their own, `moonship link relay https://…`. It carries what it cannot read.
- **Who may come in stands in one list.** It is written from the records of the phones and of the computers, and read anew within a second. Whoever is taken off is put out at once, also in the middle of a word. A phone may open what it could before, and no more: a screen or a page only where this Mac allows phones that.
- **What goes over it is packed with a memory of what went before.** Moonship tells a phone much the same again and again: the list of projects, the lines of a screen. What a phone was told in a whole session, 790 KB as it goes over SSH, comes to 53 that way.
- **BBRv3 decides how fast it sends.** iroh's own choice, CUBIC, slows down with every packet that is lost, as if each were a sign of a full line. On a line at home or in a train most are not. The BBRv3 of iroh's library takes a line on which little is said for a slow one, as it leaves out only every other packet that was sent when there was nothing more to send. `link/src/pace.rs` has it leave out all of them.

## Measured

On lines made up in a sealed lab, one or two runs each; none of it is a real mobile network. The QUIC of our own was a program with quic-go, which stands for one that knows one address.

| | SSH | QUIC of our own | iroh as it comes | this |
| --- | --- | --- | --- | --- |
| Typing beside a large file, 80 ms there and back, 2 % lost | 4306 ms | 106 ms | 102 ms | 84 ms |
| A screen of 6 Mbit/s there, how late half of it is | 8.1 s | 5.8 s | 5.8 s | 0.08 s |
| A large file there, Mbit/s of the line's 20 | 1.1 | 1.5 | 1.1 | 16.1 |
| The network changes under it | ends | 0.1 s | about 1 s | about 1 s |

Between two Moonships themselves, over such lines, before and after `pace.rs` and what says where a device is now:

| | before | now |
| --- | --- | --- |
| A key typed there comes back, 50 ms there and back | 53 ms | 52 ms |
| The same, 80 ms there and back, 2 % lost: half of them, 95 of 100 | 139, 209 ms | 82, 162 ms |
| The same beside a large output | 120, 232 ms | 83, 164 ms |
| 16 MiB of output on that line | 2.3 MiB/s | 7.3 MiB/s |
| The other computer goes into another network | 8.5 to 12.9 s, over SSH | 0.7 to 0.9 s |
| The way in use dies without a word, and there is another one | not within 90 s | 3.3 to 4.7 s |
| It slept for 45 seconds, or 100 | | 0.4 to 1.2 s, 0.4 to 3.1 s |

## Considered options

- **Our own QUIC for all of them.** On a Mac and an iPhone the system has QUIC, on Linux nothing: there it would be a library too. It knew one address at a time, and finding a device, going over between its ways and choosing how fast to send would all have been ours to write.
- **Tailscale's library for all.** It is in the phone apps already and does most of this. But everybody would need an account of a third company, and a Moonship on a server 25 MB more.
- **WebRTC.** Its video is as good on a bad line, its data as slow as SSH's, and each connection needs somebody in the middle who hands the two sides each other's words.
- **A server of ours in the middle**, as others have, with an account for each person. Then a phone finds its computer from every network, and Moonship ends on the day that server does.
- **iroh in the Core.** One process less. But some 200 crates of others' code would stand beside every Terminal, and one fault there would end them (`panic = "abort"`).
- **iroh in a program of its own, without a server** (chosen).

## Consequences

- A computer listens on UDP port 47762, or any other one where that is taken, as long as somebody may come in or a computer is saved. Whoever has no key that is on the list is refused before a byte is read of them. Where sixteen knock at once, the next ones have to show first that they are where they say, and no more than 256 are heard at a time.
- The port that a computer was found on is where the devices that are away look for it. So one that another program has for a moment, as after a restart, is not given up: as long as it is away this computer tells both, and takes it back once it is free, where nobody is connected, or when the program begins the next time. Only after ten minutes is the new one written down as its port.
- What the program cannot read is not taken for nothing: who came in before comes in while the list does not read, and a key that is none is put aside under another name before there is a new one.
- A computer that was connected over SSH once comes in by its own key from then on. Taking its SSH key out of `authorized_keys` alone no longer shuts it out: it stands on the map of Computers and Phones as one that may work here, with **Remove…**, and `moonship link remove NAME` does the same.
- macOS asks once whether Moonship may find devices on the local network. The program runs below one of Moonship's own, so that it is Moonship the question names.
- The app for a Mac grows by 4.7 MB, the Linux package by 6.9 MB before it is packed. A program that stands alone on a server carries the helper within itself, packed, as such a one brings itself a single file when it is updated; that is 3 MB more to send there and 10 MB more on its disk.
- `link/` has its crates from crates.io, each pinned to one version with its checksum, all under licences on the list of `tools/crate-notices.py`. A new version of iroh is looked at again: `link/tests` and `crates/moonship/tests/road` take a line away, put a device to sleep, remove one in the middle of a word and begin the other side anew.
- A phone and a computer that are both behind routers of others, without Tailscale and without a relay, do not find each other. They did not before either.
