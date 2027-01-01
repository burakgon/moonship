# A person chooses a page's browser profile, and which agents may use it

A **Browser profile** was a thing of the Mac's window alone. It was made in Settings and changed two menus deep. On Linux every page shared one, and a phone had one set of sign-ins for each computer. Of the person's own Chrome only the cookies of ticked sites came along. And every agent could use every profile: a site that a person had signed in to for themselves was open to whatever ran in a Terminal.

So a profile is now something a person picks where the page is, on every device, and something that is open to some agents and closed to others.

- **One press, right at the page.** The mark of its profile stands over a page in the window and at the head of its address on a phone. Its menu has Default, the person's own and Private. The page opens again in the one chosen, at its address, in its place and with its number, so an agent goes on with it. A page in which something was typed stays, and the other opens beside it.
- **The profiles of a computer are kept by that computer**, in one file beside its restore file. Its windows and its Core write it, each under a lock. A window of another computer and a phone ask that Core for them and change them with the same words (`browser list`, `add`, `rename`, `agents`, … in the request that tells the agents' accounts). A profile made on a phone is there in the window, and the other way round.
- **A profile says which agents may use it**, by the accounts they run with (ADR-0025), since who has an account for work and one of their own has them to keep things apart. It is either every agent but these, which lets in those that come later, or only these, which does not. One of which nothing was said is open to all, as before, and so is Private.
- **The computer that runs an agent says who asks, and the window that has the page holds to it.** The Core knows the agent by its Terminal, or by the agent that opened that Terminal, and writes who it is and what is open to it beside what is asked. The window judges it before the browser hears of anything (`app/browser_agents.rs`): in one place, for the browsers of every platform and the agents of every computer. Of a page in a closed profile an agent reads that there is one and in which profile, but neither its title nor its address. What the person handed over themselves, a note with its picture or an element they pointed at, it reads all the same.
- **Where an agent's page opens** its own word says first, then its project's, then where new pages open, then the first profile that is open to it. To have an agent's pages always open in a profile opens that profile to it.
- **An agent that wants a closed one hears what it can do instead**: which profiles are its own, and to tell the person what it needs the other for. The window says so once, with **Allow**.
- **Only a person changes any of this.** A program in a Terminal may read which profiles there are (ADR-0047's rule, `who.rs`).
- **A profile of the person's Chrome is a press away as well**, and so is one of the other browsers made of Chromium. The menu lists them by name; nothing else of them is read before one is chosen. Then a card says what is copied, with **Agents may use it, too** not ticked: its cookies, and what its sites keep in local storage and databases, go into a profile of its own here, and the page opens in that. From then on it is one press like any other. **Bring Sign-ins from Chrome Again** takes them once more.
- **In a workspace of another computer the menu begins with that computer's profiles.** Its pages go out from there (ADR-0073), and its agents use those that are open to them. Each has sign-ins of its own here, as that computer's browser had. The person's profiles on this computer follow, under a line that says what is different: they go out from here, and that computer's agents do not see them.
- **A phone keeps sign-ins for each profile of a computer**, where it kept one set for the computer (ADR-0075). The way out stays one for the computer. Default goes on with what the phone had, and Private keeps nothing.
- **Linux has all of it**, with a request context for each profile as on the Mac.
- **Where one side is of before this, all is as it was.** A phone shows no profiles for a computer that tells of none. A window that does not know what is open to whom is not asked for an agent that Default is closed to.

ADR-0039 has only ticked sites copied, because agents drive this browser. That stays for bringing single sites into a profile. A whole profile may come at one press because it is closed to every agent until the person says otherwise, which keeps what that decision was for.

## Considered options

- **Open the profile of the person's own browser itself.** Chromium locks a profile's folder for one program, another version may write it anew in a form that the first cannot read, and a browser that runs would have to be quit.
- **Drive the person's own browser from outside.** An agent would have every sign-in in it, Chrome does not let its usual profile be driven by a port since version 136, and a phone would have nothing of it.
- **A profile for each project, and no word on agents.** Two agents in one project are not always to have the same, and a person's own page is often in that project, too.
- **A list of sites for each agent.** One sign-in leads through several sites, and nobody knows them all beforehand. A profile is the border that Chromium itself keeps.
- **By program, Claude Code or Codex, and not by account.** It is simpler, but gives the account for work what the private one has.
- **Ask each time.** An agent that works while nobody looks would stand still.
- **Hold to it in the browser hosts.** That is three places in two languages for one rule.
- **This one** (chosen).

## Consequences

- **It rules what agents do through Moonship, and is no wall against a program that runs as the person.** An agent that may run any command can read the files of its user, those of any browser among them, as it always could. What keeps it from that is its own sandbox.
- A page that changes its profile loads anew. What a script put into a form does not count as typed.
- Some sites tie a sign-in to the browser it was made in: they ask to sign in again here. Passwords, extensions and history do not come along.
- Sign-ins that were brought age on their own: a site that signs the person out in their Chrome does not sign them out here.
- Sign-ins stay where they were made or brought. A profile on a phone has the same name and the same agents as on the computer, and one signs in there once for each profile.
- What a phone or another computer keeps for a profile goes the next time it hears that a person removed it, which the list says by the profile's id. That a list does not have a profile is no such word: it may not have been read, and every sign-in there would go for that.
- What an agent did in a profile before it was closed to it stays done.
