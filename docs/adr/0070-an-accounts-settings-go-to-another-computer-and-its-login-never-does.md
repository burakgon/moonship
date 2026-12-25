# An account's settings go to another computer and its login never does

A person with several accounts of an agent has them as profiles on the computer they were made on. On a second computer each had to be made again by hand, and signed in to by hand in a Terminal there, whose page opened on the wrong computer. The wish was to use the same accounts there without that.

The obvious way, taking the logins along, is the one that does not work.

- **A login is its computer's own.** Claude Code keeps it in the Keychain on a Mac and in a file elsewhere, and renews it with a token that works once. Of two computers with one login, the first to renew it signs the other out. Its makers say to sign in on each computer and not to copy it.
- **It is the makers' to handle.** Anthropic does not let other programs collect, keep or pass on such logins: a sign-in goes through its own flow. That is also what a person expects of a program they let run their agents.

So a profile's settings go, and the agent's own program signs in on the other computer, begun for the person and shown to them.

- **One card for both.** It lists the accounts of one computer beside another, says what of each goes along and what stays, and makes them there at one press. The profiles stand from that moment, whatever becomes of their sign-ins.
- **The sign-ins follow one another in the same card.** Each is the agent's own program, unchanged, on the other computer, with the profile's home and variables, in a Terminal the card shows. The person types and pastes into that program. Moonship reads nothing of what it asks or is given but the address of the page it wants opened, how it ended, and the last line it said where it failed.
- **Its page opens in the browser of the computer the person sits at**, by itself and once, where it is one of the agent's makers'. Any other page is named and opens at a press.
- **Nothing is tried again by itself.** A sign-in that failed says so in its own words, with **Try Again**: several failures in a row lock a person out of the page for hours.
- **Who signed in is said before it goes on.** A browser signed in as somebody else gives the wrong account at one careless press. The card compares the address with the one here and asks.
- **What may be a key stays**, unless its own tick is set, and is named as staying. So does what is a place of one computer: a path, a program of the person's own, an address of that computer itself. What is there already is left as it is.

The Terminal of a sign-in is laid aside as that of an update is (ADR-0069): in no list, no count, no notification. The Core of its computer keeps it, so a cut connection does not end it. It ends as the card is closed, or once nobody has looked at it for a quarter of an hour.

A login of a Claude plan ends after a month at most, on each computer by itself. The page says until when one lasts, where the agent's program tells it, and an account's row says it in its last three days.

## Considered options

- **Copy the logins**: signs people out at random, and is not ours to do.
- **One computer signs requests for the others**: every agent there would depend on it being awake, and the makers' terms rule it out as well.
- **A form of our own for the code**: it would look simpler, and would pass a code through Moonship that belongs between the person and the agent's program.
- **A browser on the other computer**: often there is none, nor anybody in front of it.
- **Settings by a press, sign-ins by the agent's program in the card** (chosen).

## Consequences

- Each account is signed in to once on each computer, and again about once a month where its makers ask for that.
- Both computers use one plan. Where the two stand beside each other its limits are said to be the same plan's.
- `moonship profiles copy ID --to COMPUTER` does the first half from a shell, and says what stayed. It signs in nowhere.
- **Sign In…** and **Sign In Again…** of an account on another computer open the same card for that one: the monthly sign-in is a page here, too, and no Terminal there.
- A computer with an older Moonship cannot be signed in on from here. The page says that it has to be updated first, and Sign In… opens a Terminal there as before. The Core says itself that it can, in the list of its projects: that list is written by whoever asks for it, which after an update may be a later version than a Core that has not made room yet.
