# Another browser's cookies are read only at a press, for the sites ticked

0.29 gives Moonship's browser profiles on a Mac (ADR-0008): each keeps its cookies, storage and cache apart, so that a site can be signed in twice. A new profile is signed in nowhere, and signing in again to every site a person works with, in every profile, is the chore that keeps them in their own browser. T3 Code copies the cookies of a whole browser profile; Orca copies those of all sites, of the page's own site, or of the sites a person chooses.

Cookies are sign-ins. Moonship's browser is the one agents open pages in and read (`moonship browser`), so a cookie copied into it is a sign-in an agent can use.

From 0.29, Import Cookies… copies another browser's cookies into a browser profile:

- **Nothing is read before a press.** The sheet first lists the browsers of this Mac that keep cookies, each profile of theirs on a row. Their cookies are read once the person chooses one.
- **Nothing is ticked.** Choosing a browser lists its sites, each with how many cookies it keeps; the person ticks the sites to bring along, or searches and ticks those shown. Only those sites' cookies are copied, and the profile's own cookies of the same sites are replaced.
- **What the system will ask is said before it asks.** Chrome and its kin seal their cookies with a key in the person's keychain, and macOS asks at Import whether Moonship may use it; Safari's need Full Disk Access for Moonship. A refusal is said in words, with Try Again. A browser that runs is read as it is on disk, and the sheet says so.
- **The cookies are copied on this Mac and nowhere else.** None goes to another computer or a phone.
- **A browser that cannot be read whole is not offered.** Cookies Chromium would not take as they were are left out by site, and the end of the import names them.

## Considered options

- **All cookies of a browser profile**, as T3 Code copies them: every bank and mail account of the person, signed in, in the browser their agents drive.
- **The page's own site at a press**, as Orca offers beside a choice of sites: one site at a time, where a sign-in often needs two (a site and the one it signs in through).
- **No import**: every site signed in again by hand in every profile.
- **This one** (chosen).

## Consequences

- A site that signs in through another, such as Google, needs that site ticked too.
- Cookies imported age as they would in their own browser; a site that signs the person out there does not sign them out here.
- Linux has no browser profiles yet, and no import.
- Clear Data… on a profile takes away every cookie it holds, imported ones too.

## Addendum, 2026-12-31 (0.59): a whole profile, for the person alone

The menu of a page's profile brings a whole profile of the person's own Chromium browser along, all its cookies and what its sites keep beside them ([ADR-0088](0088-a-person-chooses-a-pages-browser-profile-and-which-agents-may-use-it.md)). What was turned down here is right as it was: such a profile must not be signed in in the browser that agents drive. It is closed to every agent until the person opens it. Import Cookies… stays for single sites, and Linux has both.
