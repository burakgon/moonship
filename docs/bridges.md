# Connect computers

Work on another computer as if it were this one. Its workspaces stand in the
same list, and starting, reviewing and shipping work the same there. The other
computer can be headless. All it needs is an SSH server and an account you can
sign in to: on Linux, Moonship puts itself there when you say so. Use only
accounts you trust with a terminal: whoever signs in can run anything there.

## Set it up

Any address SSH can reach will do: a name on your network, an IP address, a VPN
or Tailscale address, or an alias from `~/.ssh/config`, which can also name a
jump host. There is no Moonship account, and no server of Moonship's in between.
SSH is how the two meet. After that they [find each other by
themselves](#how-they-find-each-other).

Connect once with SSH itself, with the address you are going to use, and check
the key it shows. Moonship never asks for a password and never accepts an
unknown host key for you, so set up a key or an SSH agent.

```sh
ssh dev@studio.example.net
```

Then press the name of the computer in front at the foot of the Sidebar and
choose **Add a Computer…**. Under **Address** enter where you sign in with SSH,
such as `dev@studio.local`, or a name from `~/.ssh/config`. **Name in the
list** follows it, and you can write another. Moonship signs in with your own
SSH; your keys stay where they are. If the connection fails, the card tells
you why and keeps what you typed. The address also takes `--port`, `--identity`,
`--host-key-alias` and `--bin`, for a Moonship that is not where its
installer puts it. With **Set up its agents too** the agents over there know
Moonship from the start; it is ticked where
[yours here](agents.md#set-your-agents-up) do.

A computer without Moonship is no obstacle. The card says so, and
**Install and Connect** puts it there and goes on: one program of 60 MB, in
`~/.local/lib/moonship` with a link in `~/.local/bin`, for your account alone.
It runs on any Linux distribution, on Intel, AMD and Arm processors, and on
Macs with Apple silicon, and uses no administrator rights. Nothing is put on a
computer without that press.

On a Mac, stay logged in at its screen; the screen may be locked. What you
start from afar then belongs to your own session there, with your keychain
open, so Claude Code is signed in as it is when you sit at that Mac. So does
what a phone or another computer asks of that Mac: GitHub, Git, and what your
plans have left. When something first wants your Documents, Desktop or
Downloads folder, macOS asks for it on that Mac's screen. If nobody is logged
in, as after a restart, the programs run all the same, and Claude Code asks you
to sign in.

To work in both directions, add each computer on the other one. Neither gets
into the other by itself.

### How they find each other

SSH is needed once. As two computers meet, each learns the other's key and
where it is found: at home, in your Tailscale network, or as your router shows
it to the outside. From then on they go straight to each other, over one
encrypted connection for everything, and a phone does the same with every
computer it was connected with. You do nothing for it, and what you connected
before goes over to it by itself once both sides have Moonship 0.58 or later.

What you notice of it: a link stands in a tenth of a second. It goes on when
your laptop or phone comes into another network, with all that is open. It
stays quick where a line loses packets, as in a train. And it takes much less
of your phone's data, as what was told once is not told again whole.

- **At home, or with Tailscale**, they always find each other. At home nobody
  needs Tailscale.
- **From outside without Tailscale**, it depends on your router at home. Moonship
  asks it to let your devices in; where it does, and where your provider gives
  you an address of your own, they find each other. `moonship link mapper off`
  leaves the router alone.
- **Where neither works**, as between two strict company networks, a relay of
  your own helps: [iroh-relay](https://github.com/n0-computer/iroh/tree/main/iroh-relay)
  on a server that both reach. `moonship link relay https://relay.example.net`
  on each computer names it. It passes on what it cannot read. Without that
  line Moonship uses none.
- **Where only SSH gets through**, the link goes over SSH as before, and goes on
  looking for the straight way.

`moonship link` lists who is connected with this computer now, and by which way.
It also says why the link does not run, where something is in its way.
It listens on UDP port 47762. A firewall on that computer has to let it in,
or the straight way works only in the other direction. Where another program has
that port it takes a free one, and goes back to its own as soon as it can: that is
where your devices look for it. After ten minutes it stays on the new one.

Whoever may work on this computer stands on [the map](#the-map). **Remove…**
there takes that back at once. A computer that signed in here over SSH once
comes in by its own key since: to shut it out, remove it there, and take its
SSH key out of `~/.ssh/authorized_keys` too.

## In the window

The projects of all your computers stand in one list, [the one you last wrote in
on top](projects.md#the-order-of-the-list). Each has the name of its computer
beside its own, behind a small screen. One here says **This Mac**, or **This
Computer** on Linux.

- Choose an agent, a task or a project there to go on with it. [New
  work](projects.md#start-a-workspace) starts on any of your computers.
- **Connect** a computer in **Computers and Phones**, or choose it in the menu of
  the computer in front, at the foot of the Sidebar. You do it once: from then on
  that computer stays connected until you choose **Disconnect**. Moonship never
  dials an address you did not ask for.
- An agent that waits there counts as one here does, and **⌘J** finds it.
- **Open in New Window** in the menu of a project or a workspace gives it [a
  window of its own](projects.md#open-it-in-a-window-of-its-own), to see it beside
  the work on another computer.
- The **…** of a computer in **Computers and Phones** has **Disconnect**, its
  address under **Edit…**, and **Put Quiet Agents to Sleep**. Disconnecting closes
  nothing: the programs go on over there, and its projects leave the list until
  you connect it again. New Work goes on finding them: choose one, and the
  button connects that computer first.

Drop files on a terminal over there, or paste them or a picture with ⌘V: they go
over first, with a line in the terminal while they go, and then their paths
there are written. They are yours alone over there and go after 30 days. A
computer with Moonship before 0.19 gets the paths of this one, as before.

What you copy in a program over there is on the clipboard of this computer, also
where an agent does the copying itself, as Claude Code in full screen. Ctrl+V in
an agent over there pastes from this computer too, as ⌘V does.

If the connection breaks while you work, the last screen stays in view in
grey. Moonship connects again by itself, for as long as it takes: at once, then
every few seconds, and every half minute where that computer is off for the
night. It tries at once when your network changes or your computer wakes.
**Try Again** at the foot of the screen, or beside the computer in Settings, is
for when you don’t want to wait. Nothing you type in between is sent. If a
command was on its way when it broke, look whether it ran before you repeat it.

Where that computer answers and lets nobody in, because it refuses your key for
example, its row says why, and Moonship tries again after two minutes, then
five, then ten, so that it doesn’t shut you out. Only two things wait for you: a
computer that shows another host key or another Moonship than before, and one
whose saved address can’t be read any more.

The projects of a computer that does not answer stay in the list where they are,
dimmed, with the screen beside its name crossed: nobody knows what goes on there
now. Point at one, and it says why and how old what you see is. Press one, or a
notification from there, and it opens as soon as that computer answers: until
then the window says that it is connecting. The next thing you press takes that
back. If there is no answer within 20 seconds, the window says why, with **Try
Again**.

What each of them told last is kept on this computer, readable by you alone: the
names of its projects, rows and agents, the address each project was cloned from
and when you wrote there, and no word that was said. So a new window has every
project in its place before the first of them answers, and New Work has them too.
It goes with the computer when you remove that.

Your computer keeps its connections when you quit Moonship, and on a Mac also
when you force it to quit. What ends them all the same, as a restart or a
log-out does, ends nothing over there, and the next window connects every
computer again by itself, except the ones you disconnected.

After an update of Moonship here, its window connects them anew as it starts,
for a connection goes on with the Moonship it was begun with. Where Moonship on
the other computer is updated while you are connected, the connection goes over
to the new one by itself within about ten seconds. What you have open goes on,
and so does a message on its way or a commit that is still being made.

**Computers and Phones** in Settings shows on [a map](#the-map) what is
connected with what, and under it what each computer is doing and, if it can’t
connect, what to do about it. Remove a computer there once you no longer need
it. Its terminals keep running. Another computer that works on this one has a
row too, with **Disconnect**.

### Bring Moonship up to date there

A computer with an older Moonship shows its version and **Update** beside it.
Where two or more connected ones have, **Update 3 Computers** over the list
does it for all of them with one press, four at a time. Each row says how far
it is. One that fails says why, with **Try Again**, and the others go on.
**Cancel** leaves the Moonship that is there, and the connection.

After an update of Moonship here you need not look for that: the list offers it
at its foot once your computers are connected, as **Update 3 Computers** with
the version. Its ✕ puts that away until the next version. The Agents page has
**Update Moonship** beside the computers that an older one leaves out, and
Search finds the command.

It takes some seconds. The programs in the terminals there run on, and what you
type there meanwhile arrives. A package and the Mac’s app are updated by their
own updater, which can take a few minutes; the row says so.

**From your phone**, **More › Updates** does the same for every computer it
reaches: Moonship and the agents of each, with the version there is, the newest
one and how far it is, and **Update All** for everything at once. A computer
whose Moonship cannot do it for itself yet is updated by way of another one
that is connected with it. Where a Mac or a Linux PC has its window open, that
goes on as the new version by itself, once nothing in it is unsaved and nobody
has used it for a minute. Until then the phone says that the window waits.

**On the computer itself**, `moonship update` brings the newest release, also
to one that a window put there: the app, the Linux package and the single
program on a server each become the next version of their own kind.

Mostly none of this is needed: from 0.47 each computer brings new versions by
itself, of its agents too, and a computer that is connected with one of before
updates that one. **Update by itself** under **Settings › Updates** is the
switch for each, and `moonship updates by-itself off` is the same in a shell.

On a slow line Moonship is downloaded for as long as something comes. If that
breaks off, or you cancel it, the next press goes on from there.

Where the Moonship that runs there cannot go on as the new one, its row says so,
and why: the terminals run on in the one before, and the next press asks it
again. The one before stays beside the new one there until that has served for
a minute.

No program in a terminal can put Moonship on another computer or update it
there. A newer Moonship is left alone, also where two computers bring one at the
same time. One that somebody else installed for everybody is named, not
replaced, and so is one that a launcher of your own begins: what you wrote at
`~/.local/bin/moonship` stays. A computer that isn’t connected is not
counted until it is.

## Find something there

Press **⌘P** on Mac or **Ctrl+Shift+O** on Linux. Search looks through the
workspaces, tabs and conversations of every connected computer, and the files
of the workspace in front. Type the computer, agent, branch, folder or name,
and another word to narrow the list.

| Try | What it finds |
| --- | --- |
| `studio codex waiting` | Codex agents waiting on a computer named Studio |
| `question` or `soru` | Agents waiting for your answer or approval |
| `#7` | Tab 7 on each computer, not 70 or 71 |

A conversation is found by its title or by what was said in it, by you or by
the agent. Under a line stands who said it and in which conversation; a press
opens that conversation at those words. Where nothing is found, Search says
whose conversations it looked through, or how many of them where a computer did
not get through them all. It doesn’t read what scrolled by in a terminal, and it
doesn’t connect to anything.

## Open its development servers

Hold **⌘** on Mac or **Ctrl** on Linux and click a link such as
`http://localhost:5173/dashboard` in a terminal there; in a chat a click is
enough. The page opens in [that computer’s
browser](browser.md#the-browser-of-another-computer), in this window and by that
same address, and with **⇧** held too in your default browser. An agent there
that opens a page opens it in this window as well.

To choose from the servers of every connected computer, type `localhost` in
Search or choose **View → Open Development Server…**. Right-click one to copy
its address, to use HTTPS or to stop forwarding. The other computer needs
`lsof` for this list.

Your default browser, and any other program here, reaches such a server through
a port of this computer. It listens on 127.0.0.1, so other programs here can use it
while it is open. It leads to the server that was chosen and to nothing else. It
stays when you close the page, and ends when you stop it, disconnect or close
the window. A development server may need to be told to accept the address.

## Hear with another computer

Your words can be heard by another of your computers, with the Whisper models
downloaded there and the keys of the services kept there. Choose the computer
in the menu of **Heard by** in Settings › Voice, then one of its models or
services. **Another computer**, under **Advanced** there, has the same menu
for all of them. **Download a Model on studio** downloads one there, with how
far it has come, and a key that computer lacks can be given to it from here; it
is kept there as its own keys are. An iPhone or iPad has a computer hear in the
same way, under **Settings › Talk Instead of Typing**, with what that computer
has already.

While you talk, this computer records and sends the sound over the connection
it already has, about 64 KB a second; the other one hears it and sends the
words back as they come. It never hears elsewhere without saying so. Only a
person, from a window or a shell outside Moonship, can hear or download a
model there: Moonship refuses a program inside a Terminal what only a person
may do (changing the keys of speech services, downloading or deleting speech
models, hearing), and tells the two apart by where the program runs. A program
that sets out to leave its Terminal, such as one started anew by the system's
own launcher, is not told apart yet. A computer with a Moonship
before 0.30 says that it is older and cannot hear with a model of its own.
Nor can, yet, a Moonship that **Install and Connect** put on a Linux computer,
nor one on a Linux computer with an Arm processor; a Linux processor without
AVX2 says so.

An Android phone can have a computer hear, too: touch and hold the microphone in
a field and choose the computer under **Heard By**. It hears with a model that is
downloaded there; the services whose keys are kept there it does not offer a
phone.

## Connect a phone or iPad

Choose **Connect a Phone…** in the computer’s menu at the foot of the
Sidebar, or in Settings › Computers and Phones. A card shows a code: open
Moonship on the phone, choose **Scan a Code**, and hold it up to the card.
Under **The phone reaches this Mac over** choose the network the phone can
reach; the line under it says what each takes, such as being on the same
network.

**On a Mac** both show the same six digits then. Look whether they are the
same, and only then press **They Match**: whoever is let in can use this Mac’s
terminals and files as you do. The code works once,
for two minutes, and is made anew while the card is open. **Also my 3 other
computers** gives the phone the others with it; **Choose…** only some of them.

**On Linux** the code is for SSH. It holds the address, your user name and the
public host keys, and gives no access by itself: you enter your password for
this computer once, on the phone. For another port, a DNS name or a jump host,
enter the address [on the phone](../mobile/README.md#connect-a-computer).

**From anywhere** a phone reaches the computers that are in your Tailscale
network, and those at home where [your router lets
it](#how-they-find-each-other). For the first, press **Sign In to Tailscale** in the app, under **Find One Nearby**
or on its page of computers, and sign in on the page that opens. From then on
the app is in that network by itself. The phone needs neither Tailscale's app
nor a VPN; the computer has Tailscale, as before. Nobody has to use it.

The iPhone, iPad and Android apps have four tabs: **Agents**,
**Notifications**, **Tasks** and **More**, where the computers stand with
their Moonship’s version, beside what each account has left. A wide screen,
an iPad or a folding phone open, has the list beside the session and, where
there is room, a third column with Changes, the pull request, the agent’s
panels and files. The phones get no notification while their app is closed,
and have no talking or pictures an agent made yet.

Settings › Computers and Phones lists each phone by its name, with when it was
seen here last. A phone is called what it calls itself, until you give it
another name, here with **Rename…** or on the phone. One with an older app has
no name yet: it is “Phone”, with the day it was connected.

**Remove…** takes its access back at once, also while it is at work here. A
phone that signs in over SSH can still sign in, as its key or password belongs
to your account and not to Moonship; but Moonship shows it nothing, and says so
on the phone, until you press **Connect Again** there.

### The map

At the head of Settings › Computers and Phones stand your computers in one row
and your phones in another, with a line between each two that are connected:
green while it is in use, grey while it is not, and dashed in amber while it is
being made. Where there are many, phones that have every computer hang on one
line together.

- Press a phone to see which computers it has: each has a tick, and one that
  it has not has a plus. A press on the plus connects the two, a press on the
  tick takes that back. **Connect All** gives it every one, also the one you
  add next year. As long as you have changed nothing for a phone, the page
  offers that by itself.
- Or draw a line with the pointer from one to the other.
- Press a computer to see what it is connected with, and under the map to
  connect, edit or remove it. A phone has **Rename…** and **Remove…** there.
- The line between a phone and this computer goes only with the phone: with
  **Remove…**.
- With the keyboard, Tab leads to the map, the arrows go from one to the next,
  Space chooses and connects, Return presses the blue button under the map, and
  Esc goes back a step.

### Give a phone your other computers

A phone that is connected with this computer can work on every computer that
this one is connected with. Press **Connect All** on the map, or **Add All** on
the phone; or tick only those it should have. With all of them it also has the
one that you add next year. You type nothing: no address, no password, no code.

An agent can do it when you ask for it: “connect my iPhone with studio”. It
asks you first, in this window and on every phone that is here, and nothing
changes until you press **Allow**. In the window that is a small card at its
edge, with the change drawn on it. What you type goes on to your terminal
meanwhile. The × puts the card away without an answer: the question stays on
the map and on the phones until it is ten minutes old. At a shell,
`moonship network` lists what is connected with what, and
`moonship network help` says how to change it.

Terminals, agents, files and pages of web servers are there as if the phone had
reached that computer by itself, whatever Moonship is on it. Only screens are
not: a phone sees those of a Mac that it is connected with itself.

What the phone does there goes through this computer, by the connection you
saved here. So this computer has to be awake, and connected with the other one:
where it sleeps, the phone says that the others are reached through it. Take a
computer from a phone and it is off it within a second. Nothing is written on
the other computer for any of this, and no phone gets into it by itself.

### What a phone may do on this Mac

At the end of the same page, on a Mac: whether a phone may see a screen or a
window that you pick on it, use the keyboard and pointer there, and open web
pages through this Mac. The first two are off until you turn them on, and macOS
asks you once for each. Web pages are on until you turn them off: they reach
what a Terminal here reaches.

Under **This Mac**, **Details** has the rest: whether phones can connect at
all, on which networks, on which port, whether this Mac announces itself on the
local network, and whether phones are shown the computers of your Tailscale
network.

## One terminal, two windows

A terminal has one size, that of the window you work in. Click, type or scroll
in another computer’s window or on your phone, and it takes that one’s size.
The others show the whole screen, scaled to fit. Moving the pointer over a
window changes nothing. When the window that gave the size goes away, the last
one used takes over.

Claude Code in full screen keeps its conversation to itself: a Terminal has only
the rows on its screen, and what is above comes as the wheel is turned. So a
phone asks the computer for more of it beforehand: for a moment Claude Code gets
a screen of 512 rows, is read, and has its own size back. Nobody sees that, and
it is done only while Claude Code shows the end of its text.

## From the command line

Put `--on NAME` before almost any command. The numbers of terminals belong to
that computer.

```sh
moonship bridge add studio dev@studio.example.net
moonship bridge install studio        # puts Moonship there, or updates it
moonship bridge install --all         # updates every connected one that is older
moonship bridge connect studio
moonship --on studio status
moonship --on studio open -- sh -lc 'cd ~/project && cargo test'
moonship --on studio attach 12        # Ctrl-\ leaves it running
moonship --on studio projects list
moonship --on studio ask --parent 12 codex "Which tests cover this module?"
moonship bridge ping studio 100       # how long a request takes
moonship bridge disconnect studio
```

`moonship bridge list` also shows the computers that work on this one, with an
`@` and a number. `moonship bridge disconnect @3` ends that connection. It
doesn’t take back the SSH access.

`bridge install --all` writes a line for each thing that a computer comes to,
and ends with 1 where one was not updated. Run either form in a shell outside
Moonship: in its terminals nobody can tell you from an agent, so both are
refused there.

A computer you connect here stays connected too, until `bridge disconnect`: where
it doesn’t answer, the command says why, and Moonship goes on trying.

If a computer’s identity changed, Moonship stops and says so. Find out why
before you remove it and add it again. Where Moonship cannot read its own file
on a computer, it says that instead, connects to nothing by guess, and leaves
your list and your phones’ computers as they are until the file reads again.

[How it works](adr/0010-desktop-bridges.md).
[How computers and phones find each other](adr/0087-every-link-goes-over-iroh-held-by-a-program-of-its-own.md).
[How Moonship gets there](adr/0020-moonship-puts-itself-on-another-computer.md).
[How a phone goes through a computer](adr/0071-a-phone-reaches-other-computers-through-the-one-it-is-connected-with.md).
