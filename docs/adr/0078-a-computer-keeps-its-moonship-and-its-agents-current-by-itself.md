# A computer keeps its Moonship and its agents current by itself, unless told not to

Until 0.46 nothing of a computer changed unasked but the App on a Mac, which updated itself as it quit. An agent was updated where somebody pressed **Update** (ADR-0027, ADR-0069), a server's Moonship where a person asked for it from a window or a phone (ADR-0076). Each of those presses is easy. A person with four computers, three agents on each and a phone has a dozen of them every week, and what nobody presses falls behind: an agent that a model no longer answers, a Moonship that a phone cannot speak with.

So keeping them current is the computer's own work. Every computer looks for new versions and installs them once nobody can be disturbed by it, and a person is asked only for what needs one. It is on by default, and one switch for each computer turns it off, from any window or phone.

- **The Core of a computer looks, no window has to.** It looks four minutes after it starts and every six hours from then on, sooner where a source did not answer. It is the only part of Moonship that runs on a server too, and there is one on a computer, however many windows and phones look at it. What looks is a program of its own that ends (`moonship agents update --due`), so that a slow network holds nothing up.
- **What it finds goes the way of a press.** The same book, the same Terminal that nobody sees, one after another (ADR-0069). Its entry says `by_itself`, and three things differ. It waits for agents at work for as long as those work. One that asks something is ended after a minute and left to the person, since an unanswered question would hold up all the others. And one that did not go through is tried at the next look, three times for one version, before anybody is told.
- **Agents first, then Moonship, then others' Moonship.** A Core of before 0.47 cannot do this. The computer that is connected with one updates it there, and from then on it does so itself.
- **Two settings, one for each kind.** `updates` and `agent-updates` are of the computer: `download` and `install` bring new versions, `check` only tells of them, `off` asks nobody. A page shows one switch for both, since a person who wants a computer left alone means all of it. Somebody who chose `check` or `off` before keeps it.
- **A window takes a new Moonship on when nobody uses it.** One that came by itself waits for ten minutes without a key or a press, where one that a person asked for waits for one. What can be lost holds it back as before (ADR-0076).
- **What Moonship gives to agents comes with it.** The skill, the hooks and the extensions of a computer are renewed by the Moonship that starts there (ADR-0072), so an update of Moonship is theirs too.
- **One page has all computers.** **Settings › Updates**, and **Updates** on a phone, have a group for each: its Moonship, its agents, what Moonship gives to them, and the switch. Counts elsewhere, in the bar and on the Sidebar, tell only what a person has to do. What goes on or went through by itself is said on its row alone.

## Considered options

- **Ask every time, as before.** It is the safest for a computer that works on something at the moment, and it is what a person gets by turning the switch off. As the default it makes the person the one who remembers.
- **Update agents only at night.** Nobody knows when it is night for a person whose agents work through it. That no agent of that program is at work says it better.
- **Have the window do it.** A server has none, and two windows on one computer would both begin.
- **Stay a version behind for safety.** Each agent's own channel already is the one its makers recommend. A version that breaks is brought back by its own means, and `check` is there for whoever wants to see first.
- **One switch for all computers together.** A server that works for others is not the laptop. The switch is one for each, and `moonship updates by-itself off --everywhere` does all of them.

## Consequences

- A new version of an agent can come between two conversations without anybody having asked for it. The row says when it came, and the conversation that runs goes on with the one it began with.
- A broken release of an agent reaches every computer that keeps itself current, within hours. Three tries bound what a failing one costs.
- A computer asks the agents' channels, npm, Homebrew and GitHub four times a day, where before a window asked while somebody looked at it. Nothing about the person or the computer is sent with it.
- This changes ADR-0027 and ADR-0069, which left every update to a person, and ADR-0076, which left Moonship's own to one.
