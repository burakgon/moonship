# The list's order and its groups are kept by the computer that has the projects

The list told a computer's projects in the order they were added, and a project's workspaces in the order they were made. With a dozen projects, the one a person works in every day stood wherever it happened to come in, and what belongs together stood apart. A pin lifts a few to the top; it gives the rest no order.

The list is therefore **in the person's own order, and in their own groups**:

- **The computer that has the projects keeps both.** Its Core lists the projects in that order, so every window, phone and script sees the same one, on whatever computer it runs. Those written before there was an order see it too, since they show the list as it is told.
- **It is a file of its own beside the catalog**, `restore.projects.order`: every project with its workspaces, alone or in a group with its name and colour. The catalog stays in the order things were added. An earlier Moonship writes the catalog back without what it does not know, and leaves this file alone. Until something is moved there is no such file. One that does not read is not written over: the list then stands as it was added, and a change is refused with the reason.
- **A group is a name and a colour over some projects of one computer.** A project is in one group at most, a group is in none, and one whose last project leaves is gone.
- **A change names a neighbour, never the whole order**: this project before that one. Two people who move something at once both keep their move, and a window with an old list puts nothing back that another one changed.
- **What is pinned stays on top**, over every group. A pin is for now, a group is where a project belongs: once unpinned it stands in its group again.
- **Only a person arranges the list.** A program in a Terminal, an agent too, reads the order and does not change it, as with a project's settings.
- **What is folded is each window's computer's and each phone's own**: it follows the room there is, not the work. A folded group keeps in sight the rows that need the person, each under its project, so that folding never hides a question.
- **Everything a drag does to this order a menu does as well.** A drag is quick where it works; a menu is found, works by the keyboard, and says why something cannot be. On a phone a row is held and moved with the finger, as everywhere else on it: its menu offers no step up or down, which only TalkBack, VoiceOver and a keyboard have there.
- **An agent's row is moved by its tab.** Among the agents of a folder the order of the list is that of the tabs, which the Core has kept since before there was a list: a drag there asks for that, and nothing of it is in the file. `docs/cases/moving.txt` says for the phones what may go where; the window lets the same go there.

## Why a group is of one computer

A group over two computers has no one to keep it. Both Cores would hold a half, and would have to agree on its name, its colour and its place, also after one of them was away while the other was changed. Whenever a computer is not connected, half of the group would be missing, and a person could not tell that from projects that left it. Each window and phone knows another set of computers, so the same group would be another one on each. And the list tells of computers first, since where work runs decides what it can do.

## Considered options

- **Each window keeps an order of its own**, as it does with what is folded: a second computer and a phone would each show another list, and ⌘1 to ⌘9 would count other rows in each.
- **The catalog's own rows in the new order**: that order says when each was added, by which a project without a colour gets one, and an earlier Moonship that writes the file back would lose the groups.
- **The whole order sent at every move**: the later of two moves undoes the earlier one, and a window that has not heard of a new project would drop it.
- **Groups over several computers, kept by the window**: see above.
- **This one** (chosen).

## Consequences

- `moonship projects list` gains `"projectOrder":true`, the word by which a computer says it can, with `"groups":[…]` beside it. Its rows come in the person's order. Once something was moved, each row has `"added"`, its place in the order of adding: a project's automatic colour goes by it and stays as it was when the project moves. A window from before counts by the order of the list, and may show another automatic colour.
- New words: `projects order` and `projects groups`, with `new`, `put`, `rename`, `color` and `apart`. They travel in the one tag every project command has, so nothing is added to the wire. Against a computer of before, the window offers the moves and says "Update Moonship on studio to arrange its projects."
- A new project comes last and in no group, a new workspace last in its project; one removed and added again is new. A project whose folder moved keeps its place and its group. A project's own folder stays the first of its rows.
- A window shows a move at once, by the same rules the Core has, and takes it back with the reason where the Core refuses it.
- A project's pin, name, colour and mark are told as the order is, so that every window and phone shows them without being asked to read the list again.
- Nothing is moved while a filter leaves out part of the list, or on a computer that is not connected: what lies between is not seen.

## Addendum, 2026-12-27 (0.50): the list orders itself, by when the person last wrote

An order by hand is right on the day it is made. A person works in one project this week and in another one the next, on several computers, and nobody goes on arranging: the order told of a month ago, and what a person had just written in stood anywhere.

**Dragging, the groups, `projects order` and `projects groups` are gone.** A project stands where its person last wrote in it: their message to a chat, their answer, words typed at an agent in its own program, work they begin. What an agent does moves nothing, nor does a scheduled task. A shell alone is written to nobody: a project with nothing else counts by when it was last looked at.

- **Each computer keeps when that was**, for each agent, each workspace and each project, and for what is in no project, in its file `list`, and tells it at the end of the `Sidebar` message with no limit of age. So every window and phone knows the same, also one that was closed meanwhile.
- **Each window and phone makes the order of it by itself**, of all computers together, which no single computer could keep. That is what this decision had against an order in each window, and it no longer holds: they all go by the same times. How long a list lets something stand where it is while a person is at it depends on where their hand is, and only the window or the phone knows that.
- **A pin stays**, the one way to hold a project on top.
- **`restore.projects.order` stays as it is on each computer**, and `projects list` tells the rows in that order, with `added` where a person once arranged them: for older windows and phones, which show the list as it is told, and for a project's automatic colour. Nothing changes it any more but what is added and removed. A group that stood in it gave its place to its projects.
- **`projectOrder` and `groups` are not told any more**, so that an older window or phone offers no dragging and no groups. One that asks all the same reads that they left with 0.50.

## Addendum, 2026-12-28 (0.50.1): by the last word at every moment, and never by a look

A window and a phone no longer let the order stand while a person is at them, and a shell counts by the last command that was typed at it, not by the last look (ADR-0024). So the order is the same on every screen at every moment, which it was not while each held its own.
