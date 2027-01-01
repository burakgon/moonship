# One yes sets the agents of every computer up, and the Core keeps them so

Moonship puts something into the agents: a skill, a hook in the settings of Claude Code and Codex, a mod for Claude Code and an extension for Pi. Codex, OpenCode, Pi and Antigravity read the skill from one folder that they share. Until now the App asked for it, in one place after another: a card that came by itself about Claude Code's hook, a second one about its mod, and a menu item that did all of it, on the computer in front alone. An account with a folder of its own got a skill or a hook from its first start on, if its agent's usual folder had them. The skill was renewed as the App started, so a computer that is only ever connected to kept the one of the day it was set up, and a person with four computers had to know of the menu item, and press it on each.

One yes is enough for every computer, every agent and every account, those that come later too. After it there is nothing to press.

- **It is asked where it is seen.** A quiet line at the foot of the Sidebar names the computers whose agents do not know Moonship: "Set Up Agents on 3 Computers". It comes only while one is connected that lacks it and of which nobody said no, never as a card in front of the work, and after a line about a newer Moonship. The Welcome page, Settings › General, Settings › Agents and the menu open the same card. It names every computer with its agents and accounts, and under Details each file. A computer that is being added has a tick for its agents, on where those of this computer are set up.
- **The Core does it, not the App.** Once it has begun, however the update that began it came, as an account or an agent is added, and before an agent starts in a folder of its own, it puts what the yes holds for and renews what an earlier Moonship put. It does so beside its loop. A start waits for its own folder alone, and half a second at most for another program that is at it.
- **What the person said is kept beside Restore's file, and not with the settings.** Settings are carried from computer to computer in files of the person's own; a yes says something of one computer. The same file has what Moonship put where, with the edition and a digest of its bytes, and what other computers are owed. Where that file is lost, what stands in the agents' folders says it again, and nothing is asked anew. The yes covers what the card's Details name; should Moonship ever put a new kind of thing, it asks once.
- **What Moonship puts there is the person's.** Renewed is only what Moonship knows byte for byte as an edition of its own, or as what it noted. A changed file stays as it is and is told in Settings › Agents, with **Keep Mine** and **Use Moonship's**. One that was taken away stays away, in the usual folder and in an account's, until the person puts it back. One of a later Moonship stays. Settings that cannot be read, or that belong to somebody else, are left and named with the reason.
- **Another computer is asked by its own Core.** The window tells it yes or no, over the connection that is there, and it does the rest itself; it is the same request for this computer. Only a person says it: a command in a Terminal of an agent is refused. Each Core tells with its list how each account stands, so every window, and later a phone, says the same.
- **One that is away is owed it.** This computer keeps what was said of a computer that did not answer, a yes, a no or that Moonship is to go, and a window says it there as that comes back, without a word unless it fails. A Core keeps no connections, so this waits for a window of this computer's.
- **An older Moonship is updated first**, in the same press, as an update of Moonship on another computer is anywhere.
- **What was said to an earlier Moonship still holds.** An agent that has something of Moonship's has it by the person's yes, with all its accounts. Not Now to the card about Claude Code's hook is a no for that computer, and a hook or a mod that was taken out since stays out.
- **Codex asks for itself, and Moonship never answers for the person.** Codex runs a hook only once the person approved it, and keeps that by the place of the hook in its file. Until then the account's row says so, with **Approve in Codex…**, which opens Codex in a tab, where it asks as it starts. In a chat it asks nothing and leaves the hook out, so the first chat with that account says it, once.

## What it cannot see

A Moonship knows an agent by its folder or its program. One that is installed by hand is found once it is typed in a Terminal of Moonship's, or as the Core begins the next time; one that Moonship installs, and an account that is added, at once.

## Considered options

- **The App goes on doing it, for every computer over its connections.** Every window would write into other computers' files, two of them at the same time, and a computer whose Moonship is updated while no window looks keeps old files until one does.
- **Without asking.** Moonship writes into the settings of other programs. ADR-0004 says that it asks, and once is not much.
- **The yes with the settings.** It would be one file less, and would tell a computer that has nothing yet that it was asked.
- **Looking again now and then whether an agent was installed by hand.** Work for every day because of one that comes once a year.
- **One yes, kept and carried out by each computer's Core** (chosen).

## Consequences

- `moonship skill setup` and `remove` do the same for this computer as before, now in every account's folder. `--everywhere` says it to every other computer too, and `moonship skill status` has `--json` and `--everywhere`. A skill or an extension that was changed is left alone, where `setup` wrote over it before: `--force` still does.
- From 0.62 `remove` leaves such a one alone as well, and says where it is: what a person wrote into it went with it before. Nothing is written into a file that cannot be read, that may only be read, or that another program saved meanwhile (ADR-0091). The Core looks again and says why until then.
- From 0.62 a note of what the person said that is damaged is taken for no answer at all, neither a yes nor a no. It is put aside, and the card asks once more and says why. Until then it was taken for a lost one, and what had been taken out could come back. What is noted of a folder that is away, as that of an account on another disk, holds until the folder is there again.
- Where no agent is found, nothing is put. Before, the skill that agents share was put all the same.
- The cards about Claude Code's hook and its mod are gone, and what they noted is read once and taken over.
- A computer with a Moonship of before says nothing of its agents. The card names it and updates it first, and the line does not count it.
- `moonship hooks install` and `remove` change Claude Code's hook alone, as before, and are no yes and no no for the rest.
