# Moonship puts itself on another computer, when asked to

A Bridge needs Moonship at both ends (ADR-0010). Until 0.17.1 the card said that it was missing there and left the rest to the user: find the release for that computer, unpack it, install it, come back. The Linux package also asks for a recent system, so it didn't start on many servers at all. And a computer with an old Moonship only ever said that something could not be shown.

From 0.17.2 Moonship goes there over the SSH connection that the user already has:

- **Only on a press.** The card says what is missing, how large it is and where it goes. Nothing is put on a computer by connecting to it, and nothing is updated there without a press either.
- **One static program for Linux**, built for musl, without the window and the browser: 8 MB that run on every distribution, on x86-64 and Arm. It goes into `~/.local/lib/moonship` with a link in `~/.local/bin`, which is where the package puts itself. So either can follow the other.
- **Never above the account**: no administrator rights, nothing outside its home. A Moonship that someone else installed there for everybody is named, not replaced, and a newer one is left alone.
- **A package updates itself** from its own signed releases. The Mac's app and the Linux desktop have their updater, so it is asked to do its work.
- **The app says which program is the right one.** A release is built with the size and the SHA-256 of both programs in it, and is signed as a whole. They are downloaded from that very release, compared, kept for the next computer and sent through the connection. A download that broke or was cancelled goes on from there with the next press, and none ends because it takes long (ADR-0007). The other computer needs no way to the Internet.
- **It takes the place of what was there at once or not at all.** It is unpacked beside it, run once, and only then renamed. The Keeper and its Terminals go on through a Handoff (ADR-0005). A cut connection or a full disk leaves what was there before.

## Considered options

- **Tell the user what to run there** (until now): honest, and the point where most give up.
- **Download it on the other computer with `curl`**: short. Servers are often cut off from the Internet, and a script from a pipe asks for more trust than a program whose checksum is known here.
- **Send this computer's own program**: nothing to download, but a Mac has none for Linux.
- **Put it there when connecting**, as editors do with their servers: one press less. The other computer belongs to someone, and an account that gets a program without being asked is a reason to distrust all the rest.
- **The program from the Linux package**: 45 % faster with a flood of output, and it needs glibc 2.35. No agent writes that fast.

## Consequences

- Two more files belong to each release. They have to be built before both packages, because the packages carry their checksums.
- A Mac without Moonship got it the way the first one did: the app had to be opened there once. From 0.19.0 it gets the program alone, too, signed, and for Apple silicon. Moonship isn't made for Macs with an Intel processor, and says so.
- What SSH starts on a Mac is in a background session, where the login keychain is locked, and so are the programs of a Keeper it starts. From 0.19.0 such a Keeper goes into the session of the person logged in at that Mac, through a job of launchd that is taken away again at once. Nothing is installed for it, and it starts nothing with the Mac.
- The program there can serve Terminals, projects, changes and chats. It has no window, and can't put itself on a third computer.

## One press for all of them

Whoever has three other computers pressed Update three times after each release, and until then each part of Moonship said that something could not be done there. Since then one press does it for every connected computer whose Moonship is older, and it is offered where the person is: at the head of their list, at the foot of the Sidebar once Moonship here was updated, beside the computers the Agents page leaves out, in Search, and as `moonship bridge install --all`.

- **It is still a press.** The offer waits until the connections stand, waits behind an update of Moonship here, and does not come back for a version once it was put away.
- **Each goes its own way**, as with one press on its row, and at most four at once: one that is refused or cut off says so and holds up none.
- **The program for one kind of computer is downloaded once**, by whichever needs it first; the others wait for that one.
- **Whoever is updated was connected and stays so**: Cancel ends the update alone, and once the new Moonship is there the connection goes over to it with all that is open, so that nothing typed there meanwhile is lost (ADR-0010).
- **Only a person asks for it.** `bridge install` is refused to what runs in a Terminal, as an agent does: it puts a program on another computer in that person's name.
