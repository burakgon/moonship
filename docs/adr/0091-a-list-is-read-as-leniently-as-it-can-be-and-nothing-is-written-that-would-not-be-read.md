# A list is read as leniently as it can be, and nothing is written that would not be read

On the first day of 2027 a Mac was restarted as usual, and Moonship came up without a single project: “Cannot read Projects. Check this file and your Moonship’s version.” The files were whole and of the right version. Two works of one folder had one name in them. Since 0.50.2 the name of closed work could be given again, while the closed work kept its row, and the reader took a file with two works of one name for one that is not ours and refused all of it. Nothing was lost, but nothing could be reached either, the message named a cause that was none, and no press led out. Everybody who had ever closed work and called other work the same way had such a file, and would have seen this at the next restart or update.

Three things had to come together. The program wrote what it did not read. The reader gave up everything for one thing it did not like. And what runs for weeks never reads its own files: a Core holds the list in memory from its start on, so the fault waited, unseen by every test that did not end the Core, for a restart.

So these hold for the list of projects from now on, and for every file that Moonship keeps of a person's things as it is brought to them:

- **The reader is never stricter than the writer.** What reads a file asks of each row only whether it can be a row at all. Whether two works should have one name is a question for the one who gives the name.
- **One bad row costs at most that row.** The others go on. A name that is none is “Folder”, of a name given twice the one that stands first in the list, the older one, gets a number, and what cannot be told at all is left out, with the file kept beside it as it was.
- **Of a damaged file all is taken that can be read,** and the copy that was flushed last (ADR-0061) gives what it has besides. Before, that copy took the place of the file, with all that had been added since. The file is put aside first, as it was. Where there is no room for that, what could be read is shown, and nothing is changed until there is. A file that is gone while its copy is there is damaged too, as Moonship always takes the copy away first, and so is one that is larger than any it writes and not whole by its own length.
- **Nothing is written that does not read back.** Each change of the list is read again from the bytes that are to be written, by the same reader, and compared, before any of it is on the disk. Where it is not the same the change is refused in plain words, and the list stays as it was: a fault in Moonship costs one press, and never the list.
- **A file has its name only once it is on the disk as a whole.** Otherwise a power cut leaves an empty one where the one before was, and a full disk the half of one. There is one way to write that keeps to this and to the rules above (`store.rs`). Whatever in Moonship writes a file in another way stands in a list with its reason, and a test falls where something does not. The hundred there are were looked at one by one for what the next start finds.
- **What cannot be read is for now.** Only a whole file of a later version, or one the system does not hand out, is not read today. Then nothing is written over it, and nothing else is thrown away because the list does not name it: tabs keep the work they belong to, and what was marked done or muted stays so. It is asked for again with each request and by the Core itself, as is a list that was not there when the Core started: what comes a moment later counts, with what was begun meanwhile in it. Where it never reads, its person can go on with the last copy or with a new list. That takes a press of theirs, and keeps the file.
- **A test that changes what is kept ends the Core behind it** and compares what the next one says. A restart is the only reader of these files, so nothing counts as tried without one.

## Considered options

- **Forbid the name again,** as before 0.50.2. The files that are out there stay unreadable, and the next rule of this kind does the same again.
- **Forget closed work at once,** so that no two rows meet. Closed work can be opened again from its conversation and keeps its numbers and its place for that.
- **Ask the person** whether the last good copy should be used. They cannot know, and everything that is asked at a start stands between a person and their work.
- **Put checksums behind each row.** It tells that a row is damaged, which the reader sees as well, and nothing here was damaged.
- **This one** (chosen).

## Consequences

- A version before this one still refuses a file with two works of one name. This one writes such a file right at its first start, so that going back is possible afterwards.
- Two works that were called the same differ by a number after the first start, as “Notes” and “Notes 2”. The one that stands first gets it, which is the closed one, unless the other was there before and was named anew since.
- Each change of the list is encoded and read once more in memory. In a build without optimizations that takes 0.3 ms for 42 works and 6 ms for 1,024, the most there can be.
- A row that Moonship cannot read is not in sight and is said once, with the name of the file that has it. Before, one saw that something was wrong as nothing was there.
- The small files beside the list have no copy that was flushed last, as what is in them can be set again. One of which nothing reads is put aside as a Core begins, and begins empty. It was only shown as nothing before, and never written over: that kept the file, and refused each change of a setting, and each leave for what a repository’s Git runs, for as long as it stood there.
- No version so far reads more than 1,024 works, so no more are written. Where new work needs a place the oldest closed work in a project's own folder gives way, with the change that needs it: none that a tab which waits, or a run of a task, comes back to, and what a person named last. No list shows closed work, so a list that refused new work for it left nothing to press. 4,096 are read from now on, for the day on which more can be written.
