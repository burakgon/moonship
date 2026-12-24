# A workspace is in one window, and one of the windows is the main one

One window shows one workspace at a time. Whoever has two screens wants a project on each, and a split divides one screen where they have two. A second Moonship beside the first is a second everything: each rings for the same question, each counts it on the Dock, each has a browser of its own that is signed in apart, and what is typed in a file of one is not in the other. So several windows are of one program. Then two things have to be settled for good: what is where, and who does what is to be done once.

- **A window holds a workspace, or a project: all of its workspaces, also those to come.** A project lives for months, a workspace for hours or days. A window that could hold a workspace alone would be empty with each piece of work that is done.
- **A workspace is in one window:** its own, else its project's, else the main one. Its files, pages, drafts and changes are there and nowhere else, so nothing a person wrote has two holders, and a Terminal is as large as the one window it shows in. Whoever asks for it with a press, on its row, in Search, in the bell's list, on a notification, is led to that window, which comes forward. What a program asks for (`moonship open`, `moonship focus`) shows there, and no window comes forward for it.
- **One window is the main one.** It has the whole list, in which nothing moves as another window opens or closes, and all that is about more than one project: Settings, the computers, the bar at the bottom, the bell. It can be closed while others are open. To quit is to quit all of them, and asks once.
- **What is done once in the program the main window does, whichever window is in front, and also while it is out of sight.** It calls the person, counts on the Dock, keeps Moonship new, connects to the other computers, asks GitHub for its list, reads the settings and says which line it does not understand, and it alone keeps how the next start looks. No other window takes any of it over: there is no moment at which two have a duty, or none.
- **What rings, and how, goes by the window in front**, the one that has the keys and is on the screen. An agent that asks in a Terminal in sight there rings nowhere. What that window has rings by its sound, as its list shows it; the main window's list shows everything. All else is shown by the system, as when Moonship is behind another program: a window that stands beside the one in front is not taken for seen.
- **The Core knows nothing of windows.** Each is one more client of it. It has one Terminal in front for all of them, so a window takes from it only what is in that window: a front that is elsewhere is no news. Where a window closed and left the front on what shows nowhere, what one looks at next is told to it.
- **Windows tell each other, and never reach into each other.** Each says what one sees in it, and has a place where the others leave a word, which it reads as it wakes. That is held for no longer than a look at it: the system can tell one window something in the middle of a call into another, and that one looks there too. A window goes at the main one's next wake, not in the middle of its own event, and what was begun in it wakes the window that has its workspace from then on.
- **Closing a window of its own asks nothing and ends nothing.** What it held is in the window that has it by the rule above, and the main one stays on what it shows.
- **A window opens at a press, or because it was open when Moonship was closed.** Never by itself.

## Considered options

- **A second window with the whole list**, as a second Moonship is: nothing to decide about what is where. But one workspace could then be in front in both, with one file edited in two places, one message begun twice, and one page of the browser that can show in one of them.
- **A program for each window.** The Core serves several already. What is done once would have to be agreed on between programs, any of which can be gone, and a page of the browser cannot go from one to another.
- **The duties go to the window in front**, or to the oldest. What was rung, posted and counted would go with them each time, and what is lost on the way rings twice or never. The main window out of sight costs little.
- **What belongs to the program is first taken out of the window**, so that no window has more than its own. It is the cleaner cut, and changes a line in every part of the App for nothing anybody sees. A second copy of a setting does no harm; a duty done twice does. So the duties are guarded and the copies stay. Only a second window with the whole list would need the other.
- **A tab in a window of its own.** Zoom Pane in a workspace's window shows one agent alone, and the rules above hold as they are.

## Consequences

- Each window has a connection to the Core, surfaces and glyphs of its own: it costs memory, and typing costs what it did, as a Terminal is drawn in one window.
- A duty that is added has to be the main window's, and what a part keeps between two pictures has to be each window's own (`app/windows.rs`). A test with two windows in one program says of each duty that it is done once, also with the main window out of sight.
- Other computers and phones are told nothing of windows, and nothing new is said to a Core.
- What an own window is asked about all of Moonship, it hands to the main one, which comes forward.
