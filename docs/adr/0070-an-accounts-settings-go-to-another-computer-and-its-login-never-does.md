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

## Addendum, 2026-12-30 (0.57): a chat signs its agent in, and takes the code on a card

A message to an agent whose login had ended came to nothing. The chat's **Sign In** showed the agent's Terminal: the only way for one that runs on another computer, and none at all from a phone. A page of the person's lay open on that computer, where nobody sat. So the sign-in now goes on in the chat, wherever that is looked at.

- **It is still the agent's own.** Claude Code's command `claude auth login` runs on its computer with pipes in the place of a Terminal, and Codex's server is asked for a sign-in as its own clients ask it. Moonship keeps neither the code nor a login, and reads no token.
- **A form of our own takes the code after all.** It was turned down here, as the code would pass through Moonship. It does so in the Terminal of the card as well, letter by letter. What the form gives up is nothing of that, and what it brings is a sign-in that works on a phone. The code goes from the card to the program's input and into no record, no log and no state.
- **Codex signs in through the server its conversations run on.** A login that another program writes beside it reaches a running server late, and one of another account not before it is begun anew (0.180.0).
- **What came to nothing goes by itself** once somebody is signed in, as it was written. Not where that is another account than before: the chat names both, and waits for **Continue**. Who was signed in last is noted for that beside what the plan has left, in the folder that its user alone can read.
- **Nothing is tried again by itself**, as before. A code that was not taken comes back with the agent's words.
- **The page opens by itself where Sign In was pressed in a window**, once, and only a page of the agent's makers. A phone opens it at a press: the app would be gone from sight before its card with the code was read.

The card of **Accounts on Another Computer** keeps its Terminal: it signs in to several, one after another, and nothing there waits in a chat.
