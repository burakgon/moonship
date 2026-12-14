package com.bgnresearch.moonship.terminal

import android.os.Build
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalImeTest {
    @Test fun insertionMarkerUsesScaledPaddedCellsAndContainsOnlyPreedit() = onMain {
        TerminalScreen(47, 13).use { screen ->
            val view = terminalView(screen, Events())
            view.setPadding(11, 17, 3, 5)
            view.fit(213, 121)
            screen.feed("old output\u001b[3;8H".encodeToByteArray())
            val g = requireNotNull(view.projection)
            val ime = requireNotNull(view.onCreateInputConnection(EditorInfo()))
            val anchor = view.imeAnchor(1, 1, 1, "")
            val coords = floatArrayOf(anchor.insertionMarkerHorizontal, anchor.insertionMarkerTop,
                anchor.insertionMarkerHorizontal, anchor.insertionMarkerBottom)
            anchor.matrix.mapPoints(coords)
            assertEquals(11f + 7 * g.colWidth, coords[0], 0.01f)
            assertEquals(17f + 2 * g.rowHeight, coords[1], 0.01f)
            assertEquals(17f + 3 * g.rowHeight, coords[3], 0.01f)
            assertNull(anchor.composingText)
            assertTrue(ime.setComposingText("yeni", 1))
            val marked = view.imeAnchor(5, 5, 1, "yeni")
            assertTrue(marked.insertionMarkerHorizontal > anchor.insertionMarkerHorizontal)
            assertEquals("yeni", marked.composingText.toString())
            assertEquals(1, marked.composingTextStart)
            view.awaitingScreen = true
            assertTrue(view.imeAnchor(1, 1, 1, "").insertionMarkerHorizontal.isNaN())
        }
    }

    @Test fun deletingAroundASelectionPreservesTheMiddleAndComposedCluster() = onMain {
        TerminalScreen(22, 7).use { screen ->
            val host = Events()
            val view = terminalView(screen, host)
            val ime = requireNotNull(view.onCreateInputConnection(EditorInfo()))
            ime.setComposingText("x👩‍🔧y", 1)
            ime.setSelection(2, 7)
            assertTrue(ime.deleteSurroundingTextInCodePoints(1, 1))
            assertEquals("👩‍🔧", ime.getSelectedText(0).toString())
            ime.setSelection(2, 2)
            assertTrue(ime.deleteSurroundingText(0, 0))
            assertTrue(ime.finishComposingText())
            assertEquals(listOf("👩‍🔧"), host.writes)
        }
    }

    @Test fun editsReplaceOnlyTheMarkedRegionOfLocalPreedit() = onMain {
        TerminalScreen(28, 7).use { screen ->
            val host = Events()
            val view = terminalView(screen, host)
            val ime = requireNotNull(view.onCreateInputConnection(EditorInfo()))
            assertTrue(ime.setComposingText("deneme", 1))
            assertTrue(ime.setComposingRegion(3, 5))
            assertTrue(ime.setComposingText("NE", 0))
            assertEquals("\u200bde", ime.getTextBeforeCursor(20, 0).toString())
            assertEquals("NEme", ime.getTextAfterCursor(20, 0).toString())
            assertTrue(ime.setComposingRegion(5, 3))
            assertTrue(ime.commitText("ği", 1))
            assertEquals(listOf("değime"), host.writes)
            assertEquals("\u200b", ime.getTextBeforeCursor(100, 0).toString())
            assertTrue(ime.finishComposingText())
            assertEquals(1, host.writes.size)
        }
    }

    @Test fun deletingAClusterInTheMiddleKeepsAnAccurateCursorAndNeverSplitsASurrogate() = onMain {
        TerminalScreen(22, 7).use { screen ->
            val host = Events()
            val view = terminalView(screen, host)
            val ime = requireNotNull(view.onCreateInputConnection(EditorInfo()))
            val prefix = "a👩‍🔧"
            assertTrue(ime.setComposingText(prefix + "z", 1))
            assertTrue(ime.setSelection(1 + prefix.length, 1 + prefix.length))
            assertTrue(ime.deleteSurroundingText(1, 0))
            assertEquals("\u200ba", ime.getTextBeforeCursor(40, 0).toString())
            assertEquals("z", ime.getTextAfterCursor(40, 0).toString())
            assertTrue(ime.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_FORWARD_DEL)))
            assertTrue(host.writes.isEmpty())
            assertTrue(ime.finishComposingText())
            assertEquals(listOf("a"), host.writes)
        }
    }

    @Test fun cursorUpdatesRetireTogetherWithTheConnection() = onMain {
        TerminalScreen(22, 7).use { screen ->
            val view = terminalView(screen, Events())
            val ime = requireNotNull(view.onCreateInputConnection(EditorInfo()))
            val mode = InputConnection.CURSOR_UPDATE_IMMEDIATE or InputConnection.CURSOR_UPDATE_MONITOR
            assertTrue(ime.requestCursorUpdates(mode))
            assertFalse(ime.requestCursorUpdates(Int.MIN_VALUE))
            if (Build.VERSION.SDK_INT >= 33) {
                assertTrue(ime.requestCursorUpdates(mode, InputConnection.CURSOR_UPDATE_FILTER_INSERTION_MARKER))
            }
            assertTrue(ime.requestCursorUpdates(0))
            view.cancelInput()
            assertFalse(ime.requestCursorUpdates(mode))
        }
    }

    @SdkSuppress(minSdkVersion = 34)
    @Test fun modernReplacementAndAttributeOverloadsUseTheSamePreedit() = onMain {
        if (Build.VERSION.SDK_INT >= 34) {
            TerminalScreen(22, 7).use { screen ->
                val host = Events()
                val view = terminalView(screen, host)
                val ime = requireNotNull(view.onCreateInputConnection(EditorInfo()))
                assertTrue(ime.setComposingText("çabuk", 1, null))
                assertTrue(ime.replaceText(3, 5, "lı", 1, null))
                assertEquals(listOf("çalık"), host.writes)
                assertTrue(ime.commitText("ş", 1, null))
                assertEquals("ş", host.writes.last())
                assertTrue(ime.replaceText(0, 1, "", 1, null))
                assertEquals("\u007f", host.writes.last())
            }
        }
    }

    @Test fun compositionIndicatorClearsAfterCommitOrExplicitCancellation() = onMain {
        TerminalScreen(32, 8).use { screen ->
            val host = Events()
            val view = terminalView(screen, host)
            val ime = requireNotNull(view.onCreateInputConnection(EditorInfo()))
            assertFalse(view.hasComposingText)
            assertTrue(ime.setComposingText("ağ", 1))
            assertTrue(view.hasComposingText)
            assertTrue(host.writes.isEmpty())
            assertTrue(ime.commitText("ağaç", 1))
            assertFalse(view.hasComposingText)
            assertTrue(ime.setComposingText("👩‍🔧", 1))
            assertTrue(view.hasComposingText)
            view.cancelInput()
            assertFalse(view.hasComposingText)
            assertEquals(listOf("ağaç"), host.writes)
        }
    }
}
