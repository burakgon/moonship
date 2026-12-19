# Settings is a page, and every menu in the window is one drawn menu

Until 0.29 Settings was a card over the window, every setting in three groups, and the window's menus were of two kinds: some drawn by Moonship, and some the system's own pop-up menus, on a Mac and on Linux each its own way. 0.29 adds dozens of settings, for chats, notifications, pull requests, Git, talking and phones, which one card could not hold so that a person finds one. And the system's pop-up menu cannot show what the window's menus now say: what a menu is of, a line under a choice, keys in caps, a tick and a chevron in the same row. On a Mac it is drawn in the system's material, grey over a window that is black on OLED. T3 Code and Orca have a page of settings with sections, and draw every menu alike.

From 0.29:

- **Settings is a page over the window**, ⌘, on a Mac and Ctrl+, on Linux: its sections at the left, under Agents, Code and Devices; the section chosen at the right, in groups of rows. Each row is a setting's name, a line that says what it does where the name cannot, and its control.
- **Search settings finds a setting by its name, by its line, and by the words a person would use for it**: "dark" finds the themes, "sleep" finds Keep awake while agents work.
- **The settings file stays what Settings reads and writes**, one line for one change, as a person would write it; About opens it in the person's editor.
- **Every menu that opens in the window is one drawn menu**, with the same rows, keys, captions and sub-menus, in light, dark, Slate and OLED alike, on a Mac and on Linux. No part of the window opens a pop-up menu of the system's. A menu has an icon on every row or on none: where some rows would have one and others not, none has.
- **Every page stands in one frame**, Settings' own, with Esc to close it: Agents, Projects, Welcome, Keyboard Shortcuts, Find in Project, Search, a pull request, Scheduled Tasks, Issues and What's New, with the window's own fields, buttons, switches and menus. A page with nothing to show has one empty state, a mark, one sentence and at most one button, and only a failure is red.
- **The menu bar of a Mac and the main menu of a Linux window stay the system's**, and every command in them is one of the App's own, with its key.

## Considered options

- **The card, longer**: a setting is found by scrolling past all the others.
- **A window of its own for Settings**, as many Mac apps have: a second window to find behind the first, where every setting changes what the first one shows.
- **The system's menus everywhere**: they look like the system's, but differently on a Mac and on Linux, unlike the rest of the window, and say less.
- **This one** (chosen).

## Consequences

- Every part of the window that offers a menu builds it with the window's `Menu`; one that opened the system's pop-up before draws it now.
- A menu never goes out of the window, and a sub-menu at the window's edge opens to its other side.
- A setting added later gets its row in a section and the words that find it, or it cannot be found.
