# The browser

Chromium comes with Moonship and updates with it. A page is a tab of the
workspace, like a Terminal, or it stands beside one Terminal. You and the
agents in Moonship's Terminals use the same pages, each agent in the [browser
profiles](#browser-profiles) you open to it. A workspace on another computer
has [a browser of its own](#the-browser-of-another-computer).

The keys here are a Mac's. On Linux, Ctrl takes the place of ⌘ (see
[Linux](#linux)).

## Open a page

- **+ ▸ Browser**, **View ▸ New Browser Page**, or ⌘T while you type in a
  page: a new tab, in front, with the cursor in the address.
- A link to this computer, or a development server from Search: the page
  opens beside the Terminal or the chat it was pressed in when both keep 480
  points, else as a tab in front. See [Links](#links).
- A link that opens a new page, or a popup, becomes a tab right after the
  page it came from.
- ⇧⌘B goes to the page you used last in this workspace, or opens one. From a
  page, ⇧⌘B goes back to the Terminal.
- A page you close can come back for eight seconds: **Undo** in the window's
  corner, or ⇧⌘T, shows it as it stood, with what you typed in it. After that
  ⇧⌘T opens the page you closed last again, where it was: beside its Terminal
  or as a tab between the same two. Moonship remembers the last ten until it
  quits, and no private page. One whose site asks before you leave it closes
  once you answer, and **Reopen** stands in the corner.

Chromium's own toolbar stays at the top of each page: back, forward, reload,
the address and its menu. A site that lets nobody in without a name and a
password, as a staging site does, asks for them in a window of its own.

## Links

A link opens in the same browser wherever you press it: in a chat, in a
Terminal with ⌘ held, in the bell's list, on a commit or a pull request, in a
list or in a file.

| The link | A click | With ⇧ |
| --- | --- | --- |
| A page of this computer, as a development server says it: `localhost`, `127.0.0.1`, `[::1]`, this computer's own name or address | In Moonship | In your default browser |
| Every other page | In your default browser, where you are signed in | In Moonship |

Right-click a link in a chat or a Terminal for **Open in Moonship**, **Open
in Default Browser** and **Copy Link**. In a chat or a Terminal of another
computer `localhost` is that computer: such a link opens in [its
browser](#the-browser-of-another-computer), and so does one to an address of
its own network. In your default browser it opens through a port of this
computer (see [Development servers](#development-servers)). A sign-in that a
program of that computer began, and that comes back to `localhost`, comes back
to that computer from your default browser too. Where Moonship has no browser,
every link opens in your default browser.

In a chat a number is a link too, `#12` where the repository of the folder is
on GitHub, `team/orbit#12` anywhere. Rest on one for what it is: its title, how
it stands, who began it and how its checks go. A pull request of the
repository you work in opens on its page in Moonship, everything else on
GitHub. Right-click the address or the number of a pull request for **Open
Pull Request**, and for **Add to Chat** or **Remove from Chat**.

On a phone, see [Browser and Screens](../mobile/README.md#browser-and-screens).

## Tabs and the page beside a Terminal

A page's tab has a globe, its title and a cross. ⌃Tab, Search and the tab's
place in the strip work as for a Terminal. Right-click it for Reload, Copy
Address, Open in Default Browser, Move to Right Split, Move to Bottom Split
(or Move Back to Tabs) and Close.

Drag a page's tab onto an edge of a Terminal to put it beside that Terminal.
Drag a page by the line over it back into the strip to give it a tab again.
One page stands beside a Terminal at a time: another one that goes there
takes its place, and the earlier page becomes the tab right after.

**A page over the whole window.** Press the button with the two arrows in the strip,
or at the end of the page's line where it stands beside a Terminal, or ⇧⌘↩: the
list, the panel and the Terminal beside it make way, and the page has all of the
window under its tabs. The same press brings them back, and so do ⌘B, the panel's
key and another tab in front. **Fill the Window** in the page's **…** does it too.

A page belongs to the workspace you opened it in, and goes with it into [a
window of its own](projects.md#open-it-in-a-window-of-its-own) and back as it is:
what you typed in it stays, and nothing loads again. It stays until you close
it, even when the Terminal that opened it closes. When a workspace has only
pages left, they are its tabs; closing the last one leaves the workspace as
closing its last Terminal does. Pages end when Moonship quits and are not
restored.

## The page's menu

**…** stands in the strip while a page is in front, and at the end of its
line while it stands beside a Terminal:

| Item | What it does |
| --- | --- |
| Point at Elements | On macOS: press parts of the page one after another, then **Send 2 Elements…** in the line over it. A card takes a note on each and sends them, to a chat with their pictures or to a Terminal as words. On Linux it is Point at an Element: click one part, and agents read it with `browser picked`. |
| Mark Up Screenshot… ⇧⌘M | Draw on a picture of the page and share it with agents. |
| Record Page | Up to 60 seconds of the page, silent. The tab shows a red dot. |
| Find in Page… ⌘F | Chromium's find bar. On macOS. |
| Reload Without Cache ⇧⌘R | The page again, nothing taken from the cache. On macOS. |
| Mute Page, Unmute Page | The page's sound off or on. On macOS. |
| Size | Full Size, Phone Size (390 × 844) or Tablet Size (768 × 1024). |
| Profile | The same menu as [the button of its profile](#change-it-on-the-page). |
| Developer Tools ⌥⌘I | Chromium's tools for the page. |
| Open in Default Browser | The address, in your own browser. |
| Fill the Window ⇧⌘↩ | [The page over the whole window](#tabs-and-the-page-beside-a-terminal), and back. |
| Put Beside Terminal, Move to Its Own Tab | Where the page stands. |

Stop Recording, Review Capture… and Stop Sharing Capture are there while
there is something to stop or review.

**Mark up a screenshot.** Draw a box or an arrow, write with the pen or click
to place a numbered pin. ⌘Z undoes a mark and ⇧⌘Z redoes it. **Cover** hides
a part of the picture; a covered picture leaves out the page's address.
**Share with Agents** makes this version readable by every agent, and ⌘↩ does
the same from the note; **Update Share** shares your later changes. The rest
is behind **…**: **Save…** (⌘S) and **Copy Image**, and of a picture that is
shared **Copy Request**, which puts a request for it on the clipboard, and
**Revoke**, which takes it back from the agents. Closing the editor keeps the
draft on the page for Review Capture…

## Browser profiles

A **browser profile** keeps its pages' cookies, storage and cache apart from
every other one's: a site you are signed in to in one is signed out in the
others, so you can be signed in to the same site twice, as two accounts. Two
profiles are always there:

- **Default**, where pages open until you choose otherwise.
- **Private**, which keeps nothing. Its pages share their sign-ins while any
  of them is open; when the last one closes, its cookies, storage and cache
  go.

The others are yours, up to 24. They belong to the computer they were made on:
its windows, a window of another computer that is connected with it and your
phone all show the same ones, and each of them can add and change them.

### Change it on the page

The button with the mark of the page's profile stands over every page: in the
strip, or on the page's line beside a Terminal. A profile of yours has its first
letter on its colour, Default a head, Private a hat and glasses. Press it, or
**⌥⌘B**, and choose another: the page opens again there at its address, in its
place, and an agent that works with it goes on. If you typed something in the
page it stays, and the other one opens beside it.

The same menu has:

- **From Your Browsers**: the profiles of your [Chrome and other Chromium
  browsers](#use-a-profile-of-your-chrome).
- **Use Work for This Project**: pages of this project, an agent's too, open in
  this profile from now on. Press it again to end that.
- **Agents**: [who may use it](#choose-which-agents-may-use-it).
- **New Profile**: the page goes into it at once. **Name It** in the corner
  gives it a name.
- **Browser Profiles…**, which opens Settings.

On a phone the same mark stands at the head of the address. See [Browser and
Screens](../mobile/README.md#browser-and-screens).

### Choose which agents may use it

Each profile says which agents may use it, by the profile the agent runs with:
your Claude Code of work and your own are two. **Agents** in the menu has
**Every Agent**, **Only You**, and a tick for each. Settings › Browser has the
same as switches, with two more:

- **Agents you add later**: whether a new one may use it too.
- **Always here**: the agents whose pages open in this profile, whatever their
  project says. It opens the profile to them.

A new profile is open to every agent until you change that. An agent opens pages
in the profiles that are open to it, and sees and uses those that stand there. Of
a page in another profile it sees that there is one and in which, and neither its
title nor its address. What you hand over yourself from such a page, a marked-up
picture or an element you pointed at, it gets.

When an agent wants a page in a profile that is closed to it, it is told to say
what it needs it for. The window says so as well, “Codex wants to use a page in
the browser profile Bank.”, and **Allow** opens the profile to it.

This holds for what agents do with Moonship's browser. An agent that may run any
command on your computer runs as you, and could read what your browsers keep on
the disk without it. Its own sandbox and permissions are what keep it from that.

### In Settings

**Settings › Browser** has every profile: **View ▸ Browser Profiles…** and Search
open it too. **New Profile** is at its top. The profiles are at its left; the one
you choose is at its right:

- **Name**, at most 48 characters. Leaving the field keeps it.
- **Colour**, one of eight. The profile's pages show it as a dot on the globe
  of their tab.
- **May use it** and **Always here**, [above](#choose-which-agents-may-use-it).
- **Open new pages in this profile**: a page you open yourself goes there,
  unless its project has a profile of its own.
- **Choose…** beside Projects ticks the projects whose pages, an agent's too,
  open in this profile. A project's own menu in the list offers the same
  choice.
- **Import Cookies…**, below.
- **Clear Data…** signs every site of the profile out: its cookies, storage
  and cache go once you say so. Its pages stay open.
- **Delete Profile…** asks first and closes its pages. Projects that used it
  open their pages where new pages open.

A page's tab tells whose it is: the plain globe for Default, a coloured dot
for a profile of yours, a hat and glasses for Private. Rest the pointer on
the tab to read the profile's name.

**A private page** opens with **View ▸ New Private Browser Page** (⌃⌘N) or
**New Private Page** on the Private profile. In a workspace of another computer
it goes out from that computer, as every page there does.

## The browser of another computer

A workspace on a [connected computer](bridges.md) has **that computer's
browser**, as it has its Terminals and its files, and you use it here, in this
window:

- A page is a tab beside that computer's Terminals, whether you opened it
  (**+ ▸ Browser**, ⌘T, ⇧⌘B, a press on a link to one of its servers) or an
  agent there did. The agent and you see the same page: sign in where it
  cannot, and it goes on.
- **What the page asks for goes out from that computer.**
  `http://localhost:3000` is the server that runs there, its network and its
  VPN are the ones that are reached, and a sign-in that comes back to
  `localhost` arrives at the program there that waits for it. Nothing of it
  goes out from this computer: what only this computer reaches, its own
  `localhost` first of all, such a page does not reach.
- **It has profiles and sign-ins of its own.** The menu of a page's profile
  begins with that computer's, the ones you see on its own screen, too. What
  you sign in to there from here is kept on this computer, for each of them by
  itself and apart from your own profiles', so you sign in to a site once here.
  The agents of that computer reach the pages of the profiles that are open to
  them, and no other page of yours.
- **Your profiles on this computer** come after them in that menu, under **On
  This Mac** or **On This Computer**: the page goes out from this computer from
  then on, and that computer's agents do not see it.
- While that computer is not connected its pages stay as they are. They go on
  once it is back, and what broke off is loaded again.
- A page that another window of Moonship shows, as one on that computer's own
  screen, is a quiet tab here, **Open on studio**. Press it to take the page
  here: it opens at its address. What was typed in it stays there, which the
  tab says before you press it.

**Settings › Browser** lists these browsers under **Other Computers**: which
pages are open in each, and **Clear Data…**, which signs every site out. What
is signed in to in a browser on that computer itself stays. All of it goes as
you remove the computer.

A file you download in such a page is saved on this computer. A video call in
one works only where its service can do without UDP: nothing of the page goes
out past that computer.

## Use a profile of your Chrome

The menu of a page's profile lists the profiles of your own browsers under **From
Your Browsers**, by the names they have there: “Chrome · Work”. It knows Chrome,
Brave, Microsoft Edge, Chromium, Vivaldi, Opera and Helium, on a Mac also Arc,
Dia, Comet and ChatGPT Atlas, and the beta and developer versions of most.

1. Choose one. A card says what will happen; until you press **Use It** nothing
   of that browser is read but the names of its profiles.
2. **Agents may use it, too** is not ticked: the profile is yours alone, and you
   can open it to an agent whenever you like.
3. Its cookies, and what its sites keep in local storage and databases, are
   copied into a browser profile of its own here. The page opens in it, signed
   in as you are there.

The first time, macOS asks for the key to that browser's cookies: with **Always
Allow** it asks once. From then on the profile is one press away like any other.
**Bring Sign-ins from Chrome Again** in the same menu takes them once more, for
when a site has signed you out here. In a workspace of another computer the
profile is made on that computer, and the sign-ins are kept here.

Your browser stays as it is: it may be open meanwhile, and nothing is ever
written into its folder. Passwords, extensions and history do not come along. A
site that ties a sign-in to the browser it was made in asks you to sign in here
once.

## Bring single sites along

**Import Cookies…** (View, a profile in Settings › Browser, or Search) copies
the cookies of the sites you choose from another browser of this computer into a
profile. Nothing is read until you choose a browser.

1. The browsers that keep cookies are listed, each of their profiles on a
   row: those [above](#use-a-profile-of-your-chrome), Firefox and Zen, and
   Safari on a Mac. A browser Moonship cannot read whole is not listed.
2. Choose one: its sites are listed with how many cookies each keeps, the
   most first. **Nothing is ticked.** Tick the sites you want, or search and
   **Tick All Shown**.
3. **Import 3 Sites** replaces the profile's cookies of those sites, and no
   others. Its open pages load again, signed in.

Chrome and the browsers made like it seal their cookies with a key in your
keychain: at Import, macOS asks whether Moonship may use it. Choose
**Allow**; refused, the page says so and offers **Try Again**. Safari's
cookies need **Full Disk Access** for Moonship, and the page says where to
give it. A browser that is running is read as it is on disk, so what it
signed in to in its last minute may not come yet. The end says how many
cookies of how many sites came, and which were left out because Chromium
would not take them. The cookies are copied on this computer and go nowhere
else.

## Sound and errors on a page's tab

On macOS, a page's tab shows a **speaker** while the page plays sound. Press
it to mute the page; a muted page shows the speaker crossed out, and
pressing it again lets the sound play. **Mute Page** and **Unmute Page** are
in the page's **…** and the tab's menu too.

A red **count** on the tab tells how many errors the page logged since it
loaded. Press it for the list, newest first, with **Copy** for one,
**Copy All Errors** and **Developer Tools**.

Zoom (⌘+, ⌘−, ⌘0) is kept per site in each profile, and a download asks
where to save its file.

## Keys

| To | Press |
| --- | --- |
| Go to the page used last, or back to the Terminal | ⇧⌘B |
| Open a new page while you type in one | ⌘T |
| Bring back what you closed last | ⇧⌘T |
| Open the page in another browser profile | ⌥⌘B |
| Open a private page | ⌃⌘N |
| Reload without the cache | ⇧⌘R |
| Find in the page | ⌘F |
| Select the address | ⌘L |
| Close the page | ⌘W |
| Go back or forward | ⌘[ or ⌘] |
| Open a link of a Terminal, or in the other browser | ⌘-click, or ⇧⌘-click |
| Open a link elsewhere, or in the other browser | Click, or ⇧-click |
| Mark up a screenshot | ⇧⌘M |
| Open Developer Tools | ⌥⌘I |
| Go to the next or previous tab | ⌃Tab or ⌃⇧Tab |
| Resize the split | Drag the line between them, or ⌃⌘ and an arrow |
| Balance the split | Double-click the line, or ⌃⌘= |

In a page, the window's own keys (Search, the tabs, ⇧⌘B) work as in a
Terminal.

## Development servers

**View ▸ Open Development Server…**, **Servers** in Search, or a press on “3
servers” in the bar at the bottom lists the development servers of every
connected computer, by port, workspace and tool, those of the computer in front
first; the bar counts these alone. Return opens one in Moonship,
beside your Terminal when there is room. **→**, or a right click, offers your
default browser, **Copy Address** and **Use HTTPS**. A server of another
computer opens in that computer's browser, by its own address there. Your
default browser reaches it through a port of this computer, until **Stop
Forwarding**.
Discovery uses `lsof` and lists the tools you run on ports 1024 and above.

## What an agent can do

**An agent in a Moonship Terminal can use every page of its computer's browser
that is in a profile [open to it](#choose-which-agents-may-use-it)**: its
signed-in sites, cookies and what forms hold. A command you type in a Terminal
yourself reaches them all. An agent on another computer reaches [that computer's
pages](#the-browser-of-another-computer) and no others. A page an agent opens
goes into the profile you gave that agent, else its project's, else the one new
pages open in; where that one is closed to it, into the first that is open.

```sh
page=$(moonship browser open http://localhost:3000/)
moonship browser wait "$page"
moonship browser snapshot "$page"
moonship browser screenshot "$page" ./page.png
moonship browser list
```

- `browser open --profile <name> <url>` opens the page in another profile,
  by its name or id; `browser profiles` lists them as JSON rows of `id`,
  `name`, `allowed` (open to the agent that asks) and `default` (where its
  pages open). `browser list` gives each page's `profile`, and of a page in a
  closed one nothing else but `"allowed":false`.
- `browser open` puts the page beside the agent's own Terminal when both
  keep 480 points and no page stands there yet; else it opens a tab after
  the agent's, behind. It never takes the keyboard. `open --background`
  always opens a tab behind.
- While an agent works with a page, its tab shows the agent's star and its
  name after the title. Two seconds after its last command, the globe
  comes back.
- `browser list` tells each page's number, the Terminal that opened it
  (`terminal`), whether it is shown now (`visible`) and which page
  `current` means for the caller: the one it opened and saw last, or else
  the only page shown, which it may only read. Use the number to act on a
  page another Terminal opened.
- `browser show <page>` brings a page in front.
- You may look at an agent's Terminal from another computer. Its page then
  opens in the window there, which `browser open` and `browser status` say
  (“In the window on MacBook.”), and every command goes on as before. Where no
  window could show a page, `open` says so, and the agent tells you the address.
- An agent's clicks, keys and scrolling reach a page behind another too. No
  page is drawn while it cannot be seen, and none takes input before it was
  drawn once: so the page counts as seen while the agent works with it and
  shortly after, on macOS for a minute, and the input waits for its first
  frame. If none comes within five seconds, as while a stylesheet is long in
  coming, the input is sent, and told as done only if the page took it.
- `browser feedback` and `browser attachment` read what you shared. On
  macOS, `browser elements <page>` reads the elements you pointed at one
  after another and have not sent yet: each with its `selector`, `tag`,
  `text`, `html` (values and secrets left out), `styles` that are not
  defaults, `rect`, `role`, `name`, `note` and the `picture` file cut from
  the page. On Linux, `browser picked <page>` reads the one you pointed at.
- `browser record <page> start` and `stop <path>` record a page that is
  shown. Pressing Stop Recording yourself ends an agent's recording without
  a file.

`moonship browser help` lists every command, and [Agent tools](agent-tools.md)
the MCP tools. Chromium's own settings and extension screens are yours: an
agent can show and close them, but not script or type in them.

## Linux

Ctrl takes the place of ⌘ and Alt the place of ⌥, but Ctrl+Shift+T opens a
new tab: **Reopen Closed Tab** is in the main menu after **Close Tab**, and
the rows a Mac has under View are under **Browser**. **Switch Browser Profile…**
has no key of its own there: Settings › Keyboard Shortcuts gives it one.
Chromium draws no toolbar of its own on
Linux: Moonship's address row has back, forward, reload and the address, and
a menu at its end with **Manage Extensions…** and **Visit Chrome Web
Store…**, which open in a separate Chromium window of the page's profile, for
Private of Default.
Chrome and the browsers made like it seal their cookies with a key in the
desktop's key ring, which asks you where it is locked.
Recording needs the system's FFmpeg with libx264 or libopenh264.

## Costs

Chromium starts with the first page. Closing the last page frees its
renderer; the framework and some helper processes stay until Moonship quits.
[The browser's design](adr/0008-chromium-in-the-app.md) tells of memory and
isolation.
