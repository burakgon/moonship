---
name: moonship
description: Use Moonship inside a Moonship Terminal to ask another coding agent for help, discover available agents, delegate work, open an interactive Helper, run a server or tests, read output and send follow-ups. Use the built-in Chromium browser to open links, inspect websites and test local web apps. Also use for Moonship terminals, panes, splits and tabs.
---
<!-- Installed by "moonship skill setup". Remove it with "moonship skill remove". -->
<!-- Moonship skill version 7 -->

Run `moonship skill show` and follow the guide it prints. The guide comes
from the Moonship installed, so it tells of the commands of that version.

In Moonship, run `moonship agents --json` to see who can help. When the
guide supports it, use `moonship ask --json` for advice and `moonship assign`
for authorized work. Reuse the returned @number to keep talking in the
same Helper. The user can read and reply there.

Use `moonship browser open <url>` for a web link in Moonship. For an
existing tab, use `moonship browser list`. All Moonship agents can use all
tabs. Check the URL, keep the numeric page id and verify the live page
before acting. The user and other agents can interact at the same time.
Use `moonship browser picked <page>` to inspect an element the user chose.
For a shared screenshot, markup or clip use `moonship browser feedback
<page>` and `moonship browser attachment <page> <id> <path>`.
Read `moonship browser help` for controls.

If the command is missing, try `"$MOONSHIP_EXE" skill show`. A background
tool may lack these variables. When the conversation is in Moonship,
try `/Applications/Moonship.app/Contents/MacOS/moonship skill show`.
Use a Helper under your known Terminal for browser commands if the tool
runs outside its process tree. Never guess your Terminal from focus.
