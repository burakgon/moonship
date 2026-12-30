# Diagrams and formulas are drawn by outside code that can reach nothing

Agents answer with diagrams written in Mermaid and with formulas written in TeX. A chat showed their text. To draw them, something must know some twenty kinds of diagram with their grammar and their layout, and how mathematics is set: tens of thousands of lines of somebody's long work, in which every place would have to read an agent's text the same way. Moonship had no third-party crate (ADR-0001) in its Rust.

From 0.38 a chat draws them, on a Mac, on Linux and on an iPhone. The same library is built for Android; its app shows their text until it carries it.

- **Two outside libraries, each pinned to one version: [merman](https://crates.io/crates/merman-core) 0.13.1 for diagrams, [RaTeX](https://crates.io/crates/ratex-parser) 0.1.16 for formulas**, with KaTeX's letters. They have a workspace and a lock file of their own, `draw/`, which the workspace beside it knows nothing of. The window's program, the Core and the Keeper contain nothing of them. `Cargo.lock` holds the checksum of every crate, and Cargo takes no other.
- **What comes out is a list, never a picture, a script or a web page**: lines, shapes and words with where they stand and in which colour. About 2,500 lines of ours in `draw/` ask the libraries for that list, in one line of JSON for each text. Moonship paints it with the system's own drawing, with Core Graphics on a Mac and on an iPhone and with Cairo and Pango on Linux, in the letters and colours of the chat around it. A label can hold no link, no picture and no HTML but the break of a line.
- **In the window it is a program of its own, `moonship-draw`, that can reach nothing.** It is started with an empty environment. Before it reads a word it shuts itself off from every file, connection and other program (`draw/src/fence.rs`: a sandbox that denies everything on a Mac, a filter of system calls on Linux), and where the system will not have that, it ends. A text that hangs it or brings it down ends the drawing, not the window: the text of the diagram stands there, with "Not drawn." and Try Again.
- **On a phone it is a library in the app**, for an app there starts no program. It shows two functions and stays apart from the terminal engine, on an iPhone as one object of its own and on Android as a file of its own: the engine ends the app at a panic, this one catches it. The app itself stands in the system's sandbox.
- **Limits hold everywhere the same**: 64 KB for a diagram, 8 KB for a formula, two seconds, 20,000 shapes, and of a short text only as many as its letters may ask for. What is over them is "too large", or "took too long".
- **What is not drawn is said, and its text stays**: the line that could not be read, a kind that is not among them, or a text that is too large.

## Considered options

- **Mermaid itself, in a hidden page of the Chromium that Moonship has.** The original, always complete. But it is some three megabytes of JavaScript that read an agent's text inside a browser, a page for every window that shows a chat, hundreds of megabytes of memory once there is one (ADR-0008), nothing for the phones, and nothing on a computer whose Chromium is not there yet.
- **Mermaid's command line, or a service on the web that answers with a picture.** The first needs Node and a browser of its own. The second sends what an agent wrote about a person's work to somebody else.
- **Writing it ourselves.** The layout of a flowchart alone is a year of small cases, and a formula needs the tables of a typesetter. It would be ours, and worse for a long time.
- **Linking the libraries into Moonship's own program.** Its programs end at a panic (`panic = "abort"`), so one odd diagram would end every window.
- **Building the helper into the workspace beside it.** Then every build of Moonship would fetch some 150 crates, and its lock file would no longer say at a glance that the Core has none.
- **This one** (chosen).

## Consequences

- The app for a Mac grows by 12 MB and the Linux package by 16 MB before it is packed. An iPhone's app grows by 10 MB; for Android it is 13 MB on ARM. A server installed by a bridge has no helper and needs none: the computer in front of the person draws.
- 122 crates are in it. All but two may be used under MIT, Apache-2.0, Zlib, Unicode-3.0 or the Unlicense, and those two, cssparser and dtoa-short, are files under MPL-2.0, unchanged. The letters of the formulas are KaTeX's, under the SIL Open Font License. merman's second layout engine, ELK (EPL-2.0), stays out. `tools/crate-notices.py` writes their notices, `draw/NOTICES.txt`, and stops the build at a licence that is not on its list.
- The first build of the helper on a computer that builds Moonship fetches those crates, and the ones that only help to build them, from crates.io, once.
- A new version is a change of the pins, the lock file, the notices and `draw/tests/samples.txt`: 74 diagrams and 42 formulas as they were when they were looked at. `tools/test-draw.py` has the helper that is shipped draw them all before a release goes out.
- merman does not draw all that Mermaid does. What it cannot read stays text. A theme and curves named in the text are not followed, since the chat's colours hold; links, icons, and the marks where a participant of a sequence is made or ends are not shown.
