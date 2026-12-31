# Ship Chromium inside Moonship.app

People need to open a link where they work, see a local site as Chromium
renders it and let an agent drive that same page. Blink, V8, the browser
UI, the renderer sandbox and DevTools all come from the Chromium Embedded
Framework (CEF). This amends [ADR-0001](0001-rust-and-the-os-only.md)
for the browser. The terminal keeps its Rust and macOS dependencies.
One bundle contains everything. The app and its nested code are signed
with the same identity. Existing users receive Chromium with their next app update.

## Window and lifetime

The App loads a small Objective-C adapter from its own signed bundle
before creating NSApplication. This installs the application subclass
CEF needs for event dispatch. The first page loads the framework, starts
the message pump and launches sandboxed helper processes. CEF runs on
the AppKit main thread. The Core and Keeper never load it.

A call to CEF's pump ends after ten milliseconds. CEF does not say that
it left some work, and until that is done it asks for no other call,
whatever a page or the network sends it. So a call that took that long is
followed by another. Before, once a page had written 5,000 lines to its
console, no page loaded any further until a command or a press came.

CEF's Chrome style on macOS requires a CEF Views window. Each page
has a frameless child window. Chrome owns its toolbar and content.
Chromium's BridgedContentView intercepted mouse presses on AppKit
controls placed above that toolbar in the same window, so Moonship
draws nothing over a page: its tab, and the line over a page beside a
Terminal, belong to Moonship's own view. Some Chromium popups omit the
toolbar.

Since 0.17 a page is a tab of the strip like a Terminal, or it stands
beside one Terminal as a Pane of its Split (ADR-0018). The App decides
where each page goes; the adapter only reports what Chromium does and
obeys, by page number: `open`, `new`, `close`, `focus`, `title`,
`origin`, `menu`, `perform` and `activity`, and a layout of
`number,x,y,width,height,corners` for the pages shown. A page has a
local row key that is never a Terminal's number. It belongs to the
workspace it was opened in and stays until it is closed, also when the
Terminal that opened it closes. Dragging a tab or a page's line changes
the layout without recreating the BrowserView; during a drag the native
views stay attached and dim so the Metal preview can show through.

The Core still owns the Terminal tree. Positions sent to it count only
tabs that hold a Terminal, and a page never becomes a Core focus. The
App sends native rectangles only when the layout changes. Pages have no
PTY or Handoff data.

Only the pages the window shows are attached. Switching tabs or opening
an overlay detaches covered pages. The window's own keys typed in a page
(the tabs, Search, ⇧⌘B) go to the menu bar, so a page needs no command
numbers of its own; ⌘T in a page asks the App for another page. Linux has no
menu bar to ask: there the App tells the adapter the keys of its commands,
and the adapter answers with the command. It passes on no key, for one that
the window has no use for would be typed in the Terminal behind the page. The
keys that put the browser beside a session go to the site first, and Chromium
says when it left them alone.

Some Chrome menu commands create a top-level Chromium window outside
CEF's popup delegate. The App handles the Web Store and browser utility
pages as managed tabs after the menu callback returns. This keeps
their windows in the same focus and shutdown lifecycle. The signed
integration test opens the Chrome menu and selects its Extensions
submenu through the native accessibility tree.

A local 0.1.7 Apple Silicon build occupied about 334 MiB. In one short run
of the isolated test app on an M5 Max, the physical footprint of the
App and its browser helpers was 52 MB before first use, 378 MB with one
local page and 236 MB a few seconds after closing it. These fixture-specific
readings exclude the Core, Keeper and terminal programs. CEF shuts down once,
after the last browser and window close at App termination. Browser
tabs and their state are outside terminal Handoff.

On macOS Chromium's framework brings an allocator that takes malloc's
first place for the whole App as it is loaded. For a moment the system's
zone is out of the list then, and a block freed on another thread ends the
process. `Zone.h` puts a stand-in in the first place before, with the name
Chromium's own programs use, and the system's zone stays in the list. The
native integration test loads Chromium while other threads allocate.

The Metal view accepts the first mouse press when a Chromium child
is attached and Moonship is active. This delivers the press to a terminal,
its header or a Sidebar row without requiring a second click. The native
integration test sends events into both windows through NSApplication
and verifies input in the real terminal.

The Chrome menu can keep mouse capture and address suggestions during
its closing animation. A click outside the popup goes through AppKit
once. If Chromium still owns the key window after dispatch, Moonship
hands focus back to the parent and restores the browser when the press
was inside it. An AppKit page context menu uses its own tracking loop.
An outside click or plain Escape can end that tracking without a fade.
A bounded burst of CEF work lets popups finish closing even when no
more input arrives. Nested calls defer work until the current call
returns. Neither path replays the press onto the page underneath.

The normal control harness runs without a key window. To test native
input, use `python3 -I tools/test-chromium.py target/Moonship.app --window-input`.
This opt-in test needs macOS Accessibility and permission to post input
events. It brings a private test window to the foreground and moves the
pointer. Leave the mouse and keyboard idle during the run. The driver
checks the foreground process and click target before pressing. It
opens both menus, types in the address bar, counts trusted clicks in
two web inputs, checks for unintended button activation and verifies
terminal echo. It issues no agent commands during those interactions.
Set `MOONSHIP_INPUT_ROUNDS=100` for repeated runs with delays through
400 ms and a one-second check for lingering windows.

Also check the normal App with an isolated profile and a terminal
that reports mouse presses.

1. Focus a web input, click the terminal once and type. Verify the PTY
   receives the press, release and key. The web input should stay empty.
2. Focus the web input again, then click another Sidebar row once.
   Its terminal should be selected immediately.
3. Activate another application. The first click back should activate
   Moonship. Only the next click should report a press to the PTY.
4. Drag the active browser header and cancel with Escape. A key should
   reach the same web input. Repeat after resizing the Sidebar.
5. With the web input focused, press ⌘L and type. Check the address
   replaces its selection and the web field stays unchanged. Repeat
   with a new tab opened by ⌘T.

CEF exposes the native address field separately from the BrowserView.
The focus command can succeed while leaving the web field active.
Moonship asks the toolbar in its own window to focus and select the
address through AppKit. No other application or web content is queried.

## A page's ground, light and dark, and no apps

A page that names no colour lies on white in every browser, and on #121212
where it says that it has a dark look and the system is dark. CEF takes this
ground away from each page in a window of Chrome's kind, for windows that
let the desktop through: `ChromeBrowserHostImpl::CreateBrowser` calls
`ContentsWebView::SetBackgroundVisible` with false. Until 0.60.1 the grey of
Chrome's dark toolbar lay under such a page's black words then, as in App
Store Connect, until it was loaded again. No setting of CEF's changes it
([cef#3891](https://github.com/chromiumembedded/cef/issues/3891), open in
December 2026). So `tools/chromium-ground.py` makes that one call say true,
one instruction of the framework, before it is signed. It knows the place by
the instructions around it and by the function that is called there, and it
ends the build unless there is exactly one. Where a new CEF ends it, read
that issue first: a CEF that leaves pages their ground needs no such change.
Else find the two functions by the release symbols that CEF offers beside
each build, and write their shapes anew. The integration test looks at the
first pixel of such a page as it is loaded for the first time.

On macOS Chromium is told whether Moonship's theme is light or dark, before
the first page and as the theme changes. On Linux that call reaches no page,
for pages have no window of Chromium's there: it asks the desktop itself.

For one page a person or an agent chooses otherwise, to test its site in both.
DevTools' `Emulation.setEmulatedMedia` says it, which holds from one document
to the next, from its first line on and in embedded frames of other
processes. Chromium's own Developer Tools say there, as they open, that they
want no look. On each new document Chromium takes up what every session said
in the order they began, and theirs began later: the choice was gone with the
next reload. While they are open the adapter begins one more session with the
page, after theirs, and says it there too. A page for which somebody chose
tells what it sees from a script world of its own: what a person then chooses
in Developer Tools takes the place of that, and the button in the browser's
line shows it. A press on the button asks the page what it sees, so it needs
to know neither the theme nor the desktop.

Developer Tools have a window of Chromium's own on both systems. CEF opens them
no other way (`ChromeBrowserDelegate::CreateDevToolsBrowser`), also for a page
that Moonship draws itself, as all are on Linux. There they stand with the
windows for extensions: outside of the pages, and of what an agent can reach.
Until 0.60.1 Linux took them for a page as well, whose tab stayed empty beside
the window, and which kept them from coming again while it could be undone.

Chromium opens other windows by itself, as for the source of a page. CEF knows
of no client for those unless `get_default_client` names one, and it cannot shut
down with such a window open: Moonship 0.60.1 crashed as it quit. The adapter
names one, keeps count of these windows, and closes each before Chromium ends. On
macOS a ⌘-press on a link opened such a window as well. It comes through
`on_open_urlfrom_tab` now, as on Linux, and opens a page beside the first.

While a page is on its way, Chromium passes on only the first of the DevTools
commands with the same id. The adapter's own have a number each, therefore,
and a page that another page opened is told everything one turn of the loop
after it was made. Before, such a page counted no errors and did not say
that something was typed in it.

No site becomes an app. Chromium would open it in a window of its own, for
which Moonship has no place and no list. `profile.web_app.install_by_user_enabled`
is off in every profile. Chromium reads that as it opens the profile the next
time, so the adapter also leaves out Chrome's icon and menu rows for it, and on
macOS keeps `beforeinstallprompt` from the page.

## Who can drive a page

Since 0.1.11 all Moonship terminals can use every page. A single
persistent request context covers manually opened pages, agent commands
and popups. The user and agents can interact concurrently. An agent's
`open` puts the page in the browser of its project, behind what the person
looks at ([ADR-0089](0089-the-browser-of-a-project-is-one-tab-with-tabs-of-its-own.md));
it never takes the keyboard. A numeric
page ID is stable until closure. The current alias uses the page the
caller opened and saw last or, when absent, the only page shown. Multiple
possible targets require a page ID. The fallback only supports reads.
Use the numeric ID to act on a page another Terminal opened.

The CLI connects to a private Unix socket. The App asks the kernel for
the peer PID and the Core for its live terminal ancestor. A supplied
terminal number must agree. Requests reach the main thread only after
this check. A page has one outstanding operation at a time. Replies
are length-prefixed, bounded and written off the UI thread. The CLI
creates screenshot files exclusively, with owner-only permissions.

DevTools messages go through the page's CEF host. There is no TCP
debugging listener. The allowlist in `browser/Control.m` covers inspection,
input, emulation, script execution and diagnostics. Attachment to arbitrary
targets, browser administration and host filesystem commands are excluded.
Chrome settings and extension tabs can be shown, navigated and closed.
Their privileged documents do not accept agent scripts or input.
Any program in a Moonship terminal can access open pages, including form
contents and authenticated sites. Use a separate browser for private work.

Chromium draws no page that cannot be seen: behind another tab, under
another App's window or on a locked screen. From when a page could be drawn
until it was, Chromium drops every press and key, and DevTools still answers
as if the page had them. So an agent's input waits for the first frame of
what the page holds. On macOS the page counts as seen for that, through
DevTools' focus emulation, until a minute after the agent's last command; on
Linux it wakes for each command and rests a second after. It counts as seen
before it is asked, so that what is loaded in between is seen from its
start. A page that waits for its stylesheet is not drawn either, and takes
input: after five seconds without a frame the input is sent, and the page's
own event counts tell whether it was taken. A press is sent once and never
again: one that went into an embedded frame is not in those counts.

While an agent works with a page, its tab shows the agent's star and the
name of the verified Terminal's program, from the Sidebar's agent
report. The name is advisory. A Helper can inherit its opener's name.
Short commands remain visible for two seconds. Listing pages does not
mark them. There is no polling loop when idle.

Element selection uses the Chromium inspector overlay on any page.
The CLI returns the backend node number and identifying attributes,
with viewport coordinates and computed styles when available.
A navigation clears the selection.

## Capture and restore

`Capture.m` uses a separate range of CDP request IDs for recordings and
mark-up. It requests one frame at a time. An active capture keeps the external CEF
pump awake. A delayed frame cannot drive a later recording. PNG frames
preserve transparency until they are composited for display. The first
recording loads the signed video library, which uses AVFoundation to
encode a silent MP4 on a serial queue. The longest side is capped at
1920 pixels. The recording stops after 60 seconds or when the tab is
hidden. The temporary movie lives in a private directory until released.
The CLI creates owner-only files and refuses to replace existing ones.
The originating terminal can export an agent recording and retry a
failed export. A user can cancel it from the page's menu at any time;
a recorded page's tab shows a red dot.

AppKit (`Review.m`) and GTK (`linux/capture.cc`) draw in source pixels.
Both use `Markup.h` to round covers outward to whole pixels. A tap leaves
a visible square, including at an edge. Drawing blocks export until the
stroke ends. An interruption retains the last visible cover. The exported
PNG contains the flattened result. On a covered revision the feedback
`url` field is empty. An agent with access to the live tab can still see
the page and URL. The note and existing copies remain unchanged.

An explicit share publishes an immutable revision of the note and PNG or
MP4. An attachment request needs the page ID and exact current revision ID.
All agents can retrieve that revision until it is revoked or replaced.
Undo and redo move through one list of marks. Editing an earlier state
drops its redo history and invalidates any share marker in that history.
A different mark at the same index therefore counts as an edit. While the
note or marks differ, **Copy Request** waits and the editor identifies
the previous share. Both systems take from `Markup.h` what the editor's
"…" menu offers when. Closing the editor keeps the draft on the tab.
The clipboard request is opt-in and contains no page-supplied text.

The adapter keeps the ten most recent closed HTTP(S) addresses in
memory, for Reopen Closed Browser Page. Saved groups of tabs were removed
in 0.17: nothing of a page goes to disk, and launch stays independent of
CEF.

## Shipping and updating

`tools/chromium.sh` pins the macOS arm64 CEF binary archive and its
SHA-256, compiles both entry points against those headers and bundles
the license and credits. One instruction of the framework is changed first
([above](#a-pages-ground-light-and-dark-and-no-apps)). The helper enters the
CEF sandbox before loading Chromium. Only the helper receives the JIT entitlement. The adapter and
helper check the CEF API hash. Keep the archive, digest, API version and
helper version together when updating Chromium. Ship a fresh Moonship
release promptly for Chromium security fixes.

`tools/release.py` signs nested code with the same identity as the App
and exercises the signed app before notarization. Run
`python3 -I tools/test-chromium.py target/Moonship.app` for the
local build. It uses a private runtime, home, test keychain and loopback
fixture. It also sends mouse events through AppKit to Chrome's navigation
controls and checks the resulting page.

The disk image and [updates](0007-moonship-updates-itself-with-the-systems-tools.md)
deliver the browser and terminal in one signed app. The first visit to a page
requires no separate installation or browser download. Before signing,
the build uses macOS file compression for static Chromium resources,
including every locale. The executable code stays uncompressed. When an
archive loses this storage optimization, the updater tries to restore it
on a verified copy and checks the signature again. Filesystems without
compression can use the same files.

The installed Moonship skill has an independent revision. To change its
description or stub, append a new file under `crates/moonship/skills` and
add it to `REVISIONS` in `agents/setup.rs`. Preserve each published file
exactly. The installer runs the new executable's `skill refresh`, and the
Core that begins covers every other way an update comes (ADR-0072). Only
byte-exact earlier stubs are migrated.
The longer guide comes from `skill show` in the installed executable.
