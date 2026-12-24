package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What of the changed files the next commit takes, and that it takes nothing that was not shown. */
class ChangesChoiceTest {
    private fun file(path: String, staged: Boolean = false, unstaged: Boolean = !staged, code: Char = 'M', from: String = "") =
        ChangedFile(path, from, code, staged, unstaged, 3, 1)
    private fun marks(choice: Choice) = choice.files.map { it.second }
    private fun taken(choice: Choice) = choice.taken.map { it.path }

    /** On an approval's card and in a session's menu, as in Changes. */
    @Test fun changedLinesAreSaidWhereThereAreAny() {
        assertEquals("+3 −1", lineWords(3, 1))
        assertEquals("+3", lineWords(3, 0))
        assertEquals("−1", lineWords(0, 1))
        assertEquals(null, lineWords(0, 0))
    }

    @Test fun whereNothingIsStagedTheCommitTakesEveryFile() {
        val all = Choice.of(listOf(file("a.rs"), file("b.rs", code = 'A'), file("c.rs", code = 'U')))
        assertTrue(all.all && all.whole)
        assertEquals(listOf("a.rs", "b.rs"), taken(all))
        assertEquals(listOf(Tick.On, Tick.On, Tick.Off), marks(all))
        // Some are staged: those go in, and one staged in part says so.
        val some = Choice.of(listOf(file("a.rs", staged = true), file("b.rs", staged = true, unstaged = true), file("c.rs")))
        assertFalse(some.all || some.whole)
        assertEquals(listOf(Tick.On, Tick.Part, Tick.Off), marks(some))
        assertEquals(listOf("a.rs", "b.rs"), taken(some))
    }

    @Test fun whatWasPressedStandsBeforeTheComputerHasToldIt() {
        val files = listOf(file("a.rs", staged = true), file("b.rs"))
        assertEquals(listOf(Tick.Off, Tick.On), marks(Choice.of(files, mapOf("a.rs" to false, "b.rs" to true))))
        // The last one is taken out: none comes back by itself.
        assertEquals(listOf(Tick.Off, Tick.Off), marks(Choice.of(listOf(file("a.rs"), file("b.rs")), none = true)))
    }

    @Test fun anAmendTakesOnlyWhatIsStaged() {
        assertEquals(emptyList<String>(), taken(Choice.of(listOf(file("a.rs"), file("b.rs")), amends = true)))
        val one = Choice.of(listOf(file("a.rs", staged = true), file("b.rs")), amends = true)
        assertEquals(listOf("a.rs"), taken(one))
        assertTrue(one.shows(listOf("a.rs")))
        assertFalse(one.shows(listOf("a.rs", "b.rs")) || one.shows(emptyList()))
    }

    @Test fun theCommitNamesOnlyWhatWasShown() {
        fun names(vararg files: ChangedFile, staged: List<String>, unstaged: List<String>?) = Choice.of(files.toList()).names(staged, unstaged)
        // Nothing is staged: the files are named.
        assertEquals(CommitNames.Files(listOf("a.rs", "b.rs")), names(file("a.rs"), file("b.rs"), staged = emptyList(), unstaged = listOf("a.rs", "b.rs")))
        // Exactly those are staged: none is named, and a part stays a part.
        val part = arrayOf(file("a.rs", staged = true, unstaged = true), file("b.rs"))
        assertEquals(CommitNames.Staged, names(*part, staged = listOf("a.rs"), unstaged = listOf("a.rs", "b.rs")))
        // Another one was staged meanwhile: naming the first would take all of it.
        assertEquals(CommitNames.Moved, names(*part, staged = listOf("a.rs", "b.rs"), unstaged = listOf("a.rs")))
        val whole = arrayOf(file("a.rs", staged = true), file("b.rs"))
        assertEquals(CommitNames.Files(listOf("a.rs")), names(*whole, staged = listOf("a.rs", "b.rs"), unstaged = emptyList()))
        // Gone since: nothing is left to commit.
        assertEquals(CommitNames.Moved, names(file("a.rs"), staged = emptyList(), unstaged = emptyList()))
        // A renamed file is both of its names.
        assertEquals(CommitNames.Staged, names(file("new.rs", staged = true, code = 'R', from = "old.rs"), staged = listOf("new.rs", "old.rs"), unstaged = emptyList()))
        // An older Moonship there commits what is staged, so nothing goes where the marks show more.
        assertEquals(CommitNames.Staged, names(*whole, staged = listOf("a.rs"), unstaged = null))
        assertEquals(CommitNames.Moved, names(file("a.rs"), file("b.rs"), staged = listOf("a.rs"), unstaged = null))
    }
}
