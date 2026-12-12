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

CEF's Chrome style on macOS requires a CEF Views window. Each tab
has a frameless child window. Chrome owns its toolbar and content.
Chromium's BridgedContentView intercepted mouse presses on AppKit
controls placed above that toolbar in the same window. The native
tab strip now belongs to Moonship’s view. The child starts below it.
Some Chromium popups omit the toolbar. The tab then shows the address.

The App gives each browser pane a local row key for the Sidebar,
switcher and drag handling. A pane can sit beside another pane or in
its own Sidebar tab. The browser strip forwards drags in window
coordinates to the same handler as a Terminal header. During a drag
the native views stay attached and dim so the Metal preview can show
through. Releasing the pointer changes the layout without recreating
the BrowserView.

The Core still owns the Terminal tree. Row positions sent to it exclude
standalone browser tabs. The App translates a browser row to its host
Terminal for Core focus. It sends native rectangles only when the layout
changes. Browser panes have no PTY or Handoff data.

Only the selected tab of each visible pane is attached. Switching rows
or opening an overlay detaches covered pages. Closing the original
Terminal retires its tabs, including background pages. Closing a different
Terminal that hosts a moved pane returns it to the original Terminal.
Moving a pane never transfers the ability to drive its pages.

Some Chrome menu commands create a top-level Chromium window outside
CEF's popup delegate. The App handles the Web Store and browser utility
pages as personal tabs after the menu callback returns. This keeps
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

## Who can drive a page

Pages opened by a person use Moonship's own persistent profile. An
agent's first page creates a separate in-memory CEF request context.
Other pages and popups in that terminal share it. Programs within
a terminal have the same authority. Use a separate terminal for each
independent agent.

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
Keep secrets out of automation pages. JavaScript can act as the page's
signed-in user. A terminal boundary helps prevent accidental cross-talk
between agents running as the same macOS user. It cannot sandbox arbitrary
programs running under that account.

The user can open an isolated copy of a personal tab’s URL after
reviewing the address. The copy uses the Terminal's own request context.
Element selection uses the Chromium inspector overlay on an agent page.
The CLI returns the backend node number and a small set of identifying
attributes, with viewport coordinates and computed styles when the selected node resolves. Navigation or taking control clears the selection.

Taking control or running `browser release` stops further requests for
the entire terminal profile, cancels outstanding replies and clears the
diagnostic buffers. Only the panel can return control. The page itself
keeps running, including any scripts or requests already started.

## Capture and restore

`Capture.m` uses a separate range of CDP request IDs for the strip. It
requests one frame at a time. An active capture keeps the external CEF
pump awake. A delayed frame cannot drive a later recording. PNG frames
preserve transparency until they are composited for display. The first
recording loads the signed video library, which uses AVFoundation to
encode a silent MP4 on a serial queue. The longest side is capped at
1920 pixels. The recording stops after 60 seconds or when the tab is
hidden. The temporary movie lives in a private directory until released.
The CLI creates owner-only files and refuses to replace existing ones.

`Review.m` draws marks in source image pixels for both preview and export.
An explicit share on an agent page publishes one immutable revision of
the note and PNG or MP4. An attachment request needs both the authorized
page and the exact current revision ID. Taking control drops access
across that Terminal, cancels agent recordings and preserves local drafts.
The clipboard request is opt-in. It contains no page-supplied text.

`Tabs.m` keeps the ten most recent eligible closed personal addresses
per Terminal in memory. An explicit save replaces one local snapshot of
up to 24 HTTP(S) addresses and the active index. The file has mode 0600.
It can contain URL query strings. Programs under the same macOS account
can read it. The user decides when to restore it. Neither browser history
nor agent pages are part of this snapshot. Launch stays independent of CEF.

## Shipping and updating

`tools/chromium.sh` pins the macOS arm64 CEF binary archive and its
SHA-256, compiles both entry points against those headers and bundles
the license and credits. The helper enters the CEF sandbox before loading
Chromium. Only the helper receives the JIT entitlement. The adapter and
helper check the CEF API hash. Keep the archive, digest, API version and
helper version together when updating Chromium. Ship a fresh Moonship
release promptly for Chromium security fixes.

`tools/release.sh` signs nested code with the same identity as the App
and exercises the signed app before notarization. Run
`python3 -I tools/test-chromium.py target/Moonship.app` for the
local build. It uses a private runtime, home, test keychain and loopback
fixture. It also sends mouse events through AppKit to the tab strip and
Chrome navigation controls, checks the resulting page and verifies
two browser panes can coexist in a split. The existing Moonship.dmg, update archive and update.txt feed
carry the browser and terminal together. The first visit to a page
requires no separate installation or browser download.

The installed Moonship skill has an independent revision. To change its
description or stub, append a new file under `crates/moonship/skills` and
add it to `REVISIONS` in `agents.rs`. Preserve each published file exactly.
The installer runs the new executable's `skill refresh`, and app launch
also covers manual upgrades. Only byte-exact earlier stubs are migrated.
The longer guide comes from `skill show` in the installed executable.
