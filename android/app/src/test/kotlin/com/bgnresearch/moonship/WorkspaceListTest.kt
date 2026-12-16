package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.BaseList
import com.bgnresearch.moonship.bridge.BranchBase
import com.bgnresearch.moonship.bridge.Facts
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

    @Test fun projectsStayTogetherInTheComputersOrderWithPinnedRowsFirst() {
        val all = listOf(
            row("1", "orbit", "/o", "orbit", terminals = listOf(1)),
            row("2", "atlas", "/a", "atlas", terminals = listOf(2)),
            row("3", "orbit", "/o", "Flaky test", "/w/flaky", "ms/flaky", listOf(3)),
            row("4", "notes", "/n", "notes", terminals = listOf(4)),
        )
        val order = entries(all, all, setOf(4)).map { it.workspace.id }
        assertEquals(listOf("4", "1", "3", "2"), order)
        val main = entries(all, all, emptySet()).first()
        assertEquals("orbit" to "main", main.name to main.aside)
        val flaky = entries(all, all, emptySet()).first { it.workspace.id == "3" }
        assertEquals("Flaky test" to "orbit", flaky.name to flaky.aside)
    }

    @Test fun aSearchNeverRecoloursAProject() {
        // "atlas" and "ingest" hash to the same colour: the second takes the next one, also when a search hides the first.
        val all = listOf(row("1", "atlas", "/a", "atlas"), row("2", "ingest", "/i", "ingest"), row("3", "notes", "/n", "notes"))
        val colours = entries(all, all, emptySet()).associate { it.workspace.id to it.hue }
        val found = entries(all.drop(1), all, emptySet()).associate { it.workspace.id to it.hue }
        assertEquals(colours["2"], found["2"])
        assertEquals(colours["3"], found["3"])
        // Two projects whose names hash alike still look different.
        assertEquals(all.size, colours.values.toSet().size)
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

    @Test fun aStartedTasksNameIsCutAtAWholeWordThatDoesNotLeadOn() {
        assertEquals("Make the retry test wait", firstLine("Make the retry test wait for the server instead of sleeping"))
        assertEquals("Fix sidebar spacing", firstLine("\n  Fix sidebar spacing\nand more"))
        assertEquals("Task", firstLine("!!! ???"))
        assertEquals("Kırmızı düğmeyi ortadaki kutunun", firstLine("Kırmızı düğmeyi ortadaki kutunun için bir de ve"))
    }

    @Test fun theDefaultBranchIsMarkedOrFoundByItsUsualNames() {
        fun base(name: String, detail: String) = BranchBase("0".repeat(64), name, detail, "123456789")
        assertEquals("origin/main", BaseList(listOf(base("ms/a", "Current branch"), base("origin/main", "Remote branch")), emptyList()).default?.name)
        assertEquals("main", BaseList(listOf(base("ms/a", "Current branch"), base("main", "Default branch")), emptyList()).default?.name)
        val list = BaseList(listOf(base("ms/a", "Current branch"), base("dev", "Local branch")), emptyList())
        assertEquals("ms/a", Place.Here.find(list)?.name)
        assertEquals("dev", Place.From("dev", "Local branch").find(list)?.name)
        assertNull(Place.Folder.find(list))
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
