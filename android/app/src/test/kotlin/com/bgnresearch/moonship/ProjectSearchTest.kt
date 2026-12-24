package com.bgnresearch.moonship

import kotlinx.coroutines.*
import org.junit.Assert.*
import org.junit.Test

class ProjectSearchTest {
    @Test fun firstNameThenFoldersAndRecentFilesInThisExactCheckout() = runBlocking {
        val names = listOf("README", "a/test.rs", "b/test.rs", "src/test.rs/demo", "src/tést/ok", "src/İçerik.swift", "test.rs")
        val index = ProjectNames.prepare(names)
        val history = DocumentRecents()
        history.add("ours", "b/test.rs")
        history.add("other", "a/test.rs")
        history.add("ours", "gone")
        history.add("ours", "b/test.rs")
        val recent = history.recent { key, path -> path.takeIf { key == "ours" && it in names } }
        assertEquals(listOf("b/test.rs"), recent)
        suspend fun expect(query: String, vararg order: Int) {
            val result = index.search(query, recent)
            assertEquals(order.map(names::get), result.paths)
            assertEquals(query, result.query)
        }
        expect("", 2, 0, 1, 3, 4, 5, 6)
        expect("test.rs:87", 6, 2, 1, 3)
        expect("icerik", 5)
        expect("rdm", 0, 3)
        expect("b/tsrs", 2)
        expect("./src/io")
        assertEquals(87, index.search("test.rs:87", recent).line)
        history.clear()
        assertTrue(history.recent { _, path -> path }.isEmpty())
    }

    @Test fun keepsOriginalBytesEvenWhenTheSearchStringsAreIdentical() = runBlocking {
        val names = listOf("a/İçerik.md", "b/ıcErİk.md", "c/icerik.md", "d/e\u0301", "d/é", "z/🧑‍💻.swift")
        val index = ProjectNames.prepare(names)
        assertEquals(names.take(3), index.search("icerik:3", emptyList()).paths)
        assertEquals(names.subList(3, 5), index.search("é", emptyList()).paths.take(2))
        assertEquals(listOf(names.last()), index.search("🧑‍💻", emptyList()).paths)
    }

    @Test fun lineSpecifierIsOptionalPositiveAndBounded() {
        assertEquals("name:part", FileQuery.parse(" name:part:53 ").name)
        assertEquals(53, FileQuery.parse(" name:part:53 ").line)
        assertEquals("", FileQuery.parse(":99").name)
        assertEquals(99, FileQuery.parse(":99").line)
        for (literal in listOf("abc:0", "a:+1", "a:x", "a:1b", "a:9999999999999999999999", "a:")) {
            assertEquals(literal, FileQuery.parse(literal).name)
            assertNull(FileQuery.parse(literal).line)
        }
    }

    @Test fun largestCatalogMaintainsFullIndicesAndCanAbandonQueries() = runBlocking {
        val names = List(100_000) { "project/slot/$it.kt" }
        val index = ProjectNames.prepare(names)
        val result = index.search("99999:12", emptyList())
        assertEquals(listOf(names.last()), result.paths)
        val full = index.search("kt", listOf(names.last()))
        assertEquals(names.size, full.paths.size)
        assertEquals(names.last(), full.paths.first())
        var finished = false
        val parent = Job()
        parent.cancel()
        val failure = runCatching {
            withContext(parent) { index.search("9", emptyList()); finished = true }
        }.exceptionOrNull()
        assertTrue(failure is CancellationException)
        assertFalse(finished)
    }
}
