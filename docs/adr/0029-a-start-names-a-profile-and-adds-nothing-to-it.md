# A start names a profile and adds nothing to it

0.25 gave every start a field for arguments, on the card under "+", on the New Workspace card and on the phones, with a tick, "Always use these arguments", that wrote them to the profile. Two cards started agents, each with a list of its own. Whoever started an agent with `--chrome` every day typed it every day or found the tick, and a second way to start the same agent, with another program or other variables, could only be made in a text file. Beside T3 Code, where an agent is set up once and a start is one choice, this was more to do at every start and less that could be set up.

From 0.27:

- **A profile is the whole of how an agent starts**: its name, whose sign-in it uses, its program, its model and effort, its arguments and its variables. All of it is set in the window, on the Agents page. The file stays what it was (ADR-0025): nothing has to be set up again, and an earlier Moonship reads what a later one wrote.
- **A start from a window chooses a profile, its model and its effort, and nothing else.** There is no field for the arguments of one start, and no tick. The picker says what the profile that is lit starts with and opens it for a change. Another way to start the same agent is another profile, made in one form or as a copy of one.
- **A sign-in is chosen by whose it is, not by a path**: the agent's usual one, another profile's, one of its own in a folder Moonship gives it, or a folder that is signed in already. Profiles of one sign-in are one plan, read once and shown once.
- **One picker serves every start**: under the "+" of a workspace, from the chip in the field of the New workspace page, and above the model chip of a chat that runs. It is one module, and its marks are drawn by one function, so the places a start is chosen in cannot drift apart again.
- **New work is started on a page in the main area**, not on a card: the chat's own field, the project in the headline, the place of the work under it. The same page stands wherever the window has nothing to show, so a new library opens no shell by itself.
- **A project opens with what it was last started with.** The computer that runs the agents notes, for each project, the profile of the last start a person made and, for a new workspace, whether it took a branch of its own or the project's folder, in a file beside the projects' own. Every window and phone is told it with the list. A window keeps a start of its own until a listing asked for after it tells what the computer knows.
- **A model and an effort chosen at a start are still where the profile's next start begins** (ADR-0025). They are what changes from one task to the next. Everything else is the profile's. (No longer so: they are for that start alone. ADR-0051.)

## Considered options

- **The tick, kept and shown better**: the smallest change, and still a field at every start for what belongs to how an agent is set up. Rejected by the product's owner as a patch in place of the peers' whole road.
- **A field for one start's arguments beside the profile's own**: two places that say the same kind of thing, and a start that no other window, phone or script can repeat.
- **A profile a project is bound to**: more to set up before the first start. What a project was last started with gives the same in use and costs nothing. A default a person sets may come later.
- **Profiles kept by each window**, as T3 Code keeps its instances in its own settings: a window on another computer and a phone would start agents another way (ADR-0025).
- **This one** (chosen).

## Consequences

- One start with other arguments is made from a shell, `moonship open -- agent:claude@work --arguments '…'`, or by typing the agent's own command in a Terminal. The window has no place for it.
- A new workspace takes its agent's arguments from the profile alone, as in 0.26. What 0.25 gave a tab's start is still taken by the computer, for a shell and for a phone of before, whose field and tick write to the profile as they did.
- A computer of before 0.27 is shown the same form without the rows it cannot take: a sign-in by whose it is, one variable changed alone, a profile made whole in one request. A line says so.
- Who is signed in is shown in a profile's detail alone, as the agent's own program tells it with what its plan has left. It is kept beside that reading and nowhere else, and `moonship usage` never prints it.
- A variable's value is written once and not shown again. Its name is. (From 0.28 a window is told the values of the profile it shows: ADR-0030.)
- A first start shows the page, where 0.26 opened a shell. The key for a new Terminal opens one in the home folder as before.
- The Agents card and the two start cards are gone, and their tests with them.
