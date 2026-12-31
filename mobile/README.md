# Moonship on iPhone and iPad

See every agent on your computers, answer the one that waits, read what it
changed, ship it and start the next thing. English and Turkish are included.

[Türkçe kullanım rehberi](KULLANIM.md)

<p>
<picture><source media="(prefers-color-scheme: dark)" srcset="Pictures/list-dark.png"><img src="Pictures/list-light.png" width="250" alt="The list: projects by when you last wrote in them, each with its computer, every conversation with its agent’s mark"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="Pictures/workspace-dark.png"><img src="Pictures/workspace-light.png" width="250" alt="A workspace with its tabs, Terminal and key bar"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="Pictures/changes-dark.png"><img src="Pictures/changes-light.png" width="250" alt="Changes with the button that names the next step"></picture>
</p>

## Connect a computer

Add the computer your agents run on: a Mac or Linux computer with
Moonship, or any computer you sign in to.

- **Scan a Code**: **Connect a Phone…** in Settings › Computers and Phones
  shows it there. With a Mac, both then show the same digits: say so there.
  A Linux computer asks once for your password there.
- **Enter a Code** takes what was copied there, or a file.
- **Find One Nearby** lists computers on this network and on Tailscale.
  There, **Sign In to Tailscale** opens Tailscale's own page. Once you signed
  in, the app is in your network by itself: it lists the computers there and
  reaches them from anywhere. The phone needs no Tailscale app and no VPN.
  **Tailscale**, under that list and on the Computers page, says who is signed
  in, switches it off and on, and has **Sign Out**. Where a computer on
  Tailscale is not reached, the same button stands beside the reason. With
  Tailscale's own app it works as before, too.
- **Enter an Address** takes your user and your password there. A key in its
  place, a port, a jump host, a proxy, or something else than Moonship to
  open there (a shell, tmux, Zellij or Herdr): all of it is under
  **Details**. At an address that the phone was never connected with it asks
  once whether the computer is yours. It knows the computer from then on, and
  stops if another one answers in its place.

A code is shown for review first: nothing is added or reached before you
press **Connect**.

From then on the phone finds the computer by itself: in the same network, over
Tailscale, or from outside where the router there lets it in. What is open goes
on where the phone comes from Wi-Fi to mobile data and back, and no password is
asked for again. A phone that was connected before goes over to that by itself
as soon as the app and Moonship on the computer are both 0.58 or later; an
older one is reached as before.
[How they find each other](../docs/bridges.md#how-they-find-each-other).

### All your computers

A phone that is connected with one computer can have every other one that
this computer is connected with. Press **Add All** in the row over your
agents, or on the map: no password and no address is asked for. Terminals,
chats, files and the pages of their servers are there as on any computer.
They go through the one in between, so they are there while that one is;
where it sleeps, its row says that the others are reached through it. Screens
are the exception: the phone shows those of a Mac that it reaches directly.

**More → Computers** begins with a map: this phone at the foot, its computers
over it, and a line to each. Green is connected, dashed amber is on its way,
grey is not connected now. A pale one with a plus is a computer that another
one of yours has and this phone has not: tap it to add it. Tap the phone to
give it a name, which your computers show too.

Under the map stands each computer with how it is and the one thing that it
needs. A tap opens its page: which way it is reached, its name and address,
sign-in, Diagnostics, **Disconnect** and **Remove Computer…**, and under
**Details** what carries the connection. One that is reached through another
gets an address of its own with **Enter Its Address…**. It stays the computer
that it is, with all you wrote for it, and is there without the other one
too. For one that is not reached, **Why Can't I Connect?** says what was
tried, what answered and what to look at.

Removing a computer removes this phone there as well, and takes along the
computers that only it leads to. With it goes all that you wrote and chose for
its chats and did not send. Where the phone was removed on the computer,
it says so, with **Connect Again**. A computer lets the phone in until you
press **Remove…** for it in Settings › Computers and Phones there. (A Mac with
a Moonship of before 0.58 does for up to 90 days, on private networks and
Tailscale.)

An agent on a computer can ask to change which computers a phone has. The
question comes up there and on your phones and names what would change, and
the first answer counts. Put away, it changes nothing, and the row over your
agents leads back to it.

## The list

**Agents** is one list of all your computers. The project you wrote in last is
on top, whichever computer it is on: what you write in is there at once. What
agents do or begin there moves nothing, and neither does a look at it. A
conversation you closed or put away no longer holds its project up. Beside it are
**Notifications**, with who waits for you and what happened; **Tasks**, the
scheduled ones; and **More**, with pull requests, projects, computers, Usage,
Updates, MCP Servers and Settings.

A project stays open for twelve hours after you last wrote there, and while an
agent in it works, asks, failed or has an answer you have not read. After that
it is one row, with how many are in it and how long ago you wrote there; none
shuts while you use the app. Tap its name to go on where you left off: at the
conversation you last wrote in, whether the project is open or shut. Where
there is none the page to begin work there opens; nothing starts by the tap. A
tap on its tile only opens or shuts it, and that holds until you write there.
The sign of a shut project goes to the agent that waits for you.

A step in under a project's name stands its work, what you wrote in last on
top. What you left for twelve hours is behind one line, such as **6 more**.
Every conversation begins with its agent's mark, in the colour of its account
where that is not the one new work starts with there. It is called the same
here, on its tab and over its chat. At its end stands how it goes: a ring while
it works, amber when it waits for you, a green check when it is done and
unread, red when it failed; or how long ago you wrote there. Under its name
stand the branch it works on, where that is one of its own, and what is said to
you: a question, an answer you have not read, a failure. A Helper an agent
opened hangs under it.

Conversations in the project's own folder all stand at one level, and one you
close leaves the list. A branch stays, for its files. A branch with several
conversations has a row, called what you called that work or else what the
branch is, with them under it. Beside the project's name stands the branch of
its folder, where that is not main or master.

With several computers each project has its computer's name beside its own. A
computer that does not answer keeps its places, paler and with its sign crossed
out: tap a project there, and it opens as soon as the computer answers. One you
disconnect leaves the list until you connect it again, in **More › Computers**.
**No Project** holds what runs on a computer in no project, and a project that
is being cloned has a row that says how much of it is there; one that did not
come says why, or that you stopped it.

Hold a project for **New Work…**, for **Pin to Top**, which keeps it above the
others, and for **Archive**, which takes it out of the list into **Archived**
at its end, with **Restore**. The computer keeps both for every window and
phone. A small pin after a name says what you keep on top: a project, or work
that stands first in its project. The search field finds workspaces, tabs, open
files, conversations and computers. Swipe a row right for Done, left for Snooze
or Archive: a conversation in the project's folder goes by itself, a branch from
its own row with all that is on it. A long press also offers Rename Workspace…,
Put to Sleep, New Tab and New Workspace from Here…, and at its end **Close** for
a conversation, which asks first where other tabs of its row close with it,
**Delete…** for a branch, or **Remove from Moonship…** for a project.

An agent that is done holds its memory for as long as its tab is open. **Put
to Sleep**, under a long press of its row or in the **…** of its session, ends
its program and keeps the rest: its tab, its last screen, which stands dimmed,
and its conversation. Its row has a moon, and “Asleep” with what it last said.
Neither a look nor a tap wakes it. **Wake**, Return in its Terminal or a
message in its chat brings it back in the same conversation, where it was.
Where it does not wake its row says why, and your message stays in the chat to
be sent again. Moonship asks first only where something would be lost: words
you typed and did not send, a command it left running, or a loop. In a
workspace's menu Put to Sleep is for the agents there, and **Put Quiet Agents
to Sleep** on a computer's page for every quiet one but the one in front; those
that would lose something stay awake. An agent asleep sleeps on when the
computer starts anew. **Snooze** is something else: the row goes for a while,
and its agent works on. **Bring Back Now** brings that row back.

## Answer an agent

Tap a row that waits, failed or is done: the workspace opens at that agent's
tab. Any other row goes back to the tab you used last. Type in the Terminal
or use the keys under it: **+** for Compose, Photo, File and Paste, then esc,
tab, ctrl and more by scrolling. Tap ctrl twice to lock it. The
arrows are one key that is always in sight: drag it any way to move, further
to go faster; tap or hold an edge; tap its middle for the four arrows in the
keys' place. A quick swipe over it sends nothing. Several lines you paste wait
in a field there until you send them. A conversation between agents
(`moonship ask`) is a tab you read and answer like any other.

The tabs run along the top: all that is open in the project, work on a branch
with the sign of one before its name. **+** lists every profile of the agents on
that computer, each with what its plan has left, then Terminal and Browser. A tap
starts a profile as it is set up. Where its plan is used up, the one its row
names starts in its place, and the new tab says so. **Open with Options…**
asks first, in one sheet that opens on the project's default agent, else the
computer's: the agent, its model and effort for this start, **Chat** or
**Terminal**, which the phone remembers for new work too, and every limit of
its plan. A profile is made and changed in **Agents**, on a computer.
**Resume a Conversation…** lists what the agents on that computer keep, this
project's first, with a search over it: a tap goes on with one, as a chat
where its agent can be one, and a long press opens it in a Terminal. From two
letters on, **Said in conversations** stands under the titles, with each line
that has the words, who said it and where. The computer does the searching.

**…** says at its head which branch the session works on, `main` or one of its
own. It holds Changes, Files, Pull Request and Find, then Browser, Screens and
Full Screen, or a chat's Actions and About, then Rename Tab…, Copy Terminal
Number, Put to Sleep and Close Tab. The number is what one agent asks another
by, as in `moonship ask @20`. Closing asks only when something would be lost:
a program at work, its helpers, which close with it unless you keep them, or
words you did not send. **Undo** then stands for a few seconds, over the list
too. Going on to something else, or to another app, closes the tab at once;
when the connection is lost first, the phone says that it was not closed.

**Actions** has the commands of the project. One that runs is named with the
port of its server, such as “Dev · 21340”, also when it was started on the
computer, and **Open** shows its page.

An alert has what the agent asks and why it does (0.54): **Allow**, **Don't
Allow** or an answer of your own, without going into the app. What deletes
something is never allowed from there, and with Moonship locked an alert names
nothing. While Moonship is
awake the agents at work stand on the Lock Screen and in the Dynamic Island.
Widgets for the Home Screen and the Lock Screen show who waits for you, who works
and what your plans have left, and say as of when they know it.

## Chat

An agent that runs as a chat needs no Terminal on the phone: its answers
are text, and a finished turn's steps one line that opens on a tap. When it
asks, the card shows the whole command or change, and **Allow** works once
you have seen its end. Write in the field and send photos and files with
**+**: a picture stands over your words as it is, and a tap shows it large
before it goes. While the agent works, **Send Now** goes into its turn, and **Queue**
beside it waits for the turn's end. An agent that reads nothing meanwhile has
Queue alone. Hold one of several that wait and move it before another; tap one
for **Edit**, **Copy** and **Don’t Send**. The last button stops the agent. The
agent's mark in the field changes the mode, the model and what it may do. What
you write without a connection waits on the phone, where you can change it or
take it back, and is sent once. The computer, the desktop window and the phone
show the same conversation, and the first answer counts.

Tap the microphone beside Send and talk: your words stand in the field as you
say them, where the caret is, and you can write on by hand meanwhile. Bars show
how loud it hears you. A tap on the microphone ends it, **✕** takes back what
you said, and **Send** waits for the last words and sends. The device hears by
itself, Turkish and English among many languages, so nothing you say leaves it;
a language may have to be downloaded the first time. Hold the microphone for
another one. A call, the lock or another app ends it, and what you said until
then stands in the field. The page of new work has the same microphone.

**Read Aloud** in the **…** under an answer reads it with the voices of the
device, each sentence in its own language; nothing of it is sent anywhere. The
word that is read is lit, and the chat goes along unless you scroll: **Go to
Current Line** leads back. Tap a word to go on from there. The bar over the field
pauses it, sets how fast it reads and ends it. Code is told by how many lines it
has, a file by its name. It pauses when you leave the chat or lock the device,
and ends as you begin to talk.

One of your computers can hear instead, as it does for its own window: choose it
under **Heard By**, in **Settings › Talk Instead of Typing**, where each says who
hears there, a model on that computer alone or a service whose key it keeps. The
sound goes to it over your own connection. Should that break, the phone goes on
recording and the computer hears all of it once it is back; what nobody could
write out stays with the field, for **Try Again**. While that computer is away
the phone hears by itself, and says so.

What you send goes to the top, and its answer is written under it, so that you
read it from its beginning; the arrow at the foot leads to the end and follows
that. With **Open at Your Last Message**, in **About**, a chat stands so as you
open it, too. On an iPhone the tabs over a chat go as you read on, so that more
words fit, and are back as soon as you scroll up a little.

What was said is kept on the phone too, sealed, and to be read on this device
alone. So a chat you open is there at once, also after a restart and while its
computer is away: paler until that has told what is new, with how old it is
over the field, such as “As of 10:32”. A message you write meanwhile waits and
goes by itself; nothing else you press is done later, for the conversation may
have gone on since: that is said, and you press again. It is the end of each,
for the sixty of a computer that you looked at last, and all of it goes as you
remove that computer.

Where an agent asks several things at once, their short names stand over the
card, each with what you answered: tap one to go there, in any order. **Next**
leads to the next one without an answer, and **Answer** sends them all. What
you write under a question is your own answer, or a note to the choice you
made; tap that choice again to take it back. **+** gives a photo or a file with
the answer. Fold the card with its arrow, and the field is for a message. A
sub-agent that asks is named on a line of its own, and a tap on that leads to
its step.

A server the agent works with, over MCP, may ask too, and its name stands on
the card. A yes or no is **Accept** or **Decline**. Where it wants to know
more, **Fill In…** opens a form with a row for each thing: what the server put
in there is yours to change, what does not fit is said under its row, and what
you filled in is kept until you send it or the card goes. A page to sign in at
shows its whole address and the name of its site first. **Open Page** opens it
in your own browser, and **Done** tells the server that you are through there.

An agent that needs a key, a password or a token asks for it on a card of its
own. What you type there stands in dots, with an eye to look at it, and your
passwords can fill it in. **Save** sends it once to the computer the agent works
on, into a private file its commands can read for a day. It is in no message, no
draft and no picture of the app, and what stays in the chat is its name: “Kept
private: npm token”. A key you paste into the message while such a card waits
goes on the card. Where the agent needs it no more, what you typed goes with the
card.

What an agent waits for that you do elsewhere, as signing in to a site, stands in
a line over the field: “Waits for you: Sign in at App Store Connect”, with
**Open** and **Done**. The list says the same, and over the agent's own Terminal
a line leads to its chat. An agent that yours asked for help may ask something
in turn: “Codex asks: Which colour?”. **Show** opens its card, where you answer
in your own words, go to its own chat or stop it; what you write in the chat's
field still goes to your own agent.

All of a conversation with Claude Code can go on elsewhere. **Continue as Work…**
in the chat's **…**, or where a limit stopped it, opens a copy of it under another
account of yours; **Continue on studio…** takes it to another computer, with its
code as it is. It says first what goes along, what stays and what it costs, and
a file that may hold a key stays unless you send it along. Over the field stands
how far it is, with **Keep It Here**, and then where it goes on, with **Open**.
What you send in the first one after that is asked about once, since the other
does not hear of it. An agent that needs another computer can ask you for this.

The last line of a conversation says what the agent does now and for how long.
What it thinks is such a line, too, and a tap opens its words. Over the field
stands the list of what it set out to do, where it keeps one, with the step it
is at and how much is done, such as “2/5”: a tap opens it there. Beside it
stands what works by itself, sub-agents and commands in the background, each
with its stop, unless all of it is in sight in the chat. **About** has two other ways to show the work than the one
described here: **All Steps** and **Messages Only**.

What the agent did between two things it said is one line, such as **Edited 2
files, ran 3 commands**, and a tap opens it to the steps; what runs, asks or is
still wrong stays in sight, and several edits of one file are one row. Three
sub-agents or more stand under one line, each by what it was given, with what
it does now or came back with. Where Claude Code goes on by itself as they come
back, that stays one with the turn that sent them off: one line stands over all
of it, and counts until the last is done. A message sent into the work parts a
long turn: what followed it folds under it by itself, as **Continued for 2 m ·
14 steps**.

A tap on a sub-agent opens all it said and did as a conversation of its own:
what it was asked, its steps and words as they come, and what it came back
with. The foot says how it stands and for how long, with its stop, then its
kind, its model and the tokens and tools it used; nobody writes to it, and what
it asks is asked in the chat. The title leads back to the main agent or on to
another, and one that it began itself opens the same way. An older Moonship on
the computer, or an agent that does not tell all of it, shows its report under
its line as before.

Tap a step to open it. What a command printed has its own colours there, as in
a Terminal, and long lines go on in the next row; while it runs its last lines
stand under it, also in the list of what works by itself. An edit shows its
whole change, with what is new within a line marked; tap the name of the file
over it to open that. What was read shows those very lines, a search each place
it found, a tool of a server what it was given and what came back, and a search
of the web its pages; a tap on a line or a place opens the file there. Hold a
step to copy its command, what it printed, or both.

**Find**, in the **…** menu, looks through the whole conversation, also where
it is folded away: it goes from the newest match to the older ones, opens what
holds them and lights up the words. **Your Messages**, in **About**, lists all
you wrote there, the newest first, and a tap leads back to one.

Hold a word to mark it, and more around it: **Quote** puts that into the
field. **…** under an answer says when it was and has **Reply**, **Fork from
Here** and **Continue with Another Agent**. A long text you paste is a file
beside your words: tap it to read it or to **Turn Into Words**. A “!” that you
type first makes the line a command to run, where the agent takes one.

**@** names a file of the project and **/** a command or a skill, wherever in
your words you are: the list over the field finds it by a part of its name,
also past a blank in that, and what you tap takes the place of what you typed.
**/model** and **/plan** within a message are done at once and leave the
message as it is. In a list a Return begins the next point or number, and on
an empty one it ends the list.

**@** names more than files: another conversation on that computer, open or
closed, by its title, one of its projects, or an agent. The agent you write to
gets the command that reads that conversation, or the way to that folder. What
your words name stands there as one thing with its sign, a file without the way
to it: one backspace takes it out whole, the caret goes past it, and while you
write a tap opens the file or that conversation. What you copy, and what the
agent reads, are the words as you wrote them.

What was typed into Claude Code's own Terminal and not sent stands in a line
over the field, and **Move Here** takes it into the field. The empty field says
what Claude Code proposes to say next, and the arrow at its end takes that.
Neither sends anything.

Tap a file that an answer names, `src/draw.rs:12`, to open it at that line. In
a project with several repositories it opens in the one it is in, also where
the agent names it from its own: `../server/src/draw.rs`. A PDF, a table, a
film, or a file outside the project is brought here to be looked at, up to
64 MB; from there it can be shared or saved.

A file you sent stands with your message by its name, its kind and size. Tap
it to open it; hold it to share it or copy its path. It is brought here once,
says how far it is, and another tap stops it.

Under a finished answer stand the files its turn changed, each by its name with
the lines it added and took out: tap one to see what that turn changed in it,
or the line over them for all. Beside them stands what ran in it:
**42 tests passed**, **1 of 43 tests failed** or **Tests passed before the
last change**. A tap opens **What Ran**: each run of tests, build and check
with how it ended and how long it took, the other commands, the pictures and
recordings, and what you allowed. Tap a run for all it printed, and the other
commands to see them in their turn. This is read from what the agent ran, not
from what it says. A computer with an older Moonship tells nothing of it.

A turn that failed says why in one sentence, with what helps beside it:
**Sign In**, **Continue**, **Compact**, **Choose Model…** or **Continue with
Another Agent…**, each only where it can be done. What the agent itself said of
it stands smaller under that, all of it at a tap. While a plan is used up, a
card over the field says whose it is, which limit and until when. **Go On at
14:00** has the agent go on then, once, also with the phone away; **Continue
With…** goes on now with another account or agent; and **Snooze Until 14:00**
takes the conversation out of the list for so long.

When an agent asks whether to start on its plan, tap a line of the plan and
write what it should know about that; a tap on another line in the sheet
takes those between along. The notes wait under their lines on this phone,
also without a connection. The card says how many go with your answer and
leads with **Keep Planning with 2 Notes**; a yes takes them along too. Where
the plan was answered elsewhere first, what you wrote stands in the field.

The pencil beside your last message, or **Edit from Here** where you hold any
other, goes back to before it and puts its words into the field. **Undo** in
the chat brings everything back until you send something. An agent in its own
Terminal does this too, and its Terminal shows it. Where it cannot, a line
over the field says why, with a button to its Terminal.

**Context**, among the Panels in a chat's Actions or by `/context`, says how
full the conversation is for every agent that tells it, and what fills it
where the agent says that too. **Sub-agents** lists those at work now, each
with its stop, then all that ended, those that one began under it, and a
workflow in its phases with how many are through; a tap opens what each did.
Below them are the types the agent may hand work to here: **Open** shows
the file a type is in, **Use** puts its name in the field, and **New
Sub-agent** makes one in the project. While they work on after an answer, the
line over the field says how many. A model or a mode that cannot be chosen
now stands dim and says why.

**MCP Servers**, there too or by `/mcp`, lists the servers of the agent, in
the chat of every agent. One of the list you keep on that computer says “Your
list”, and one this chat does not have says from when it will, or why not.
Where the agent allows it each is turned on and off there. You add a server,
try it and sign in to it on the computer, in Settings › MCP Servers.

A diagram an agent writes in Mermaid and a formula it writes in TeX stand in
its answer as pictures, drawn on the phone, also without a connection. Tap a
diagram, or **Open Large**, to see it over the whole screen, closer with two
fingers and with **Share**; **Show Text** brings its text. What cannot be
drawn stays text and says why.

A picture that an answer shows stands there where it is written, with its
words under it, and those it names in other words small below the answer. Tap
one to see it large, and swipe to the others of the conversation; hold it to
copy or share it. Where there is none to see it says why. A picture on the web
says where it is and comes with **Show Picture**: before that nothing is asked
of its server, which would learn that somebody reads the answer.

A page an agent drew into its answer, as a chart, stands there by its name
and under that as high as it is and in your colours, also while its computer is
away. A finger that goes up or down over it moves the chat; one that goes across
moves what is wide in it. Tap its name to see it over the whole screen, or beside
the chat where there is room: two fingers bring it closer, and **…** has **Share
Page…**, a file that any browser opens, and **Share Picture…**, all of it as it
stands. A page reaches neither your phone nor your computers, and loads from six
places alone, which keep scripts, styles and fonts for everybody. Where the app
cannot hold a script to those, a page with one waits for **Show Page**, which
draws those of its conversation until the app is closed. Copy and Reply take the
words around it alone. The computer needs Moonship 0.52 for this.

HTML that an answer has as code comes with **Show Preview** (0.53): the page as
it looks, in the place of its code. No script runs in it and nothing is loaded
for it. A remark, as a note or a warning, stands beside a bar in its colour;
what an answer folds opens with a tap; and a tap on the small number of a note
says that note, which stands at the foot too.

While an agent works with a page in its computer's browser, that page stands
small in a corner of the chat (0.53), with the last picture the agent took of
it. Drag it to another corner. Tap it to open the browser there; **X** has it
gone until the agent works in the browser in another turn. It never covers the
field, a card or the last line. A simulator or an emulator stands there live
([Devices](#devices)).

Over the field stand, one line each (0.53): that the agent takes much memory on
a computer that is short of it, with **Put to Sleep** where that can be done now;
that others were given the same task; and, where nothing else stands there, what
the extensions of Pi say of themselves, which a tap shows whole. **Compare** lists
the others with what each changed, its last tests and its last answer. **Keep
This One** says what the others hold, asks once and archives them: nothing is
deleted, and **Undo** brings them back. Sub-agents that began together have one
**Stop** for all of them.

Hold a file or a link in an answer for its menu (0.53): open it, open its changes
where the turn changed it, copy its path or address, or share it. **Share…** in the
**…** under an answer sends the whole of it to another app.

A conversation with a pull request says over the field how that stands (0.53):
its checks, conflicts, or that it is ready, with one button for what comes next.
**Fix** and **Resolve** put the task into the field for you to read and send;
**Merge** asks first. Beside it stand the goal Claude Code works on, with **End
Goal**, and the side questions that are still open: tap one to go there, **X**
closes it. **About** lists where a conversation came from and those that began in
it, and the servers it started, each with **Open** and **Stop**.

Your words have the whole width of the field (0.54). Under them stand **+**, who
answers, what it may do, the microphone and Send. A tap anywhere in the field brings
the keyboard. It grows with what you write up to two fifths of the chat, and the
button in the corner of a long text gives it nearly all of the height. A picture or
a file you copied is pasted as words are. Words you copy out of a field, and a
message of another chat, bring their quotes and files along. **:** with the name of
a skill puts what that skill says into your words.

A film or a recording that you sent, that an answer names or that a turn made plays
where it stands (0.54), one at a time. It comes from the computer a piece at a time,
as it is played. A film goes on in a small window as you leave the app. Where one
stands still, the button under it sends the picture that is seen with your next
message.

**Go On Here with** in the menu of who answers has another agent, or another
profile, go on in this chat with what was said (0.54). **Undo** takes it back until
you send something. **About** lists the scheduled tasks that write into the chat,
each with its pause, a run now and a way out of the chat. **Last Answers Only**, under
**Chats Show**, leaves the last answer of each turn, and a long press on a step hides
all steps of its kind. **New Work with This…** in the menu of a message takes its words
to the page of new work.

Two fingers on a chat make its words larger or smaller (0.53). **Text Size**, **Code
Size**, **Line Spacing**, **Typeface** and **Wrap Code** stand in **About**, under
Chats Show, and hold for all chats on this phone. The button in the head of a block
of code wraps its lines, or not, in that block alone; the head stays in sight while
you read down a long one.

Tap a quote over the field for **Add a Remark…**, which goes under that quote, and
**Show Where It Was Said** (0.53). A quote in a message you sent leads back, too.
A key you paste alone or as `NAME=value` stands there by its name and last four
letters: the agent learns where it lies, and neither the draft, the message nor
another device has it. It waits in this app's memory only, so paste it again after
a restart. You can send before a photo has finished loading: the message goes by
itself once its files are there, or waits for you if you write on. A video up to
50 MB can be sent; it goes as a file.

A long plan stands folded, with **Show All**, and **Save to Project** puts it into
the project as a file, asking before it takes the place of another (0.53). What a
scheduled task sent is one line that opens. **Fast Mode** and **Ultracode** are
switched where the model is chosen, if the agent has them.

New work starts its agent as a chat; choose **Terminal** beside the agent
if you want that, and the phone remembers it once it starts. Behind the
tabs' **+** the same choice is in **Open with Options…**. The round button
beside the field or the keys, on a foldable **Chat** and **Terminal** at its
side, goes on with the same conversation in its other form, also for one
typed in a shell. It asks first while the agent works.

## Start something

Hold **Start** for **Start and Stay Here** (0.53): the work begins and the page is
empty for the next. Hold the app's icon for **New Work** and your last three
conversations, which it does not name while the app is locked. A row's menu has
**Mark as Unread**, and a pencil at its end says that a draft waits there. The menu of
a chat's title pins it, snoozes it or marks it as done.

**+** over the list opens the page of new work for the project you are in, and
**New Work…** in the menu of a project the same page for that one. At its top
stand the three ways to begin:

- **Existing Project** works in one of your projects, on any of your
  computers. Tap its name for the list: type to find a project, a folder that
  is none yet or a repository of yours on GitHub, or paste a repository's
  address. **Open Folder…** and **Clone Repository…** stand at its foot.
- **New Project** needs a name and nothing else. It gets an empty folder of
  that name, with Git, beside your other projects. Tap its path to have it
  somewhere else.
- **No Project** works in your home folder, or in another one you choose, and
  adds nothing to your projects.

Under the name stand the computer, the folder, and a sentence where there is
something to know. Nothing is made, cloned or added before you press the
button, and the button says what it will do: **Create & Start**, **Clone &
Start**, **Add & Start**, or without a word **Create**, **Clone** or **Add**.
What only has to start has the arrow of a chat. Where something is missing the
button leads to it, as **Name It**, **Change the Name** or **Switch to It**.

Tap the computer to work on another one. A project that is there too goes on
in its folder there. One that is not is cloned there, and the page says what
stays behind: commits you did not push, changed files, and private ones as
`.env`. Where you have it in an unusual place, **It Is There Already…** points
to that. A computer with an older Moonship says so, with **Update It**.

What you clone has its chat at once: how much of it is there, **Stop**, and
your words, which wait and go in their order once the folder is there. Until
then each can be changed or taken back. If the clone does not come about, or
you stop it, the page is there again with all you wrote and the reason. An
agent asks first whether you trust the folder: the question names the
computer, the folder and the address it came from. Private files that stayed
behind on another computer can be ticked there; the phone brings them over and
keeps none of them. A folder that Moonship made for you is not asked about.

Under all that **Recent** holds the Terminals open in the project's folder that
have no row in the list, and its last conversations. Tap one to go on there, or
write what should be done and send it.

Over the field you see where the work goes. **Project Folder** works on the
files that are there: its line says the branch, how many files you have
changed, and who is at work in it now. **New Branch** has a folder of its
own and takes its name from your words; tap it once more to start from
another branch. Beside the agent, whose menu holds its profiles, the model
and the effort, stand **Chat** and **Terminal**. The page opens with the
project's default agent and place, else the computer's, else in the folder;
the computer has them in Settings › Projects. Where a plan is used up, the
page says which account starts instead, and that one does. Where Codex would
open in its Terminal and its commands go without the project's variables, it
says that too. With Terminal Only you need no words: a tab opens in the
folder.

What you sent stays in sight until the work is ready, then the app goes into
it; leave the page, and its row in the list says Starting… A start that
fails gives back everything you wrote, with the reason, and so does a tap on
its row. Your words go along as you switch between the three ways, projects
and computers. A file they name with **@** that is not where they go now is
named over the field, and an agent that is not on that computer in its own
place, where you choose another. What you leave unsent waits where it was meant
for, also when the app was closed, and words for the folder of a computer that
you took off the list go to no other one. On a computer without tasks the field
names the work.

From another app, **Share** and then Moonship takes words, links, pictures and files,
up to 32 MB at once, into a conversation or into new work (0.54), where they wait as a
draft. A link fills in the page of new work: `moonship://new?prompt=…`, also with
`agent`, `model` and `project`. It starts nothing, and the page says that a link wrote
the words; **Copy as a Link** makes one of what you wrote. Shortcuts and Siri begin
work, open a conversation, send a message once you have confirmed it, and say what
waits for you.

### A conversation becomes a project

What began in no project can go on in one. **Turn into Project…** is in the
**…** of such a conversation and in the menu of its row, and stands under an
answer in which the agent made a folder. The page has the conversation where
your words would be, and asks where it goes on: in the folder it works in or
made, just as that is; in a new, empty one; or in a project that computer has
already, with **Move to It**. A conversation stays on its computer.

It goes on there with all that was said. An agent that cannot take that along
goes on with a summary, and the page says so before. Files it made in your
home folder stay there, and are named. Under the conversation then stands
where it goes on, with **Undo** until something was sent there. Undo takes
back the move and no file. A message that was still waiting keeps waiting,
with **Send**, as it was written for the other folder. While the agent works
or waits for you the menu says what has to happen first. A shell needs no
page: the folder it stands in becomes the project.

## Review and ship

**Changes**, in the **…** of a session, opens over it: the branch and its
base, the pull request, the changed files, and the branch's commits. One
button at the foot names the next step; the others are in the page's own
**…**. Tap a file for its diff, or a commit for its files. Tap a line of a
diff to write a note on it; **Send 2 Notes to the Agent** hands them over.

A picture that was changed is shown before and after, one that is new or deleted by
itself (0.54).

- **Commit 4 Files…** opens the message at the foot, with the computer's
  proposal selected. The marks beside the files say which ones it takes.
  A message you leave half written is there when you come back.
- **Push 2 Commits** pushes at once; it asks first only when hooks run.
- **Open Pull Request…** asks for title, text and draft, into main. The
  pull request is a page of its own: its checks, the comments that wait
  for an answer, its files and commits, and **Merge…** once it can be.
- **Continue Merge** comes once no file is in conflict. Take one side of a
  file on its row, tap the file to settle it by hand, or hand them all to an
  agent. A file with no markers left says Resolved.
- **Delete Workspace…** says first what would be lost for good, then what
  still works there, then what goes and what stays.

## Several repositories

A project can have several Git repositories. They are added on the computer,
in the window or with `moonship projects repositories`, and the phone has them
as soon as the computer has. With one repository nothing of this is there.

**Changes** has a heading for each: its name, its files and lines, what waits
to be pushed, its pull request. The button at the foot is for one of them and
says which: “Commit 3 Files in web…”. That is the one with the strongest name.
Tap another heading to choose that one, and once more to fold it. A mark
beside a file chooses its repository too; a tap on the file opens its diff and
chooses nothing. A commit that leaves nothing in one goes on to the next with
changes. A message you leave half written waits in its own repository. More
than three without changes stand in one row, “5 more without changes”.

**…** has the steps of the chosen one and, at its end, those for all of them:
**Commit 4 Files in web and server…** and **Push web and server**. One message
goes to each; left empty, each gets one of its own. The first that refuses
ends it, and the line over the button says which went, why it stopped and
which it did not come to. Notes you write on lines in several of them go to an
agent in one message.

Each repository has its own pull request, “server #8” in the lists, and its
page leads to the one it goes with. A row of the list has the mark of the one
that needs a look first. **Files** has the repositories at its top, and its
search looks through all of them. In a chat the button under an answer counts
what changed in each, “6 files in web and server”, **What Ran** names the
repository of a command, and a message taken back takes the files back in all
of them or in none.

**New Branch** makes the branch in several of them, each in a folder beside
the others, and the agent works in all. Tap it once more for **Repositories**:
a tick for each, and at its right the branch it starts from. The next work has
the ticks as you left them. A repository you left out joins later: hold the
row of the work for **Add Repository**. **Delete…** says of each what is lost,
what goes and what stays.

## Browser and Screens

The browser gives the page the whole screen, with the address at its
foot. On an iPhone everything stands in that one row: close, back and
forward, the address and **…**. On a Duo, Close, **…**, back and forward
stand in the side column.

Press the address to write another, or a port of the computer. Meanwhile
the list shows the pages that are open and the servers that run on the
computer. Another path on the same server goes on in the page in front;
any other address opens in a page of its own, beside those already open.
Swipe a page to close it.

**The browser goes out from the computer.** `localhost:3000` is the server
that runs there, and a page that only its network or its VPN reaches opens
on the phone too. Under the address stands which computer it goes through.
While the computer is away its pages stay, and one that did not load comes by
itself once it is back.

**Another browser profile is one tap away.** The mark at the head of the
address is the page's [browser profile](../docs/browser.md#browser-profiles):
tap it and choose another, and the page opens again there. They are the
computer's profiles, the ones you see in its window: Default, Private, which
keeps nothing, and your own. The same menu has **Agents That May Use It**, **Use
Work for This Project**, **New Profile…** and **Browser Profiles…**, which the
computer's page in **…** has too. There you name a profile, give it a colour,
choose its agents and say which projects and agents always open their pages in
it. What you change is changed on the computer at once.

You sign in to a site once: that is kept on the phone, for each profile of each
computer by itself, and stays apart from what you signed in to on the computer.
**Sign Out on This Phone…** on a profile's page ends it for that profile, **Clear
Browser Data…** on the computer's page for all of them, and they go as you remove
the computer.

**…** holds Reload, Find in Page and Desktop Site, then Share… and
**Mark Up and Send to Agent**, then Close Page. When a page did not load,
one line over the address says why, with the way back. What a page asks by
its own script comes as the system's question, under the name of the page's
host.

<a id="find-computers-and-servers"></a>The browser lists the development
servers running on the computer: press one to see it. **Close**, under a
swipe of its row, closes its pages.

### Links

A link in a chat or a Terminal to a page of the computer itself, such as
`localhost:3000`, opens at once in that browser. For every other link you
are asked where:

- **Open on This Phone** opens it as your phone opens any link: in the app
  it belongs to, or in your own browser, where you are signed in.
- **Open via** the computer opens it in the computer's browser, here on the
  phone.

A sign-in that ends at a program on the computer, as Codex’s or an MCP
server’s does, arrives there by itself either way.

A Mac that you connected by its code needs Moonship 0.46 for this. Whether
phones may open web pages through it is a switch there, in Settings ›
Computers and Phones; it is on until you turn it off.

<a id="remote-desktop-and-live-windows"></a>**Screens**, in the **…** of a
Terminal, lists the screens, windows, browser pages and simulators of a Mac
that you connected by its code, each shown live.

**Take Control** turns a tap into a click, a held finger into a right click
and a moving one into scrolling. The first button of the row changes that
to dragging, or to a trackpad under the picture; the others are the Mac's
keys, a field for text, and the end of control. One device controls the
Mac at a time: the last that took it. Control ends with the picture and as
you leave the app; nothing stays pressed on the Mac.

## Devices

**Devices**, under **+** in a session and in the **…** of a Terminal, has the
simulators and emulators of the computer, live, wherever you are: an app that an
agent builds is in your hand while it is made (0.61). Nothing is set up for it,
and it stands there only where the computer has any. [All of it, on every
screen](../docs/devices.md).

The one that runs is in front at once. Touch it with as many fingers as you
like, also in from an edge. Its buttons stand under it, each with its name:
**Home Screen**, **Lock**, **Rotate** and **Keyboard** for an iPhone, **Back**,
**Home Screen** and **Recents** for an Android phone, **Fold** for one that
folds. **Full Screen** leaves the picture alone. On a phone on its side the
buttons go beside it, and on a half folded one they have the other half.

With **Keyboard** you write in the letters of your phone's own keyboard, whatever
language it has; over it stand the arrows, Tab, Esc and **Paste**. A keyboard that
is connected goes to the device once you touch it.

Those that run stand in a row over the picture, and the arrow at the top left
has all of them. Tap one to start it. **New Simulator…** and **New Emulator…**
make one of the computer's own kinds and systems, and a held row renames,
shuts down and deletes.

**…** has the rest: links, apps with what each may use, a picture to share, a
film of the screen, logs in a Terminal, light and dark, text sizes, places, Face
ID and more. Pictures and films come onto this phone, and you say where they go.
**Picture Quality** follows the line by itself; **Low Data** holds it small, as it
is on a connection that saves data. While the computer cannot be reached the page
says so, with **Connect**, and the device is live again by itself.

While an agent works with one in a chat, that device stands small and live in a
corner over it, as a page of the browser does, and what it ran there has **Show**
and the device's name. A tap opens it here. When an agent shows one while you use
another, a line says so and yours stays.

The computer needs Moonship 0.61, a Mac's code or an SSH address alike.

## Wide screens and keyboards

On an iPad or an open foldable, the list stays at the left, and tabs and
Terminal sit in one card. **Hide Sidebar**, the last sign of the list's top
row, puts the list away: the workspace has the whole width then, and its own
top row begins with the same sign, **Show Sidebar**, which brings the list
back. Where there is room for it, the sign beside **+** and **…** is **Show
Side Panel**: a panel at the right with **Changes**, **Pull Request**,
**About** and **Files**. Elsewhere they open in the Terminal's place. Both
stay as you left them, also after you fold or turn the device or close the
app. In book posture each half keeps to its side of the fold.

With a keyboard: ⌘N new work, ⌘T new tab, ⌘W close tab, ⌘P search, ⌘J next
waiting agent, ⌘F find, ⌘1–9 and ⇧⌘[ ⇧⌘] for tabs, ⌥⌘G Changes, ⇧⌘C copy
mode. In a chat Return sends, ⇧Return begins a new line, Esc stops the agent,
and ↑ in the empty field brings your last message back. Hold ⌘ to see the keys that
work where you are.

## More

**Pull Requests** are those open in your workspaces. **Projects** opens a
folder as one; a swipe renames it or takes it out of Moonship. One question
names the tabs that close and the rows and settings that go; its files stay.
**Usage** shows what each plan has left: every limit with a bar, a mark where
an even pace would stand, and when it renews. **Updates** lists Moonship and
the agents of each computer with their versions and updates them: one of them,
or all with **Update All**. What is asked for goes on there with the app closed.
With **Update by Itself** on, as it is at first, a computer installs new
versions itself, and the row in More counts only what needs you. **Moonship in
Your Agents** says which agents of a computer can use Moonship, with **Set Up**
where one cannot. **MCP Servers** has a card for each server in the lists of your
computers, with a switch for each computer: turn it on and the server goes there
and is tried, turn it off and it is taken away there. **Put on All** gives it to
every computer that lacks it. A key goes along only if you say so then, and the
phone keeps none of it.

A server that wants you to sign in opens its page in this phone's own browser and
comes back by itself (0.54).

**Settings** holds font and size, colors (System, Light, Dark, OLED or an
imported Ghostty or iTerm theme), the key bar, talking instead of typing,
notifications, lock, **Kept Chats** and What's New. Kept Chats says how much of your
chats this phone keeps and clears it. **Key Bar** shows the row as the Terminal has it: take a key
out, put another in, or drag one to its place, on a foldable past the hinge
too.

## Build and install

Use an Apple Silicon Mac with Xcode 27.2, an iOS 27.1 runtime, rustup,
Go 1.27.5 and Python 3. `prepare.sh` builds the engine, the library that draws
diagrams and formulas (`draw/`, whose pinned crates Cargo fetches once) and the
one that joins a Tailscale network (`tailnet/`, whose pinned modules Go fetches
once), fetches the
pinned packages and generates the project from `project.yml`; run it again
after adding or removing files. `install.sh` puts a build on a device that
Xcode knows.

```sh
mobile/Scripts/prepare.sh && open mobile/Moonship.xcodeproj
DEVELOPMENT_TEAM="$TEAM_ID" mobile/Scripts/install.sh "$PHONE_UDID"
```

## Verification

Use a dedicated simulator. The UI flows run against a disposable SSH
server on localhost with its own Moonship, ended afterwards.

```sh
(cd mobile/Bridge && swift test)
xcodebuild test -project mobile/Moonship.xcodeproj -scheme Moonship \
  -destination "platform=iOS Simulator,id=$SIMULATOR_UDID" -only-testing:MoonshipTests
mobile/Scripts/integration.sh
MS_TEST_PROJECTS=1 MS_TEST_BIN="$PWD/target/release/moonship" \
  mobile/Scripts/ui.sh "$SIMULATOR_UDID" -only-testing:MoonshipUITests/Flows
cargo +1.100.1 test --locked --release -p moonship-mobile
```

The unit tests hold the list, names and settings to the desktop's rules
and to settings saved by earlier versions. The flows open a workspace, go
back with the edge swipe, start new work, commit from Changes and visit
Notifications, Tasks and a wide screen. `MS_TEST_BIN` picks the Moonship
serving the test computer; Changes and New Work need one
that knows `projects ship`. With `MS_TEST_REPOSITORIES=1` it also has projects
with several Git repositories, for the flows that are about those. `verify.sh`
checks a signed build, its Turkish strings and its licenses.
