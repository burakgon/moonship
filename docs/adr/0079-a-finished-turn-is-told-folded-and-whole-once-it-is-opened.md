# A finished turn is told folded, and whole once it is opened

A chat shows a finished turn as one line, "Worked for 1 h 7 m · 243 steps", with what was said into it and its last words. But its program told a conversation item by item, the last 60 and then 60 more for each page. An agent that leads others does hundreds of steps in a turn, so a page held a quarter of one. Whoever scrolled back saw bare steps, which folded away under the pointer once the turn's beginning came four pages later; the rail beside the feed, made of what the person said, stood empty; and on a phone nothing came at all until the turn was whole. In a conversation of 39,000 lines that was most of it.

From 0.48 a client that folds finished turns says so, and the program tells it what it shows of each: the turn, what was said into it and answered, its last words, questions, notes, and the steps that go on, went wrong or have pictures. The turn carries the number of its steps. All of it comes once the person opens it.

- **A page counts what is shown.** Sixty items are fifteen turns rather than a quarter of one, and a page ends where a turn begins, so nothing folds later than it came.
- **The program decides what a folded turn may show, once for all clients**, and leaves out only what none of them would. A client goes on deciding for itself which of that is in sight, by what the person chose to see.
- **A turn that is opened stands as it did until all of it is here.** Past 0.3 seconds it says "Opening 243 steps". Going to a step from What Ran asks for its turn first; so does find, for every turn that is held, before it says that there is nothing.
- **Nothing else changes meaning.** A client of before asks as before and gets the last items. A window or phone of now that talks to a program of before gets no `part`, and pages as it always did.
- **What is not known is not told as nothing.** A turn whose steps are left out is named in `left`; one that did no more than answer is told whole, and has no line to open.

## Considered options

- **Larger pages.** 1,000 items at a time are up to 4 MB and still no whole turn where it had 1,200 steps, and a phone would hold what nobody opens.
- **The client holds back a turn until its beginning is there**, as the phones did. Nothing jumps, but reading back stands still for as many pages as it takes.
- **The turn's item tells its steps in short.** Every change of a step would then change its turn as well, and an opened turn would have to be asked for all the same.
- **This one** (chosen).

## Consequences

- The program looks at each item once for what it is to its turn and keeps that beside its place in the journal, a byte for each.
- What a client works out from the steps it holds, such as the files in the card about the conversation, asks for the last turn first.
- Compactions fold with their turn. One that stands alone stays in sight.
