# Each workspace with a folder of its own has ten ports

Two agents work on two branches of a project, each in a folder of its own, and each starts the project's server. Both ask for port 3000. One fails, or takes the next free number without a word, and nobody sees which page is whose: a person looks at one and judges the other, and an agent tests what another agent wrote. ADR-0021 left this open.

A server has to know its port before it starts, from something it reads. And the repository may not be changed for it: whoever else clones it works without Moonship.

From this version:

- **Each workspace whose folder is its own has ten ports.** The Core gives them as the workspace is made, or as one that was there before first opens a Terminal. It keeps them beside its catalog until the folder leaves the list, so they are the same after a restart. Ten, because a project often has more than one server: a script counts on from the first, as in `$((MOONSHIP_PORT + 1))`.
- **Programs read them from their environment.** `MOONSHIP_PORT` is always the first. `PORT` is the first too, which Next, Rails, Angular and many other servers read, and so is `CONDUCTOR_PORT`, for scripts written for Conductor. Terminals, agents, chats, setup and actions have them, those that run before a workspace is deleted as well. What a person says of `PORT` wins: the project's variables, a profile, a shell's own files.
- **They are from 20000 to 31999**: over the ports that servers have by themselves, and under those that Linux (from 32768) and macOS (from 49152) give out for connections. A ten with a well-known server in it is left out, as MongoDB's 27017 is, and those from 30000 on, where Kubernetes has its services, come last. Before a ten is given, each of its ports is tried; where something has one of them, the next ten is taken. A ten that another workspace had is given again last of all, since a page or a script may still name it.
- **The project's own folder has none**, nor has a temp project. There 3000 and 5173 stay what they are, and a sign-in that comes back to `localhost:3000` goes on working. The tick "Give each workspace ports of its own", under a project's variables, takes them from its other workspaces too.
- **The ten is the folder's.** Two pieces of work in one folder share its files, and so the server that runs on them: they have the same ten.
- **The port is said wherever the server is met**: on the button of its action ("Dev · 21340"), at the end of its page's tab, in the address, and in Search beside the name of the workspace. It is the port the server itself said, which may be another than the one it was given.
- **Where a port is in use, Moonship says who has it, and changes nothing by itself.** For a Terminal of its own it offers Show. For any other program it offers Use Other Ports, which gives the workspace another ten and starts the action again. It ends nobody's program.
- **A server that does not read `PORT` gets an action, not a change to its repository.** Vite and Django are proposed with the port in their command: `pnpm dev --port ${PORT:-5173}`, `python manage.py runserver ${PORT:-8000}`. The same command works in the project's own folder, and for whoever has no Moonship.
- **Codex is told in its own ways.** One server runs the commands of every Codex of an account (ADR-0023), in the environment of the Terminal that started it first. A chat therefore gives its conversation the variables with that conversation's own settings, and in a Terminal the text that Codex reads at its start names the ports, or the person's own `PORT` where there is one.

## Considered options

- **Leave the port to each server, and only show which one it took**: nothing to give, and the number is another at each start. No agent knows its own page before it has read the output, and of two servers of one project neither knows the other's address.
- **One free port for each service that a file in the repository names**, as Paseo does (`PASEO_PORT`): exact, and only for projects that keep such a file.
- **Numbers in the 4000s and 5000s**, which look like a development server's: many of them do have one, and there is no room for a thousand workspaces.
- **Ten for each row of the list**, also where several share a folder: the second agent would be told a port on which nothing answers, while the server of its files runs on another.
- **Another ten at once where one is in use**: the number would change under a page that is open, a script and a person who remembers it.
- **Ten for each folder, kept, with Use Other Ports at a press** (chosen).

## Consequences

- A sign-in that comes back to a fixed address such as `localhost:3000` does not work in a workspace, and a tool that reads `PORT` for something else gets a number it does not expect. `PORT=3000` among the project's variables, or the tick, puts either right.
- After Use Other Ports the action has the new ones. A Terminal that was open goes on with the old until it is opened anew, since nobody can change the environment of a program that runs.
- Docker Compose follows only where its file says `${PORT:-3000}:3000`. Elsewhere two workspaces clash as they did.
- There are 1,186 tens, and a catalog holds 1,024 workspaces. Where none is left, a workspace opens without ports.
- Two accounts of one computer do not see each other's workspaces. Each begins at a place of its own among the tens, so that they seldom ask for the same ones.
- A chat with Codex has the project's own variables too, which reached every other agent before and not Codex.
- `projects list` tells the port of each workspace, and `"ports":true` for a computer that gives them. An earlier window or phone leaves both out. An earlier computer gives none, and the tick's place says to update it.
