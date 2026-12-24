package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Removal
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the question names before a project is taken out of Moonship. */
class RemoveProjectTest {
    private val key = "a".repeat(64)
    private fun told(rows: String = "\"o\"", tabs: String = "", settings: String = "", variables: Int? = null) = runBlocking {
        val more = if (variables == null) "" else ",\"variables\":$variables"
        ProjectDirectory { Reply.Text("""{"version":1,"key":"$key","root":"/orbit","workspaces":[$rows],"terminals":[$tabs],"settings":[$settings]$more}""") }
            .removal("/orbit", ProjectListing(emptyList()))
    }
    private fun older(vararg tabs: Int) = runBlocking {
        val rows = listOf(WorkspaceInfo("o", "orbit", "/orbit", "main", "/orbit", "main", tabs.toList()), WorkspaceInfo("f", "orbit", "/orbit", "Fix login", "/w/fix", "fix", emptyList()),
            WorkspaceInfo("x", "other", "/other", "main", "/other", "main", listOf(9)))
        ProjectDirectory { throw LinkException(Failure.Remote, "Unknown Projects command.") }.removal("/orbit", ProjectListing(rows))
    }
    private fun Removal.says(changed: Boolean = false, words: Boolean = false, files: List<String> = emptyList(), working: List<String> = emptyList(),
        names: List<String> = listOf("zsh", "Fix login", "npm run dev", "Codex", "Pi", "top", "vim").take(tabs.size), rows: List<String> = listOf("orbit", "Fix login").take(this.rows.size),
        folders: Int = this.rows.size) = lines(changed, words, files, working, names, rows, folders, "studio").map { it.first }
    private val row = Say.some(R.plurals.remove_rows, 1, "orbit")
    private val stays = Say.of(R.string.delete_kept)

    @Test fun itNamesWhatClosesWhatGoesAndWhatStays() {
        assertEquals(listOf(Say.some(R.plurals.remove_tabs, 1, "zsh"), row, stays), told(tabs = "1").says())
        val all = told("\"o\",\"f\"", "1,2,3", """"new-work","copied","variables","cleanup","name-and-mark"""", 3).says()
        val pages = listOf(Say.of(R.string.new_work), Say.of(R.string.remove_copied), Say.some(R.plurals.remove_variables, 3), Say.of(R.string.remove_cleanup), Say.of(R.string.remove_name_mark))
        assertEquals(listOf(Say.some(R.plurals.remove_tabs, 3, Say.of(R.string.task_and, "zsh, Fix login", "npm run dev")),
            Say.some(R.plurals.remove_rows, 2, Say.of(R.string.task_and, "orbit", "Fix login")),
            Say.of(R.string.remove_settings_of, pages.reduce { before, one -> Say.of(R.string.remove_and_on, before, one) }), Say.of(R.string.remove_folders_stay)), all)
        // Two that work in the project's own folder have one between them.
        assertEquals(listOf(Say.some(R.plurals.remove_rows, 2, Say.of(R.string.task_and, "orbit", "Fix login")), stays), told("\"o\",\"f\"").says(folders = 1))
        // Four names at most.
        assertEquals(Say.some(R.plurals.remove_tabs, 7, Say.of(R.string.remove_and_more, "zsh, Fix login, npm run dev, Codex", 3)), told(tabs = "1,2,3,4,5,6,7").says().first())
        // One that is not known here is counted all the same.
        assertEquals(Say.some(R.plurals.remove_tabs, 2, Say.of(R.string.remove_and_more, "zsh", 1)), told(tabs = "1,2").says(names = listOf("zsh")).first())
        // With nothing open and nothing set only its row goes.
        assertEquals(listOf(row, stays), told().says())
        // What only a newer computer knows is no word for a person.
        assertEquals(listOf(row, Say.of(R.string.remove_settings), stays), told(settings = "\"fleet-rules\"").says())
        assertEquals(listOf(row, Say.of(R.string.remove_settings_of, Say.some(R.plurals.remove_variables, 1)), stays), told(settings = "\"variables\",\"fleet-rules\"", variables = 1).says())
    }

    @Test fun whatIsLostAndWhoStillWorksStandFirst() {
        val removal = told(tabs = "1,2")
        val rest = removal.says()
        val lines = removal.lines(changed = true, words = true, files = listOf("draw.rs"), working = listOf("Codex"), names = listOf("zsh", "Codex"), rows = listOf("orbit"), folders = 1, computer = "studio")
        assertEquals(listOf(Say.of(R.string.remove_changed) to Weight.Warns, Say.of(R.string.session_close_words) to Weight.Lost, Say.of(R.string.session_close_files, "draw.rs") to Weight.Lost,
            Say.of(R.string.delete_working_one, "Codex") to Weight.Warns), lines.take(4))
        assertEquals(rest.drop(1), lines.drop(5).map { it.first })
        assertEquals(Say.some(R.plurals.home_still_working, 3), removal.says(working = listOf("Codex", "Pi", "Claude")).first())
    }

    /** It takes a project out only while nothing is open in it, and does not tell what was set for it, which goes all the same. */
    @Test fun anOlderComputerSaysOneTrueSentence() {
        val open = older(1, 2, 3)
        assertTrue(open.waits)
        assertEquals(listOf(Say.some(R.plurals.remove_close_first, 3, "studio")), open.says(words = true, working = listOf("Codex")))
        val closed = older()
        assertFalse(closed.waits)
        assertEquals(listOf("o", "f"), closed.rows)
        assertEquals(listOf(Say.some(R.plurals.remove_rows, 2, Say.of(R.string.task_and, "orbit", "Fix login")), Say.of(R.string.remove_settings), Say.of(R.string.remove_folders_stay)), closed.says())
    }
}
