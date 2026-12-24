package com.bgnresearch.moonship.terminal

import android.os.Build
import android.os.SystemClock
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
    @Suppress("DEPRECATION")
    @Test fun multipleLegacyEventsUseBoundedRepeatsAndDoNotConsumeTheNextChord() = onMain {
        TerminalScreen(22, 7, initial = "\u001b[?1h".encodeToByteArray()).use { screen ->
            val host = Events()
            val view = terminalView(screen, host)
            val ime = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            fun multiple(key: Int, count: Int) = KeyEvent(10, 10, KeyEvent.ACTION_MULTIPLE, key, count)
            assertTrue(ime.setComposingText("ş", 1))
            assertTrue(ime.sendKeyEvent(multiple(KeyEvent.KEYCODE_DEL, 4)))
            assertEquals("\u007f".repeat(3), host.writes.single())
            assertTrue(ime.sendKeyEvent(multiple(KeyEvent.KEYCODE_DPAD_DOWN, 5)))
            assertEquals("\u001bOB".repeat(5), host.writes.last())
            assertTrue(ime.sendKeyEvent(multiple(KeyEvent.KEYCODE_FORWARD_DEL, Int.MAX_VALUE)))
            assertEquals("\u001b[3~".repeat(256), host.writes.last())
            assertTrue(ime.setComposingText("ı", 1))
            view.modifiers = TerminalKey.CTRL
            assertTrue(view.sendKey(TerminalKey.LEFT))
            assertEquals(listOf("ı", screen.key(TerminalKey.LEFT, TerminalKey.CTRL).decodeToString()),
                host.writes.takeLast(2))
            assertEquals(0, view.modifiers)
        }
    }

    @Test fun restartedEditorKeepsMarkedRangeAndCursorWithoutLettingItsPredecessorWrite() = onMain {
        TerminalScreen(20, 8).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val original = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            original.setComposingText("güneş", 1)
            original.setComposingRegion(2, 4)
            original.setSelection(4, 2)
            val info = EditorInfo()
            val next = checkNotNull(view.onCreateInputConnection(info))
            assertEquals(4, info.initialSelStart)
            assertEquals(2, info.initialSelEnd)
            assertEquals("ün", next.getSelectedText(0).toString())
            assertFalse(original.commitText("stale", 1))
            original.closeConnection()
            assertTrue(view.hasComposingText)
            assertTrue(next.commitText("ül", 1))
            assertEquals(listOf("güleş"), events.writes)
        }
    }

    @Test fun anUnclaimedSecondEditorDoesNotSilenceTheOneAndroidIsServing() = onMain {
        TerminalScreen(30, 7).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val active = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            active.getHandler() // InputMethodManager installs this one.
            val unused = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            assertTrue(active.commitText("m", 1))
            assertTrue(active.deleteSurroundingText(1, 0))
            unused.closeConnection()
            assertTrue(active.commitText("o", 1))
            assertEquals(listOf("m", "\u007f", "o"), events.writes)
            assertTrue(active.setComposingText("a", 1))
            val next = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            assertTrue(active.setComposingText("ağ", 1))
            next.getHandler()
            assertFalse(active.commitText("late", 1))
            active.closeConnection()
            assertTrue(view.hasComposingText)
            assertTrue(next.getTextBeforeCursor(4, 0)!!.endsWith("ağ"))
            assertTrue(next.finishComposingText())
            assertEquals("ağ", events.writes.last())
        }
    }

    @Test fun closingTheOldEditorBeforeBindingPreservesOnlyThePendingEdit() = onMain {
        TerminalScreen(30, 7).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val old = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            old.getHandler()
            assertTrue(old.setComposingText("a", 1))
            val next = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            assertTrue(old.setComposingText("Çiçek", 1))
            assertTrue(old.setComposingRegion(2, 4))
            assertTrue(old.setSelection(4, 2))
            old.closeConnection()
            assertTrue(events.writes.isEmpty())
            assertFalse(old.finishComposingText())
            next.getHandler()
            assertEquals("iç", next.getSelectedText(0).toString())
            assertTrue(next.commitText("ör", 1))
            assertEquals(listOf("Çörek"), events.writes)
            next.closeConnection()
            assertFalse(view.hasComposingText)
            assertFalse(next.commitText("stale", 1))
        }
    }

    @Test fun abandoningOrAcceptingAnEditorOfferCannotReviveAFormerTarget() = onMain {
        TerminalScreen(30, 7).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val active = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            active.getHandler()
            val abandoned = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            val next = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            assertFalse(abandoned.commitText("stale", 1))
            assertTrue(next.commitText("chosen", 1))
            assertFalse(active.commitText("old", 1))
            next.getHandler()
            assertTrue(next.setComposingText("draft", 1))
            val offered = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            view.cancelInput()
            offered.getHandler()
            assertFalse(next.finishComposingText())
            assertFalse(offered.commitText("late", 1))
            assertFalse(view.hasComposingText)
            assertEquals(listOf("chosen"), events.writes)
        }
    }

    @Test fun keyStripHoldAndComposedGraphemesRetainTheirMeaningUnderKitty() = onMain {
        TerminalScreen(20, 8, initial = "\u001b[>11u".encodeToByteArray()).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val ime = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            ime.setComposingText("e\u0301", 1)
            val key = TerminalKey.BACKSPACE
            assertTrue(view.sendKey(key))
            assertTrue(events.writes.isEmpty())
            assertFalse(view.hasComposingText)
            assertTrue(view.sendKey(key, action = TerminalKey.REPEAT))
            assertTrue(view.sendKey(key, action = TerminalKey.REPEAT))
            assertTrue(view.sendKey(key, action = TerminalKey.RELEASE))
            assertEquals((0..2).map { screen.key(key, action = it).decodeToString() }, events.writes)
            for (grapheme in listOf("👩‍🔧", "e\u0301", "🇹🇷")) {
                assertTrue(ime.commitText(grapheme, 1))
                assertEquals(grapheme, events.writes.last())
            }
        }
    }

    @Test fun aDeleteHoldCrossesFromPreeditToShellExactlyOncePerRepeat() = onMain {
        for (physical in listOf(true, false)) for (forward in listOf(true, false)) {
            TerminalScreen(32, 6, initial = "\u001b[>11u".encodeToByteArray()).use { screen ->
                val events = Events()
                val view = terminalView(screen, events)
                val ime = checkNotNull(view.onCreateInputConnection(EditorInfo()))
                val code = if (forward) KeyEvent.KEYCODE_FORWARD_DEL else KeyEvent.KEYCODE_DEL
                val key = if (forward) TerminalKey.DELETE else TerminalKey.BACKSPACE
                fun emit(repeat: Int, action: Int = KeyEvent.ACTION_DOWN) {
                    val event = KeyEvent(24L, 30L + repeat, action, code, repeat)
                    val accepted = when {
                        !physical -> ime.sendKeyEvent(event)
                        action == KeyEvent.ACTION_UP -> view.onKeyUp(code, event)
                        else -> view.onKeyDown(code, event)
                    }
                    assertTrue("physical=$physical repeat=$repeat action=$action", accepted)
                }
                assertTrue(ime.setComposingText("a👩‍🔧", if (forward) 0 else 1))
                emit(0)
                assertTrue(view.hasComposingText)
                emit(1)
                assertFalse(view.hasComposingText)
                assertTrue(events.writes.isEmpty())
                emit(2)
                emit(3)
                emit(0, KeyEvent.ACTION_UP)
                val expected = (0..2).map { screen.key(key, action = it).decodeToString() }
                assertTrue(expected.none { it.isEmpty() })
                assertEquals(expected, events.writes)
                assertEquals("\u200b", ime.getTextBeforeCursor(40, 0).toString())
            }
        }
    }

    @Test fun selectedPreeditAndEscapeAreLocalAndArrowsFollowPendingText() = onMain {
        TerminalScreen(32, 6, initial = "\u001b[?1h".encodeToByteArray()).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val ime = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            assertTrue(ime.setComposingText("A👩‍🔧B", 1))
            assertTrue(ime.setSelection(2, 7))
            assertTrue(view.sendKey(TerminalKey.BACKSPACE))
            assertEquals("\u200bA", ime.getTextBeforeCursor(40, 0).toString())
            assertEquals("B", ime.getTextAfterCursor(40, 0).toString())
            assertTrue(view.sendKey(TerminalKey.ESCAPE))
            assertFalse(view.hasComposingText)
            assertTrue(events.writes.isEmpty())
            assertTrue(ime.setComposingText("yaz", 1))
            assertTrue(view.sendKey(TerminalKey.UP))
            assertEquals(listOf("yaz", "\u001bOA"), events.writes)
            assertTrue(ime.finishComposingText())
            assertTrue(ime.setComposingText("ı", 1))
            val left = KeyEvent(100, 101, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_DPAD_LEFT, 0)
            assertTrue(view.onKeyDown(left.keyCode, left))
            assertTrue(view.onKeyUp(left.keyCode, KeyEvent.changeAction(left, KeyEvent.ACTION_UP)))
            assertEquals(listOf("yaz", "\u001bOA", "ı", "\u001bOD"), events.writes)
            assertFalse(view.hasComposingText)
        }
    }

    @Test fun kittyReceivesCompleteSoftwareStrokesIncludingGroupedDeletes() = onMain {
        TerminalScreen(32, 6, initial = "\u001b[>11u".encodeToByteArray()).use { screen ->
            val events = Events()
            val view = terminalView(screen, events)
            val ime = checkNotNull(view.onCreateInputConnection(EditorInfo()))
            fun stroke(code: Int, text: String = "", count: Int = 1): String {
                fun bytes(action: Int) = screen.key(code, text = text, action = action).decodeToString()
                return bytes(0) + bytes(1).repeat(count - 1) + bytes(2)
            }
            assertTrue(ime.commitText("ü", 1))
            assertTrue(ime.deleteSurroundingText(4, 0))
            assertTrue(ime.deleteSurroundingText(0, 1))
            assertTrue(ime.performEditorAction(EditorInfo.IME_ACTION_DONE))
            assertTrue(view.paste("p", enter = true))
            assertEquals(listOf(stroke(TerminalKey.CHAR, "ü"), stroke(TerminalKey.BACKSPACE, count = 4),
                stroke(TerminalKey.DELETE), stroke(TerminalKey.ENTER), "p" + stroke(TerminalKey.ENTER)), events.writes)
        }
    }

    @Test fun synchronousDisconnectDuringCompositionStopsTheFollowingDirection() = onMain {
        TerminalScreen(32, 6).use { first ->
            TerminalScreen(32, 6).use { next ->
                lateinit var view: TerminalView
                val host = object : Events() {
                    override fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean {
                        super.onWrite(bytes, wheel)
                        view.screen = next
                        return true
                    }
                }
                view = terminalView(first, host)
                val ime = checkNotNull(view.onCreateInputConnection(EditorInfo()))
                assertTrue(ime.setComposingText("başla", 1))
                assertFalse(view.sendKey(TerminalKey.DOWN))
                assertEquals(listOf("başla"), host.writes)
                assertFalse(ime.finishComposingText())
            }
        }
    }

    @Test fun whatIsTypedGoesOnAsTheProgramGetsAnotherSize() = onMain {
        TerminalScreen(32, 12).use { tall ->
            TerminalScreen(32, 6).use { low ->
                val events = Events()
                val view = terminalView(tall, events)
                val ime = checkNotNull(view.onCreateInputConnection(EditorInfo()))
                val time = SystemClock.uptimeMillis()
                fun left(action: Int, repeat: Int = 0) = KeyEvent(time, time + repeat, action, KeyEvent.KEYCODE_DPAD_LEFT, repeat)
                assertTrue(view.onKeyDown(KeyEvent.KEYCODE_DPAD_LEFT, left(KeyEvent.ACTION_DOWN)))
                assertTrue(ime.setComposingText("yaz", 1))
                view.resized(low)
                assertSame(low, view.screen)
                assertTrue(view.hasComposingText)
                assertTrue(ime.commitText("yazı", 1))
                // A key that is held goes on, too.
                assertTrue(view.onKeyDown(KeyEvent.KEYCODE_DPAD_LEFT, left(KeyEvent.ACTION_DOWN, 1)))
                assertEquals(listOf("\u001b[D", "yazı", "\u001b[D"), events.writes)
                // Of several words it still writes at the one that it had marked.
                assertTrue(ime.setComposingText("bir iki üç", 1))
                assertTrue(ime.setComposingRegion(5, 8))
                view.resized(tall)
                assertTrue(ime.setComposingText("dört", 1))
                assertTrue(ime.finishComposingText())
                assertEquals("bir dört üç", events.writes.last())
                // Another program's screen still ends it.
                assertTrue(ime.setComposingText("b", 1))
                view.screen = low
                assertFalse(view.hasComposingText)
                assertFalse(ime.commitText("b", 1))
                assertEquals(4, events.writes.size)
            }
        }
    }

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
