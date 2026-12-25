# Making a release

One command brings main's head to everybody, for Macs and Linux:

    tools/release.py 0.42.0 --notes notes.txt

`notes.txt` says what is new: a sentence or two, then rows that begin with `- `, under `### ` headings where there are many. The command makes the version's commit, runs both test suites on it, builds and signs the packages, has the last release update itself to this one on each system, and makes it public when all of that is well. Nobody has to stay beside it, and closing the Terminal does not end it.

Each step begins the moment what it needs is there. At the end stands a table of what each step took, what it may take, and which steps the whole release waited for.

## When something falls

It says which step fell and why, and nothing is public. What ran beside it goes on to its end and is kept.

    tools/release.py look      # where it stands
    tools/release.py again     # goes on: only what fell, and what needs it

A test that fell is run five times more by its name, so that you see at once whether it falls always or now and then. It holds the release all the same. Only a word of yours lets it stand, and that word is kept with the result:

    tools/release.py again --stands "chat::queue::waits: the test counts on a clock this computer has not"

`--anew STEP` has a step done again although it went well. A battery that runs low, a login that has ended or an answer that Apple does not give are said before anything is built.

## What counts as tried

A suite's result belongs to the content of the files it is made from, not to the commit. What passed when a branch was brought onto main (`tools/land.py`) is not run again, and neither is what passed on the commit under the version's own, as long as that changes nothing but numbers and notes.

Within a suite the same goes for each test program (`tools/suite.py`). What it said counts again where the program itself, the `moonship` it starts, the files it may read and the system are the same to the byte, so a change to one unit test does not run the window tests again. What fell then has fallen still.

As a branch lands, this Mac runs those of its tests that open no window. The others wait for a release, since they take the whole Mac. Where another has it at that moment, `land.py` says that they were not tried.

The version's commit goes onto main first. Others may land on top of it while the release is still being made: it stays the commit that was tried. The files lie in a draft that nobody sees until the last step. That step compares every size and sum with GitHub's, sets the tag and opens the release.

## The Mac's suite on GitHub's Macs

    tools/suite.py mac

has five of GitHub's own Macs run every test of the Mac for the commit you are on, each a part of them, and writes down here what came of it. A release takes that result as it takes one of your own Mac, which is free meanwhile. With `tools/suite.py mac` as `mac` in `here.json` a release asks for it itself.

The commit goes to a branch of its own for this, `suite/…`, which everybody can read until the result is here. What is not public yet must be fit for that: `range` says so, or you do with `--checked`. Ended before its time, the command takes the branch away, and the machines end too.

What fell is told by its name, with its words in the log and how often it was right in five times alone. The run on GitHub never counts as failed, whatever fell: a mail would come for each. These Macs have three slow cores, and in the first minutes after they came up macOS's own work holds their disk. The log has a line every ten seconds of how busy each was, so that you see whether a test fell beside that.

The tests are shared out by how long each took the last time. They have a home of their own there and no network but loopback. That home is in no temporary folder: macOS looks closely into programs begun from one, and beside our tests it took minutes for that, for which some that a test began had to wait. One shows nothing under that seal, here as there: `the_bundle_holds_the_app_signed_and_the_app_in_it_knows_it`, for which the release's own build is the proof.

## To try it

    tools/release.py 0.42.0 --trial look --notes notes.txt

makes the packages of the commit you are on, with a key of their own that no installed Moonship trusts, and ends there. `python3 -I tools/test-release.py` goes the whole way to a public release against a GitHub of its own, `python3 -I tools/test-road.py` tries what runs the steps, and `tools/test-land.py` and `tools/test-suite.py` the two tools above.

## What it needs

An Apple silicon Mac with the Developer ID in its keychain, `notarytool`'s login kept as the profile `moonship-notary`, the key for the Linux packages (`tools/sign-linux.sh`), `gh` with a login that may publish, `zig` and `xz`; and an x86_64 Linux computer. How that one is reached, and all else that belongs to your computers and not to Moonship, stands in `target/parity/release/here.json`:

| | |
|---|---|
| `home`, `build`, `public` | the checkout of main, the tree that releases are built in, and everybody's repository |
| `there` | a program that runs the building steps on the Linux computer |
| `place` | a file that is locked while something compiles or measures time on this Mac |
| `linux`, `mac`, `mac-units`, `clippy-mac`, `again` | what runs a suite, those tests of the Mac's that open no window, clippy for Macs, or one test five times; `mac` can be `tools/suite.py mac` |
| `range` | what looks over the version's commit before others see it |
| `update-mac`, `update-linux`, `computers` | the proofs: the last release takes this one, and other computers take their program from it |
| `long` | the longer proofs, such as two versions side by side: each with the paths it is about, and a release runs it only where it changes one of them |
| `own-mac` | what updates your own Mac at the end |
