# A computer sends its alerts itself, through a relay that cannot read them

**Switched off as of 0.54**: the computers can do all of this, and no phone asks them to, as no relay runs yet and the builds of the phones name none.

A phone heard of its agents only while its app ran, and the system ends that within seconds of leaving it. An agent asked something, and nobody knew until the app was opened again. Only Apple and Google reach a phone whose app is closed. They take alerts for an app from whoever holds its keys, and those cannot lie on every computer Moonship runs on: with them each could ring every phone.

Moonship therefore lets **the computer that runs the agent send the alert**, and puts as little as possible between it and the phone:

- **The Core decides.** It keeps the notifications, knows which were read, which rows are muted and which hours are quiet, and goes on without a window. An alert goes at once where nobody used a window for two minutes, else once it has stood unread for half a minute. So a window tells its Core that somebody uses it, and what stands in front of nobody is not read. A phone that is connected is not somebody at the desk.
- **What it says is locked for one phone.** The phone makes a key for each of its computers and gives it over the connection they have. The Core locks each alert with ChaCha20-Poly1305 as RFC 8439 has it, filled up to one of three sizes. It keeps the count of a box before the box leaves, so no two boxes of a key ever have the same. The keys lie in a file that its user alone can read.
- **A small relay hands it on** (`relay/`). It holds the app's keys at Apple and Google. A phone gets an address from it: the phone's token, locked with a key of the relay's and good for 90 days. A computer sends to that address and never sees the token. The relay has no account, no database and no log; [its page](../../relay/README.md) says what it sees.
- **An answer never goes that way.** A press on an alert opens the app, which reaches the computer as it always does. The relay can ring a phone and can reach no computer.
- **Only a person adds a phone**, from the phone itself. A program in a Terminal is refused: it could have every alert go to a phone of its own. So is a Bridge that does not say that it keeps programs out of this. Taking a phone's access back ends its alerts, as the Core looks in Direct's list, and among the phones it knows, before each. Direct itself tells the Bridge which phone it let in: a phone that said another, or none, would go on hearing.
- **It is off until a person turns it on**, on each phone. A computer that no phone asked sends nothing anywhere.
- **A question that went to a phone keeps its computer awake for half an hour more**: an alert about a computer that sleeps leads nowhere. Never still means never (ADR-0028).

## Considered options

- **Keep the app running on the phone**: iOS suspends it within seconds, and Android ends it when it likes.
- **Each computer sends to Apple and Google**: the app's keys would lie on all of them.
- **A service that takes alerts for any app**: it reads what the agent said, and is one more company on the way.
- **An account, and a service that watches the agents**: it would see everything, and nothing would work without it.
- **Answers through the relay as well**: they would reach a computer from any network, and so would whoever takes over the relay.
- **AES-GCM for the box**: as safe, and more code of our own to get right, as Moonship takes no outside crate (ADR-0001).
- **This one** (chosen).

## Consequences

- Apple takes alerts for an app only from the team that signed it. Whoever builds the phone apps puts up a relay as well and names it in the build.
- Whoever gets hold of an address alone can ring that phone with neutral words until the address ends, and say nothing on it. The file with the keys has both.
- Those neutral words are the relay's own. Whoever runs it, or has its keys at Apple and Google, can put any others on a phone whose token they noted. The phone's network address reaches the relay as well, beside the token, whenever the phone asks for an address.
- Nothing is lost while the relay is down. The Core tries for an hour, and the list of notifications has everything.
- With Moonship quit on a Mac the alerts go on, as the Core does. A phone paired through Direct connects again only once the app is open.
- A computer sends with the system's `curl`, and says where it has none.
- For connecting there is still no relay (ADR-0010, ADR-0011).
