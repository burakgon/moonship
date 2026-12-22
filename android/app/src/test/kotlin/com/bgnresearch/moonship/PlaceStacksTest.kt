package com.bgnresearch.moonship

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** What is open in each place, and what becomes of a page that is left. */
class PlaceStacksTest {
    private class Page(val name: String, override val subject: Any? = null, override val lies: Boolean = false) : StackPage {
        var typed = ""
        var read = 0
        override val unsent get() = typed.isNotEmpty()
        override fun comesBack() { read++ }
        override fun toString() = name
    }

    private val closed = mutableListOf<String>()
    private val stacks = PlaceStacks<Page>(next = 100) { closed += it.name }
    private fun open(place: HomeTab) = stacks.pages(place).map { it.name }

    @Test fun everyPlaceKeepsWhatIsOpenInItAndAgentsAndInboxShareTheWork() {
        stacks.open(HomeTab.Agents, Page("changes"))
        stacks.open(HomeTab.Issues, Page("issue 41"))
        stacks.open(HomeTab.More, Page("settings"))
        stacks.open(HomeTab.More, Page("keys"))
        assertEquals(listOf("changes"), open(HomeTab.Agents))
        assertEquals(listOf("changes"), open(HomeTab.Inbox))
        assertEquals(listOf("issue 41"), open(HomeTab.Issues))
        assertEquals(listOf("settings", "keys"), open(HomeTab.More))
        assertTrue(open(HomeTab.Tasks).isEmpty())
        assertTrue(stacks.back(HomeTab.More))
        assertEquals(listOf("settings"), open(HomeTab.More))
        assertEquals(listOf("keys"), closed)
        assertFalse(stacks.back(HomeTab.Tasks))
    }

    @Test fun aSheetLiesOverThePageThatStaysInSight() {
        stacks.open(HomeTab.Tasks, Page("task"))
        assertFalse(stacks.deep(HomeTab.Tasks))
        stacks.open(HomeTab.Tasks, Page("form", lies = true))
        assertEquals("form", stacks.front(HomeTab.Tasks)?.page?.name)
        assertEquals("task", stacks.page(HomeTab.Tasks)?.page?.name)
        assertFalse(stacks.deep(HomeTab.Tasks))
        stacks.open(HomeTab.Tasks, Page("run"))
        assertTrue(stacks.deep(HomeTab.Tasks))
    }

    @Test fun aRowOpensItsPageInTheSteadOfWhatWasOpenBesideTheList() {
        stacks.openRow(HomeTab.Issues, Page("41", subject = 41))
        stacks.open(HomeTab.Issues, Page("form", lies = true))
        stacks.openRow(HomeTab.Issues, Page("42", subject = 42))
        assertEquals(listOf("42"), open(HomeTab.Issues))
        assertEquals(listOf("form", "41"), closed)
    }

    @Test fun theRowOfThePageThatIsOpenBringsItToTheFrontAsItIs() {
        val first = Page("41", subject = 41)
        stacks.openRow(HomeTab.Issues, first)
        val key = stacks.page(HomeTab.Issues)?.key
        stacks.open(HomeTab.Issues, Page("changes"))
        assertSame(first, stacks.openRow(HomeTab.Issues, Page("41 again", subject = 41)))
        assertEquals(listOf("41"), open(HomeTab.Issues))
        assertEquals(key, stacks.page(HomeTab.Issues)?.key)
        assertEquals(listOf("changes", "41 again"), closed)
    }

    @Test fun aPageLeftWithWordsInItIsThereAgainWithThem() {
        val page = Page("41", subject = 41).apply { typed = "Half a comment" }
        stacks.openRow(HomeTab.Issues, page)
        val key = stacks.page(HomeTab.Issues)?.key
        stacks.openRow(HomeTab.Issues, Page("42", subject = 42))
        assertTrue(closed.isEmpty())
        assertTrue(page in stacks.all)
        assertTrue(key in stacks.keys)
        assertEquals(0, page.read)
        stacks.openRow(HomeTab.Issues, Page("41 again", subject = 41))
        assertSame(page, stacks.front(HomeTab.Issues)?.page)
        assertEquals("Half a comment", page.typed)
        assertEquals(key, stacks.front(HomeTab.Issues)?.key)
        assertEquals(1, page.read)
        assertEquals(setOf("41 again", "42"), closed.toSet())
        // What it was kept for is sent: it goes as every other.
        page.typed = ""
        stacks.back(HomeTab.Issues)
        assertEquals("41", closed.last())
        assertFalse(page in stacks.all)
    }

    @Test fun wordsOfAPageThatHasNoNameForWhatItShowsAreNotKept() {
        stacks.open(HomeTab.More, Page("rename").apply { typed = "New name" })
        stacks.back(HomeTab.More)
        assertEquals(listOf("rename"), closed)
    }

    @Test fun onlySoManyAreKeptAside() {
        repeat(17) { at ->
            stacks.open(HomeTab.Issues, Page("$at", subject = at).apply { typed = "words" })
            stacks.back(HomeTab.Issues)
        }
        assertEquals(listOf("0"), closed)
        assertEquals(16, stacks.all.size)
    }

    @Test fun aLateAnswerClosesItsOwnPageWhereverThatIs() {
        val task = Page("task")
        stacks.open(HomeTab.Tasks, task)
        assertFalse(stacks.close(HomeTab.Agents, task))
        assertTrue(open(HomeTab.Tasks).isEmpty())
        val under = Page("under")
        stacks.open(HomeTab.Tasks, under)
        stacks.open(HomeTab.Tasks, Page("over"))
        assertFalse(stacks.close(HomeTab.Tasks, under))
        assertEquals(listOf("over"), open(HomeTab.Tasks))
        val last = checkNotNull(stacks.front(HomeTab.Tasks)).page
        assertTrue(stacks.close(HomeTab.Tasks, last))
        assertNull(stacks.front(HomeTab.Tasks))
        // Closed twice it is closed once.
        assertFalse(stacks.close(HomeTab.Tasks, last))
        assertEquals(listOf("task", "under", "over"), closed)
    }

    @Test fun whatIsAboutSomethingThatIsNoMoreGoesFromEveryPlaceWithItsWords() {
        stacks.open(HomeTab.Agents, Page("changes of a"))
        stacks.open(HomeTab.Agents, Page("files of b"))
        stacks.open(HomeTab.Tasks, Page("task of a", subject = "task").apply { typed = "words" })
        stacks.leave(HomeTab.Tasks)
        stacks.open(HomeTab.More, Page("computer a"))
        stacks.drop { it.name.endsWith(" a") }
        assertEquals(listOf("files of b"), open(HomeTab.Agents))
        assertTrue(open(HomeTab.More).isEmpty())
        assertEquals(setOf("changes of a", "task of a", "computer a"), closed.toSet())
        assertEquals(listOf("files of b"), stacks.all.map { it.name })
    }

    @Test fun aPageOutsideTheStacksIsKeptAsideTheSameWay() {
        val changes = Page("changes", subject = "changes").apply { typed = "Commit message" }
        assertSame(changes, stacks.take(changes))
        stacks.putAside(changes)
        // The same page over the work, where the window has lost its third column.
        assertSame(changes, stacks.open(HomeTab.Agents, Page("changes over it", subject = "changes")))
        stacks.back(HomeTab.Agents)
        assertSame(changes, stacks.take(Page("a third", subject = "changes")))
        assertEquals(listOf("changes over it", "a third"), closed)
    }

    @Test fun noKeyIsEverUsedTwice() {
        val page = Page("41", subject = 41)
        stacks.open(HomeTab.Issues, page)
        val first = checkNotNull(stacks.front(HomeTab.Issues)).key
        assertTrue(first > 100)
        stacks.back(HomeTab.Issues)
        stacks.open(HomeTab.Issues, page)
        assertNotEquals(first, stacks.front(HomeTab.Issues)?.key)
        assertEquals(setOf(stacks.front(HomeTab.Issues)?.key), stacks.keys)
    }
}
