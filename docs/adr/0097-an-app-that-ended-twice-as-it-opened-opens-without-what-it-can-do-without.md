# An App that ended twice as it opened opens without what it can do without

Since the first day of 2027 a person's projects are there whatever one row of their list is like (ADR-0091), their window opens whatever is wrong behind it (ADR-0094), a Core that ends at each start goes another way after three (ADR-0092), and a version that does not open gives its place back (ADR-0095). One thing was left that leaves a person without Moonship: the App itself ends as it opens, at each start, and not because it is new. Something that it meets then ends it: what one session in front shows, a page of the browser, what another computer tells, a window of its own that was open. That is there at the next start as well. The App wrote a report that never leaves the Mac, and stayed closed.

From inside nobody can tell which of them it was. But what it opens with is known, and only the list of it is needed to go on.

So:

- **Each start is counted until it has opened.** `opens` beside the layout says how many starts of this version in a row ended as they opened, and which process the last one was. One has opened when its window has drawn and it has run for a minute; then the file goes. A start that a person quits in good order says nothing, nor does one that went with the computer (ADR-0096), nor another App beside it. Another version begins anew.
- **After two the next one is plain.** It has the list, the notifications, New Work and its updates. It has no session in front until somebody presses one, no other window, no browser, and looks for no other computer until a person looks for them. What it leaves out stays kept as it was. The phones reach this computer as ever: nobody may be there to press anything.
- **It says so in its middle,** where the session would be: that Moonship ended twice as it opened, what it left out, that nothing is lost and that what runs goes on. Two buttons: **Open as Before**, which opens it anew with all of it, and **Copy Details**, which copies what the App noted as it ended, for whoever is asked for help.
- **Should the plain one end as well, the next is bare.** Something in the list itself may be what ends it then: the name of a project, the title of a tab or of a pull request, which others wrote and the system has to draw. The bare one gives the system plain letters alone, of which it has one picture each, in its own fonts, and a dot for each other sign. It says so in its middle. How the names are kept does not change.
- **The one after it has everything again.** What ended the App may have been there for that day alone, and a person should not have to find out how to have their windows back. If that one ends as it opens too, the next is plain at once, or bare where the plain one had ended before.
- **One press of a person is enough to get there.** An App that an error ends as it opens is opened again by itself, the third time it is the plain one, and the fourth the bare one. Only if that ends as well does it stay closed. So it is too where a library of the system ends it by a signal, of which no panic tells: what opens it again then is made ready as it begins, for a process that hears such a signal may ask for nothing. Once it has stood for a minute that is gone, and macOS asks the person, as of any program. One that is new here is left to who put it there.

## Considered options

- **A key held down at the start,** as many programs have it. Whoever needs it does not know of it.
- **Ask in a dialog before the window opens.** A person is asked something they cannot know, and the dialog is one more thing before the window.
- **Leave out one thing after the other,** to find which it was. That takes as many starts that end as there are things, and there is always one more that nobody thought of.
- **Stay plain until the person says otherwise.** Most would work on without their windows and their browser, and take it for a loss.
- **Keep what was in front out for good.** It may have been anything else, and a session that cannot be opened is a lost one to whoever had it.
- **This one** (chosen).

## Consequences

- Each start writes one small file and takes it away a minute later.
- A person who forces Moonship to quit within its first minute twice in a row gets a plain window. That is mostly right: they did so because it hung.
- If the session that somebody presses in the plain window within its first minute is what ends the App, the next start is the bare one, and they know which one it is.
- What ends the App without any of these, as a font of the system that cannot be read, ends the bare one too. What draws the list is the least there can be, and it is tried by chance with odd names, sizes and lists in every test run, on both systems. Until 2 January 2027 that ran on Linux alone, and a title that began with a byte order mark ended the App on a Mac at every start, the plain one as well: it is why there is a bare one.
- A test ends one on purpose by `MOONSHIP_CRASH`: `app` every time, `app-whole` unless it is plain, and `app-0.62.0` in that version alone; or, built for tests, by `MOONSHIP_TEST_ENDS_AT`: a sign that ends it wherever it is drawn.
