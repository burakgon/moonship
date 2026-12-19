# The browser

Chromium comes with Moonship and updates with it. A page is a tab of the
workspace, like a Terminal, or it stands beside one Terminal. You and every
agent in a Moonship Terminal use the same pages.

The keys here are a Mac's. On Linux, Ctrl takes the place of ⌘ (see
[Linux](#linux)).

## Open a page

- **+ ▸ Browser**, **View ▸ New Browser Page**, or ⌘T while you type in a
  page: a new tab, in front, with the cursor in the address.
- ⌘-click a link in a Terminal, or open a development server from Search:
  the page opens beside that Terminal when both keep 480 points, else as a
  tab in front. ⇧⌘-click opens the link in your default browser instead.
- A link that opens a new page, or a popup, becomes a tab right after the
  page it came from.
- ⇧⌘B goes to the page you used last in this workspace, or opens one. From a
  page, ⇧⌘B goes back to the Terminal.
- ⇧⌘T opens the page you closed last again. Moonship remembers the last ten
  until it quits.

Chromium's own toolbar stays at the top of each page: back, forward, reload,
the address and its menu.

## Tabs and the page beside a Terminal

A page's tab has a globe, its title and a cross. ⌃Tab, Search and the tab's
place in the strip work as for a Terminal. Right-click it for Reload, Copy
Address, Open in Default Browser, Put Beside Terminal (or Move to Its Own
Tab) and Close.

Drag a page's tab onto an edge of a Terminal to put it beside that Terminal.
Drag a page by the line over it back into the strip to give it a tab again.
One page stands beside a Terminal at a time: another one that goes there
takes its place, and the earlier page becomes the tab right after.

A page belongs to the workspace you opened it in. It stays until you close
it, even when the Terminal that opened it closes. When a workspace has only
pages left, they are its tabs; closing the last one leaves the workspace as
closing its last Terminal does. Pages end when Moonship quits and are not
restored.

## The page's menu

**…** stands in the strip while a page is in front, and at the end of its
line while it stands beside a Terminal:

| Item | What it does |
| --- | --- |
| Open in Default Browser | The address, in your own browser. |
| Point at Elements | On macOS: press parts of the page one after another and write a note on each. Done Pointing opens the card that sends them, to a chat with their pictures or to a Terminal as words. On Linux it is Point at an Element: click one part, and agents read it with `browser picked`. |
| Mark Up Screenshot… ⇧⌘M | Draw on a picture of the page and share it with agents. |
| Record Page | Up to 60 seconds of the page, silent. The tab shows a red dot. |
| Full Size, Phone Size, Tablet Size | The page at its own size, 390 × 844 or 768 × 1024. |
| Developer Tools ⌥⌘I | Chromium's tools for the page. |
| Put Beside Terminal, Move to Its Own Tab | Where the page stands. |

Stop Recording, Review Capture… and Stop Sharing Capture are there while
there is something to stop or review.

**Mark up a screenshot.** Draw a box or an arrow, write with the pen or click
to place a numbered pin. ⌘Z undoes a mark and ⇧⌘Z redoes it. **Cover** hides
a part of the picture; a covered picture leaves out the page's address.
**Share with Agents** makes this version readable by every agent, **Copy
Request** puts a request for it on the clipboard, and **Update Share** shares
your changes. Closing the editor keeps the draft on the page for Review
Capture…

## Keys

| To | Press |
| --- | --- |
| Go to the page used last, or back to the Terminal | ⇧⌘B |
| Open a new page while you type in one | ⌘T |
| Open the page closed last again | ⇧⌘T |
| Select the address | ⌘L |
| Close the page | ⌘W |
| Go back or forward | ⌘[ or ⌘] |
| Mark up a screenshot | ⇧⌘M |
| Open Developer Tools | ⌥⌘I |
| Go to the next or previous tab | ⌃Tab or ⌃⇧Tab |
| Resize the split | Drag the line between them, or ⌃⌘ and an arrow |
| Balance the split | Double-click the line, or ⌃⌘= |

In a page, the window's own keys (Search, the tabs, ⇧⌘B) work as in a
Terminal.

## Development servers

Search for `localhost`, or choose **View ▸ Open Development Server…**, to see
the development servers of the computer in front, by tool and port. Choose
HTTP or HTTPS with ← and →. Return opens it in Moonship, beside your
Terminal when there is room. A server of another computer is reached through a port of this one: open it
in Moonship, in your default browser, or copy its address. Discovery uses
`lsof` and lists the tools you run on ports 1024 and above.

## What an agent can do

**Every program in a Moonship Terminal can use every page,** in the browser
profile the page is in: its signed-in sites, cookies and what forms hold. On
macOS a page an agent opens goes in the profile of its Terminal's project,
else in the one new pages open in; on Linux every page shares one profile.

```sh
page=$(moonship browser open http://localhost:3000/)
moonship browser wait "$page"
moonship browser snapshot "$page"
moonship browser screenshot "$page" ./page.png
moonship browser list
```

- `browser open --profile <name> <url>` opens the page in another profile,
  by its name or id; `browser profiles` lists them as JSON rows of `id`,
  `name` and `default` (where new pages open). `browser list` gives each
  page's `profile`. Both are of macOS.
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
- `browser picked`, `browser feedback` and `browser attachment` read what
  you pointed at or shared. On macOS, `browser elements <page>` reads the
  elements you pointed at one after another and have not sent yet: each
  with its `selector`, `tag`, `text`, `html` (values and secrets left
  out), `styles` that are not defaults, `rect`, `role`, `name`, `note` and
  the `picture` file cut from the page. `browser record <page> start` and `stop
  <path>` record a page that is shown. Pressing Stop Recording yourself
  ends an agent's recording without a file.

`moonship browser help` lists every command, and [Agent tools](agent-tools.md)
the MCP tools. Chromium's own settings and extension screens are yours: an
agent can show and close them, but not script or type in them.

## Linux

Ctrl takes the place of ⌘ and Alt the place of ⌥. Chromium draws no
toolbar of its own on Linux: Moonship's address row has back, forward,
reload and the address, and a menu at its end for Manage Extensions and the
Chrome Web Store, which open in a separate Chromium window of the same
profile. Recording needs the system's FFmpeg with libx264 or libopenh264.

## Costs

Chromium starts with the first page. Closing the last page frees its
renderer; the framework and some helper processes stay until Moonship quits.
[The browser's design](adr/0008-chromium-in-the-app.md) tells of memory and
isolation.
