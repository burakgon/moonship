package com.bgnresearch.moonship.kit

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The order of a page's menu, whatever the order the page says it in, and the way into the rows a row opens. */
class MenuRowsTest {
    private val ran = mutableListOf<String>()
    private fun rows(build: MenuRows.() -> Unit) = MenuRows { key, _ -> "#$key" }.apply(build)
    private fun MenuGroup.does(words: String, danger: Boolean = false) = item(words, danger = danger) { ran += words }
    private fun said(rows: MenuRows) = rows.groups.map { group -> group.rows.map(MenuRow::words) }

    @Test fun theThreeOnTopAndWhatDestroysLastWhereverThePageSaysThem() {
        val menu = rows {
            group { does("Delete…", danger = true); does("Rename…") }
            group { does("Find") }
            trio { does("Changes"); does("Files"); does("Pull Request") }
        }
        assertEquals(listOf(listOf("Changes", "Files", "Pull Request"), listOf("Find"), listOf("Rename…", "Delete…")), said(menu))
        assertTrue(menu.groups.first().beside)
    }

    @Test fun aGroupWithNothingToOfferIsNotDrawn() {
        val menu = rows {
            trio { }
            group { }
            group { does("Find") }
        }
        assertEquals(listOf(listOf("Find")), said(menu))
    }

    @Test fun aRowThatOpensMoreShowsItsRowsWithItsNameOverThem() {
        val menu = rows {
            group {
                more("Model", tag = "model", note = "Opus") {
                    group { does("Opus"); does("Sonnet") }
                    group { more("Effort") { group { does("High") } } }
                }
            }
        }
        val (none, first) = menu.at(emptyList())
        assertNull(none)
        assertEquals(listOf(listOf("Model")), said(first))
        val (model, inside) = menu.at(listOf("model"))
        assertEquals("Model", model?.words)
        assertEquals(listOf(listOf("Opus", "Sonnet"), listOf("Effort")), said(inside))
        val (effort, deeper) = menu.at(listOf("model", "Effort"))
        assertEquals("Effort", effort?.words)
        assertEquals(listOf(listOf("High")), said(deeper))
    }

    @Test fun aRowThatWentWhileItsRowsWereOpenLeavesTheMenuBeforeIt() {
        var there = true
        val build: MenuRows.() -> Unit = {
            group {
                does("Find")
                if (there) more("Actions", tag = "actions") { group { does("Deploy") } }
            }
        }
        assertEquals("Actions", rows(build).at(listOf("actions")).first?.words)
        there = false
        val (opened, page) = rows(build).at(listOf("actions"))
        assertNull(opened)
        assertEquals(listOf(listOf("Find")), said(page))
    }

    @Test fun aRowThatIsOffOpensNothing() {
        val menu = rows { group { more("Model", tag = "model", enabled = false) { group { does("Opus") } } } }
        assertNull(menu.at(listOf("model")).first)
    }
}
