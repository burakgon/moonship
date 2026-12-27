package com.bgnresearch.moonship.bridge

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A new project's folder is spelled, and a pasted address is read, as `docs/cases/folders.txt` and `docs/cases/addresses.txt` say: the same tables the computers
 * and the iPhone read. */
class NewProjectCasesTest {
    private fun rows(name: String) = File("../../docs/cases/$name").readText().lines().filter { it.isNotEmpty() && !it.startsWith('#') }.map { it.split('\t') }

    @Test fun aFolderIsSpelledAsTheCasesSay() {
        val rows = rows("folders.txt")
        assertTrue("the table has its names", rows.size > 20)
        for (row in rows) {
            assertEquals("name", row[0])
            assertEquals(row[1], row[2], FolderName.of(row[1]) ?: "-")
        }
        assertNull(FolderName.of(""))
        // Never cut inside a character that takes two places.
        assertEquals("𐐨".repeat(64), FolderName.of("𐐨".repeat(70)))
    }

    @Test fun anAddressNamesTheRepositoryTheCasesSay() {
        val seen = HashMap<String, Int>()
        for (row in rows("addresses.txt")) {
            seen.merge(row[0], 1, Int::plus)
            when (row[0]) {
                "address", "short" -> {
                    val place = RepositoryPlace(row[2], row[3], row[4], row[5].takeIf { it != "-" }, row[6].takeIf { it != "-" }?.toInt())
                    assertEquals(row[1], place, RepositoryPlace.sought(row[1]))
                    assertEquals(row[1], if (row[0] == "address") place else null, RepositoryPlace.pasted(row[1]))
                    assertEquals(place.copy(branch = null, pull = null), RepositoryPlace.of(place.origin))
                }
                "not" -> assertNull(row[1], RepositoryPlace.sought(row[1]))
                "same", "other" -> {
                    val (one, two) = row.drop(1).map { assertNotNull(it, RepositoryPlace.pasted(it)); RepositoryPlace.pasted(it)!!.origin }
                    assertEquals("$one $two", row[0] == "same", RepositoryPlace.same(one, two))
                }
                else -> throw AssertionError(row.toString())
            }
        }
        for ((kind, least) in listOf("address" to 15, "short" to 1, "not" to 8, "same" to 1, "other" to 2)) assertTrue(kind, seen.getValue(kind) > least)
    }

    @Test fun aRemoteOfAnyShapeIsToldByItsServerAndAFolderIsNone() {
        assertEquals("git.example.com/team/app", RepositoryPlace.pasted("https://git.example.com:8443/team/app.git")?.origin)
        assertEquals("bitbucket.org/team/app", RepositoryPlace.pasted("git@ssh.bitbucket.org:team/app.git")?.origin)
        assertEquals(12, RepositoryPlace.pasted("https://git.example.com/acme/orbit/pull/12")?.pull)
        assertEquals("gitlab.com/group/sub/app", RepositoryPlace.of("gitlab.com/group/sub/app")?.shown)
        assertEquals("ada/orbit", RepositoryPlace.of("github.com/ada/orbit")?.shown)
        for (none in listOf("", " ", "/srv/git/orbit.git", "file:///srv/git/orbit.git", "../orbit", "git@host.example:orbit.git", "https://github.com/a/..", "https://", "github.com/a"))
            assertNull(none, RepositoryPlace.pasted(none))
        assertNull(RepositoryPlace.of("orbit"))
        assertTrue(!RepositoryPlace.same("", ""))
    }
}
