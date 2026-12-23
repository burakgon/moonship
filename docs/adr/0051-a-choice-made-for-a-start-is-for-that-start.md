# A choice made for a start is for that start

A strong model picked once for a hard job stayed. ADR-0025 and ADR-0029 wrote the model and the effort of a start into the profile, so that the next one began where the last had ended: every start moved every other, a scheduled task's at night included, and the guides said the opposite, that what you pick is for this start. It was the same all around a start. A press on Chat or Terminal was kept though nothing was started. The bar at the bottom named the account used last, while the page of new work and "+" opened on another. A scheduled task began on whatever branch was checked out at two in the morning. A used-up account went to its fallback from "+", and from Search it did not. A copy of a chat began with another model than the chat.

From this version a choice stays where it was made:

- **A model and an effort chosen for a start are that start's alone**, whoever makes it: a person in a window or on a phone, a scheduled task, an agent's tool, `moonship open --model`. No start writes a profile. This changes what ADR-0025 and ADR-0029 say of them.
- **A person makes them the profile's own, in two places**: on the profile's page in Settings, and with a tick where they are chosen, "Make This the Default for Work", under the model and the effort in the agent picker, as the page of new work has one beside where the work goes. The tick is on while the profile's own are what is chosen. Taken off, the profile has back what it had before, and what is chosen for the start under way stays chosen.
- **Chat or Terminal is kept once something started so**, and never at the press: how agents open is a habit rather than one job's need, so the next one opens as the last one did.
- **Everything opens on one default account, and the bar names that one**: the project's own, else that of All Projects, else the first that is not hidden, and never the one used last. The page of new work, "+", a workspace started from a pull request, a new scheduled task's form, the bar at the bottom and the button that writes a commit message ask one rule. Where the default is a Terminal only, the bar names none.
- **A window's Settings hold for every computer it shows; a phone, which has none of that kind, asks the computer.** The computer tells its own default for all projects in `lastStart` as `always`, beside what was started last.
- **A used-up profile starts its fallback from wherever the start comes, and it is said** (ADR-0038): Search and a pull request too. A scheduled task has no window that could do it, so the computer that runs the task does, and the run's line in its history says so.
- **A scheduled task and `projects create` start where the project's new work starts**: at the branch its page names under Starts From, else at its default branch, whatever is checked out in its folder. A run is not noted as what the project was last started with: nobody chose it at that moment.
- **A copy of a chat goes on with that chat's model and effort**, as the chat has them, not as its profile does. What the chat was allowed to do is not taken along: a copy begins in the person's own mode, as every chat that is begun does.

## Considered options

- **Keep the last choice, and say so in the guides**: nothing to build, and the quiet change stays: one hard job makes every later start slower and dearer, on every computer's window and phone alike.
- **Remember the last choice for each project**: the same surprise in a smaller place, and one more thing a person cannot see before it happens.
- **Ask at each start whether to keep it**: a question at every start for what is wanted once in a while.
- **A tick beside the choice** (chosen): nothing is kept without a press, and the press is where the choice is.

## Consequences

- Whoever starts with the same other model each time makes it the default once. That is the price of it.
- A computer with an earlier Moonship still writes a start's model and effort into the profile. It tells no `always`, and by that a window knows it: there is no tick for its accounts, and it goes on as it did. An earlier window or phone on this computer starts as ever, and what it chooses is not kept.
- A start that names the profile's own model and effort names nothing, and runs as the profile is set up. One made just after the tick was pressed names them all the same, since its computer may not have them yet.
- A computer that cannot keep what the tick asks says why, and the tick shows again what holds there.
- `moonship projects bases` marks the branch new work starts from with "Default branch", as the window's list does, so that a phone and a script start there too. Where that branch is the one checked out it is the first of the list.
