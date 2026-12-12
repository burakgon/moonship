---
name: moonship
description: Use Moonship inside a Moonship Terminal to ask another coding agent for help, open an interactive Helper, run a server or tests, read output and send follow-ups. Use the built-in Chromium browser to open links, inspect websites and test local web apps. Also use for Moonship terminals, panes, splits and tabs.
---
<!-- Installed by "moonship skill setup". Remove it with "moonship skill remove". -->
<!-- Moonship skill version 5 -->

Run `moonship skill show` and follow the guide it prints. The guide comes
from the Moonship installed, so it tells of the commands of that version.

For a web link in a Moonship Terminal, use `moonship browser open <url>`.
Keep the page id and wait for the relevant content before interacting.
Use `moonship browser list` to find a shared tab and `moonship browser picked`
with its id for the element the user selected. Stop when the user takes over.
When the user shares a screenshot, markup or clip, read `moonship browser
feedback <page>` then `moonship browser attachment <page> <id> <path>`.
Read `moonship browser help` for controls and permissions.

If there is no `moonship` command, run `"$MOONSHIP_EXE" skill show` instead.
Moonship gives every program in its Terminals the path of its binary in
`MOONSHIP_EXE`. If neither is there, you do not run in a Moonship Terminal
and Moonship is not at hand: tell the user so.
