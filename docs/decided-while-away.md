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

## Waiting for you

Things only you can do or decide:

- A Developer ID certificate, for signing and notarizing the App and the
  updates it installs.
- Registering moonship.sh.
- A trademark search on "Moonship" before launch.
- A lawyer's review of the CLA and the commercial license.
- `/setup-matt-pocock-skills` and `/wayfinder`, which only you can run.
