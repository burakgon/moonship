# Decided while the owner was away

Choices made without asking, so that work could go on. Each is reversible;
say the word and it changes.

## Terminal engine

- **Text is always UTF-8.** Bytes above ASCII are never read as C1
  controls, as in xterm's UTF-8 mode, Ghostty and kitty. Malformed input
  shows one U+FFFD per maximal subpart, as The Unicode Standard
  recommends.

- **DECSCUSR 0 gives the cursor back to your own choice** of shape and
  blinking, as Ghostty does, rather than xterm's blinking block: programs
  send it on exit, and a bar-cursor user should get the bar back.
- **A resize forgets the character REP would repeat.** REP after anything
  but printing is undefined (ECMA-48); this keeps a rebuilt screen exact.
- **The kitty keyboard protocol's stack holds 8 entries**; a push onto a
  full stack forgets the oldest, as the protocol suggests.
- **Strings (OSC, DCS, APC) hold at most 1 MiB**; a longer one is read to
  its end and dropped whole. Large enough for a clipboard copy of a whole
  file, small enough that a runaway program cannot exhaust memory.
- **Titles drop control characters and keep at most 1024 bytes**, far
  more than a Sidebar row shows.
- **A sequence reads up to 32 parameters**, like xterm; snapshots and
  `attach` write at most 16 per sequence, which every terminal reads.
- **An escape sequence with two intermediates is ignored**, as no known
  sequence has two.

## Agents

- **A terminal keeps 64 status records**, the least the protocol allows,
  so twenty Terminals stay small.
- **The records dropped on a program's exit or a new prompt are working,
  Blocked and idle ones**; the protocol requires dropping the first two
  and allows dropping idle, which means nothing once its program is gone.
- **An Agent's Status is Blocked while any of its records is**; otherwise
  its root record speaks for it, or else its most recent one. A
  background task asking a question should never hide behind a working
  parent.
- **`moonship status` prints tab-separated lines** (id, status, kind, app,
  message, `-` for what was not said), for agents and scripts as much as
  for people.

## Waiting for you

Things only you can do or decide:

- A Developer ID certificate, for signing and notarizing the App and the
  updates it installs.
- Registering moonship.sh.
- A trademark search on "Moonship" before launch.
- A lawyer's review of the CLA and the commercial license.
- `/setup-matt-pocock-skills` and `/wayfinder`, which only you can run.
