package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.BranchBase
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.bridge.Pane
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.bridge.Sidebar
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import java.time.LocalDate
import org.junit.Assert.*
import org.junit.Test

class WorkspaceListTest {
    private fun row(id: String, project: String, root: String, name: String, folder: String = root, branch: String = "main",
        terminals: List<Int> = listOf(id.hashCode() and 0xffff)) = WorkspaceInfo(id, project, root, name, folder, branch, terminals)

    @Test fun lettersComeFromTheFirstTwoWordsOrTheFirstTwoLettersOfOne() {
        assertEquals("Or", letters("orbit"))
        assertEquals("SI", letters("skip-idle frames"))
        assertEquals("İs", letters("~/work/İstanbul"))
        assertEquals("·", letters("--"))
    }

    @Test fun aSearchNeverRecoloursAProject() {
        // "atlas" and "ingest" hash to the same colour: the second takes the next one, also when a search hides the first.
        val all = listOf(row("1", "atlas", "/a", "atlas", terminals = listOf(1)), row("2", "ingest", "/i", "ingest", terminals = listOf(2)),
            row("3", "notes", "/n", "notes", terminals = listOf(3)))
        val colours = hues(all)
        val tabs = (1..3).associateWith { Tab.of(Facts(it, program = "claude", app = "claude-code", title = "Agent $it")) }
        val sidebar = Sidebar((1..3).map { Pane.Terminal(it) })
        val found = listOf(Stock(all, sidebar, tabs), choice = ListChoice(query = "ingest")).filterIsInstance<ProjectRow>().single()
        assertEquals(colours["/i"], found.block.hue)
        // Two projects whose names hash alike still look different.
        assertEquals(all.size, colours.values.toSet().size)
    }

    /** What comes in front as a session closes: never another project's while its own has one. */
    @Test fun whatComesAfterASessionThatClosed() {
        val listing = ProjectListing(listOf(row("main", "orbit", "/orbit", "orbit", terminals = listOf(1, 4)), row("tests", "orbit", "/orbit", "Tests", terminals = listOf(2)),
            row("bench", "orbit", "/orbit", "Bench", folder = "/orbit-bench", branch = "ms/bench", terminals = listOf(5)),
            row("notes", "notes", "/notes", "notes", terminals = listOf(3))))
        val before = Sidebar(listOf(Pane.Terminal(1), Pane.Terminal(3), Pane.Terminal(2), Pane.Split(true, listOf(Pane.Terminal(4), Pane.Terminal(6)), listOf(1, 1)), Pane.Terminal(5)),
            parents = mapOf(6 to 1))
        fun after(front: Int, vararg gone: Int) = listing.comesAfter(front, before, before.ordered.toSet() - front - gone.toSet())
        assertEquals("the next of its folder, over the other project's between them", 2, after(1))
        assertEquals("the one after it, where both are as near", 4, after(2))
        assertEquals("the other pane of its Split", 6, after(4))
        assertEquals("the one that opened it, where its Split is gone with it", 1, after(6, 4))
        assertEquals("the last goes back to the one before", 2, after(4, 6))
        assertEquals("on a branch: the nearest of its strip", 4, after(5))
        assertEquals("the branch's, once nothing is open in its folder", 5, after(1, 2, 4, 6))
        // The project has nothing left: no other one's comes for it.
        assertNull(after(3))
        assertNull(after(1, 2, 4, 5, 6))
    }

    @Test fun aFolderThatWasTypedLeadsToTheRowItBecame() {
        val shop = row("1", "shop", "/home/sam/shop", "shop")
        val inner = row("2", "shop", "/home/sam/work/shop", "shop")
        val work = row("3", "shop", "/home/sam/shop", "Fix it", folder = "/home/sam/moonship/fix-it")
        fun listing(vararg rows: WorkspaceInfo) = ProjectListing(rows.toList())
        // A row that was not there before is it, whatever its folder is called there.
        assertEquals("2", added(listing(shop, inner), setOf("1"), "/Volumes/Sam/Work/shop")?.id)
        // It is a project already: the row whose folder ends as was typed, the shortest of several, and no other.
        val before = setOf("1", "2", "3")
        for (typed in listOf("/home/sam/shop", "~/shop", " ~/shop/ ")) assertEquals(typed, "1", added(listing(inner, work, shop), before, typed)?.id)
        assertEquals("2", added(listing(shop, inner, work), before, "~/work/shop")?.id)
        assertNull(added(listing(shop, inner, work), before, "~/hop"))
        assertNull(added(listing(), before, "~/shop"))
    }

    @Test fun theHomeFolderReadsAsTilde() {
        assertEquals("~/Documents/notes", abbreviate("/Users/sam/Documents/notes"))
        assertEquals("~", abbreviate("/home/sam"))
        assertEquals("/opt/work", abbreviate("/opt/work"))
    }

    @Test fun anExitIsTheCodeAShellWouldSay() {
        assertEquals(76, Facts(1, exitStatus = 76 shl 8).exitCode)
        assertEquals(0, Facts(1, exitStatus = 0).exitCode)
        assertEquals(128 + 9, Facts(1, exitStatus = 9).exitCode)
        assertNull(Facts(1).exitCode)
    }

    @Test fun theDefaultBranchIsTheOneMarkedOrTheOneInTheProjectsFolder() {
        fun base(name: String, detail: String) = BranchBase("0".repeat(64), name, detail, "123456789")
        // Where it is checked out in the project's folder the computer does not mark it: it is the first.
        assertEquals("main", listOf(base("main", "Current branch"), base("dev", "Local branch")).mainOne()?.name)
        assertEquals("origin/main", listOf(base("ms/a", "Current branch"), base("origin/main", "Default branch")).mainOne()?.name)
        assertNull(emptyList<BranchBase>().mainOne())
        // A name is the computer's own branch before it is a remote's of the same name.
        val both = listOf(base("dev", "Remote branch"), base("dev", "Local branch"))
        assertEquals("Local branch", both.named("dev")?.detail)
        assertNull(both.named("main"))
    }

    @Test fun aCommitsAgeIsCountedInDaysFromItsDate() {
        val today = LocalDate.of(2026, 12, 16)
        assertEquals(0L, age("Sam  ·  2026-12-16", today))
        assertEquals(3L, age("Sam  ·  2026-12-13", today))
        assertNull(age("Sam", today))
    }

    @Test fun commitsSinceTheBaseStopAtItsTipOrAreTheUnpushedOnes() {
        val head = listOf("c3", "c2", "c1", "b0", "a9")
        assertEquals(3, sinceBase(head, listOf("main" to "b0", "origin/main" to "b0"), "main", 9, true))
        // The base moved on: its tip is not in this branch's history.
        assertEquals(2, sinceBase(head, listOf("main" to "zz"), "main", 2, false))
        assertEquals(0, sinceBase(head, listOf("main" to "zz"), "main", 2, true))
        assertEquals(0, sinceBase(emptyList(), emptyList(), "main", null, false))
    }
}
