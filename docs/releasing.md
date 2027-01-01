# Making a release

One command brings main's head to everybody, for Macs and Linux:

    tools/release.py 0.42.0 --notes notes.txt

`notes.txt` says what is new: a sentence or two, then rows that begin with `- `, under `### ` headings where there are many. The command makes the version's commit, tries it once, builds and signs the packages beside that, has the last release update itself to this one on each system, and makes it public when all of that is well. Nobody has to stay beside it, and closing the Terminal does not end it.

Each step begins the moment what it needs is there. At the end stands a table of what each step took, what it may take, and which steps the whole release waited for.

## When something falls

It says which step fell and why, and nothing is public. What ran beside it goes on to its end and is kept.

    tools/release.py look      # where it stands
    tools/release.py again     # goes on: only what fell, and what needs it

A test that fell is run again by itself. Where it is right each time it holds nothing: it fell beside many others. Where it falls alone too it is to be mended, or a word of yours lets it stand, and that word is kept with the result:

    tools/release.py again --stands "chat::queue::waits: the test counts on a clock this computer has not"

`--anew STEP` has a step done again although it went well. A battery that runs low, a login that has ended, an answer that Apple does not give or a Mac whose disk service stands still, which then makes no disk image until it was restarted, are said before anything is built.

## What is tried

One short run on this Mac: the tests that open no window, some three thousand, in a minute or two. Beside it the packages are made, so nobody waits for it. Then the last release takes this one on each system, with a Terminal at work that has to go on, which is a minute more.

The result belongs to the content of the files it is made from, not to the commit. What passed when a branch was brought onto main (`tools/land.py`) is not run again, and neither is what passed on the commit under the version's own, as long as that changes nothing but numbers and notes.

The tests that open windows and begin agents are for whoever changes what they are about: run those by their names, once, while you work on it (`cargo test -p moonship --test bridges desktop::opening`). Every test there is takes about three and a half minutes on a Linux computer with 24 processors, each as a program of its own: `cargo nextest run --workspace -j 60` ([cargo-nextest](https://nexte.st), `.config/nextest.toml`). No release and no landing waits for them, and nothing is tried on GitHub's machines. That keeps a version a matter of minutes, and a fault that slips through is mended by the next one, as quickly.

The version's commit goes onto main first. Others may land on top of it while the release is still being made: it stays the commit that was tried. The files lie in a draft that nobody sees until the last step. That step compares every size and sum with GitHub's, sets the tag and opens the release.

## Packages while the commit is tried

    tools/release.py 0.42.0 --of TREE

takes the commit that TREE stands on, where that is the version's own, before main has it: whoever brings it there tries it meanwhile, and the packages are made beside that. They are most of what a release takes. None of it is anywhere before main has that very commit. Where main does not get it, whoever tried it writes why into `target/parity/releases/0.42.0/never`, and the release ends there.

## To try it

    tools/release.py 0.42.0 --trial look --notes notes.txt

makes the packages of the commit you are on, with a key of their own that no installed Moonship trusts, and ends there. `python3 -I tools/test-release.py` goes the whole way to a public release against a GitHub of its own, `python3 -I tools/test-road.py` tries what runs the steps, and `tools/test-land.py` what brings a branch onto main.

## What it needs

An Apple silicon Mac with the Developer ID in its keychain, `notarytool`'s login kept as the profile `moonship-notary`, the key for the Linux packages (`tools/sign-linux.sh`), `gh` with a login that may publish, `zig` and `xz`; and an x86_64 Linux computer. How that one is reached, and all else that belongs to your computers and not to Moonship, stands in `target/parity/release/here.json`:

| | |
|---|---|
| `home`, `build`, `public` | the checkout of main, the tree that releases are built in, and everybody's repository |
| `there` | a program that runs the building steps on the Linux computer |
| `programs` | where you have a second Linux computer: a program that compiles the one for aarch64 there, which Moonship brings to other computers. Where it does not answer the first one does that too |
| `place` | a file that is locked while something compiles or measures time on this Mac. Whoever holds it for more than the release sets `PLACE_HELD` to another: what measures time waits for that one alone |
| `tests`, `again` | what runs those tests, and one of them five times by itself |
| `range` | what looks over the version's commit before others see it |
| `update-mac`, `update-linux`, `computers` | the proofs: the last release takes this one, and other computers take their program from it |
| `long` | the longer proofs, such as two versions side by side: each with the paths it is about, and a release runs it only where it changes one of them |
| `own-mac` | what updates your own Mac at the end |
