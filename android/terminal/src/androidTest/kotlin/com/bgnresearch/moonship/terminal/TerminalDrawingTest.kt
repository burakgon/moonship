package com.bgnresearch.moonship.terminal

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Typeface
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.ByteArrayOutputStream
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalDrawingTest {
    @Test fun translatedComposeCanvasPreservesHeaderFooterAndAdjacentPanes() = onMain {
        TerminalScreen(24, 5, initial = "preview".encodeToByteArray()).use { screen ->
            val view = terminalView(screen, Events(), preview = true)
            view.fit(220, 113)
            val parent = Bitmap.createBitmap(300, 185, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(parent)
            canvas.translate(29f, 31f)
            fun checkBounds() {
                parent.eraseColor(Color.MAGENTA)
                val save = canvas.saveCount
                view.draw(canvas)
                assertEquals(save, canvas.saveCount)
                assertNotEquals(Color.MAGENTA, parent.getPixel(140, 117))
                for (y in 0 until parent.height) for (x in 0 until parent.width) {
                    if (x !in 29 until 249 || y !in 31 until 144)
                        assertEquals(Color.MAGENTA, parent.getPixel(x, y))
                }
            }
            checkBounds()
            view.previewOnly = false
            view.selectAll()
            checkBounds()
            view.screen = null
            checkBounds()
        }
    }
    @Test fun synchronizedPacketsStayAtomicAcrossIndependentRedrawsAndModeQueries() = onMain {
        TerminalScreen(16, 4).use { screen ->
            val view = terminalView(screen, Events())
            screen.feed("\u001b[?25l\u001b[41m OLD \u001b[0m".encodeToByteArray())
            val initial = view.render().getPixel(1, 1)
            val thumbnail = terminalView(screen, Events(), preview = true)
            screen.feed("\u001b[?2026h\u001b[H\u001b[42m PART".encodeToByteArray())
            assertTrue(screen.synchronizedOutput)
            assertTrue(screen.text.contains("PART"))
            assertFalse(screen.bracketedPaste)
            assertEquals(initial, view.render().getPixel(1, 1))
            assertTrue(view.createAccessibilityNodeInfo().text.toString().contains("OLD"))
            view.selectAll()
            assertNull(view.selectedText)
            assertFalse(view.performAccessibilityAction(android.R.id.selectAll, null))
            thumbnail.release()
            assertEquals(initial, view.render().getPixel(1, 1))
            screen.feed("\u001b[?2004h\u001b[H\u001b[44m FINAL \u001b[0m".encodeToByteArray())
            assertTrue(screen.bracketedPaste)
            assertEquals(initial, view.render().getPixel(1, 1))
            screen.feed("\u001b[?2026l".encodeToByteArray())
            assertFalse(screen.synchronizedOutput)
            assertNotEquals(initial, view.render().getPixel(1, 1))
            assertTrue(view.createAccessibilityNodeInfo().text.toString().contains("FINAL"))
            assertTrue(view.performAccessibilityAction(android.R.id.selectAll, null))
            assertTrue(requireNotNull(view.selectedText).contains("FINAL"))
            view.clearSelection()
            screen.feed("\u001b[?2026h\u001b[HPAUSED".encodeToByteArray())
            screen.reset()
            assertFalse(view.createAccessibilityNodeInfo().text.toString().contains("FINAL"))
        }
    }
    @Test fun colorsInverseVideoAndHiddenRunsUseTheEngineGrid() = onMain {
        TerminalScreen(8, 4).use { s ->
            val view = terminalView(s, Events())
            view.style = view.style.copy(improveContrast = false)
            s.feed(("\u001b[?25l\u001b[48;2;17;34;51m  \u001b[0m\u001b[48;5;196m  " +
                "\u001b[0;7m  \u001b[0m\r\n\u001b[8mhidden").encodeToByteArray())
            val g = requireNotNull(view.projection)
            val bitmap = view.render()
            fun color(col: Int, row: Int) = bitmap.getPixel(col * g.cellWidth + 1, row * g.cellHeight + 1) and 0xffffff
            assertEquals(0x112233, color(0, 0))
            assertEquals(0xff0000, color(2, 0))
            assertEquals(TerminalTheme.Dark.foreground, color(4, 0))
            assertEquals(TerminalTheme.Dark.background, color(7, 3))
            for (y in g.cellHeight until 2 * g.cellHeight) for (x in 0 until 7 * g.cellWidth)
                assertEquals(TerminalTheme.Dark.background, bitmap.getPixel(x, y) and 0xffffff)
            s.feed("\u001b[?5h".encodeToByteArray())
            val reverse = view.render()
            assertEquals(TerminalTheme.Dark.foreground, reverse.getPixel(897, 599) and 0xffffff)
        }
    }

    @Test fun boxMasksHaveNoSeamAndStylesProjectAcrossWindowChanges() = onMain {
        TerminalScreen(20, 8).use { s ->
            val events = Events()
            val view = terminalView(s, events)
            s.feed("\u001b[?25l\u001b[38;2;22;222;111m██████\u001b[0m".encodeToByteArray())
            val g = requireNotNull(view.projection)
            val bitmap = view.render()
            for (x in 0 until g.cellWidth * 6) {
                assertEquals(0x16de6f, bitmap.getPixel(x, g.cellHeight / 2) and 0xffffff)
            }
            view.style = TerminalStyle(theme = TerminalTheme.Oled, fontSizeSp = 18f, typeface = Typeface.MONOSPACE)
            assertEquals(0, view.terminalSize?.background)
            assertEquals(Color.BLACK, view.render().getPixel(899, 599))
            view.setPadding(7, 9, 11, 13)
            view.fit(271, 171)
            assertTrue(requireNotNull(view.projection).scale < 1f)
            view.style = view.style.copy(theme = TerminalTheme.Light)
            assertEquals(Color.WHITE, view.render().getPixel(0, 0))
            view.fit(1760, 1100)
            assertEquals(1f, requireNotNull(view.projection).scale, 0f)
            assertEquals(20, s.columns)
            assertEquals(8, s.rows)
            assertEquals(TerminalTheme.Light.cursor, events.sizes.last().cursor)
        }
    }

    @Test fun caretSearchAndSelectionChangeOnlyTheirCells() = onMain {
        TerminalScreen(12, 3, first = 401).use { s ->
            val view = terminalView(s, Events())
            val g = requireNotNull(view.projection)
            val cw = g.cellWidth
            val ch = g.cellHeight
            val base = 0xff000000.toInt() or TerminalTheme.Dark.background
            s.feed("\u001b[2;4H\u001b[6 q".encodeToByteArray())
            val bar = view.render()
            assertNotEquals(base, bar.getPixel(3 * cw, ch + 5))
            assertEquals(base, bar.getPixel(4 * cw - 1, ch + 5))
            s.feed("\u001b[?25l".encodeToByteArray())
            view.match = TerminalMatch(TerminalPosition(401, 2), TerminalPosition(401, 4), 1, 1)
            view.selection = TerminalSelection(TerminalPosition(402, 5), TerminalPosition(403, 6), 2)
            val highlights = view.render()
            assertNotEquals(base, highlights.getPixel(3 * cw + 1, 5))
            assertNotEquals(base, highlights.getPixel(6 * cw + 1, ch + 4))
            assertEquals(base, highlights.getPixel(9 * cw + 1, ch + 4))
            view.clearSelection()
            view.match = null
            assertEquals(base, view.render().getPixel(3 * cw + 1, 5))
        }
    }

    @Test fun kittyRgbRgbaAndPngAreSizedAndBounded() = onMain {
        TerminalScreen(10, 4).use { screen ->
            val view = terminalView(screen, Events())
            screen.feed("\u001b[?25l\u001b_Ga=T,i=1,f=24,s=1,v=1,c=2,r=1,q=2;/wAA\u001b\\".encodeToByteArray())
            assertEquals(1, screen.frame.imageCount)
            val bitmap = view.render()
            assertEquals(Color.RED, bitmap.getPixel(view.painter.cellWidth, view.painter.cellHeight / 2))
            val green = requireNotNull(TerminalImages.decode(byteArrayOf(0, -1, 0, -1), 1, 1, 1))
            assertEquals(Color.GREEN, green.getPixel(0, 0))
            val bytes = ByteArrayOutputStream().also { green.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
            assertEquals(Color.GREEN, requireNotNull(TerminalImages.decode(bytes, 1, 1, 2)).getPixel(0, 0))
            assertNull(TerminalImages.decode(bytes, 2, 1, 2))
            assertNull(TerminalImages.decode(byteArrayOf(1, 2), 1, 1, 0))
            assertNull(TerminalImages.decode(byteArrayOf(), 10000, 10000, 1))
        }
    }

    /** The marks of Claude Code: the phone's own fonts have an orange button for some of them, and none for others. */
    @Test fun aPlayersSignsAreTextInTheirColor() = onMain {
        TerminalScreen(20, 3).use { s ->
            val view = terminalView(s, Events())
            s.feed("\u001b[?25l\u001b[38;2;0;255;0m⏴⏵⏶⏷⏸⏹⏺\r\n\u001b[38;2;255;0;0m⏺\ufe0f".encodeToByteArray())
            val painter = view.painter
            view.fit(painter.cellWidth * s.columns, painter.cellHeight * s.rows)
            val bitmap = view.render()
            fun cell(column: Int) = buildList {
                for (y in 0 until painter.cellHeight) for (x in 0 until painter.cellWidth)
                    add(bitmap.getPixel(column * painter.cellWidth + x, y))
            }
            val ground = bitmap.getPixel(bitmap.width - 1, 0)
            val seen = (0..6).map { column ->
                val cell = cell(column)
                val full = cell.count { it == Color.GREEN }
                assertTrue("sign $column has its color, $full of ${cell.size}", full > cell.size / 12)
                assertTrue("sign $column has no other", cell.all { Color.red(it) <= Color.red(ground) && Color.blue(it) <= Color.blue(ground) })
                cell
            }
            assertEquals("each is another", 7, seen.toSet().size)
            // The one that asks for a picture has it.
            var pictured = false
            for (y in painter.cellHeight until 2 * painter.cellHeight) for (x in 0 until 2 * painter.cellWidth)
                if (Color.green(bitmap.getPixel(x, y)) > 100) pictured = true
            assertTrue("a picture where one is asked for", pictured)
        }
    }

    @Test fun wideGraphemesDecorationsAndCellMasksComposeAtRealDensity() = onMain {
        TerminalScreen(48, 15).use { s ->
            val view = terminalView(s, Events())
            s.feed(terminalSpecimen().encodeToByteArray())
            view.fit(view.painter.cellWidth * s.columns, view.painter.cellHeight * s.rows)
            for ((name, theme) in listOf("dark" to TerminalTheme.Dark, "light" to TerminalTheme.Light)) {
                view.style = view.style.copy(theme = theme)
                val bitmap = view.render()
                val background = theme.background or 0xff000000.toInt()
                for (row in 0 until 13) {
                    var ink = 0
                    for (y in row * view.painter.cellHeight until (row + 1) * view.painter.cellHeight) {
                        for (x in 0 until bitmap.width) if (bitmap.getPixel(x, y) != background) ink++
                    }
                    assertTrue("unexpected blank row $row", ink > 12)
                }
                if (InstrumentationRegistry.getArguments().getString("capture") == "true") {
                    view.context.cacheDir.resolve("terminal-$name.png").outputStream().use {
                        bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)
                    }
                }
            }
        }
    }
}

internal fun terminalSpecimen() = listOf(
    "\u001b[1;36m╭──────────────────────────────────────────────╮\u001b[0m",
    "\u001b[36m│\u001b[0m  \u001b[1mMoonship\u001b[0m  \u001b[2m~/Developer/android\u001b[0m               \u001b[36m│\u001b[0m",
    "\u001b[36m╰──────────────────────────────────────────────╯\u001b[0m",
    " \u001b[32m❯\u001b[0m \u001b[1mgit\u001b[0m status --short",
    "   \u001b[33mM\u001b[0m terminal/TerminalView.kt",
    "   \u001b[32mA\u001b[0m terminal/GridPainter.kt",
    " \u001b[32m❯\u001b[0m printf '%s\\n' \u001b[33m\"Merhaba, dünya!\"\u001b[0m",
    "   İstanbul • 東京 • e\u0301 • 👩‍🔧 • 🌙 • 🇹🇷",
    "   \u001b[3mItalic\u001b[0m  \u001b[9mstrike\u001b[0m  \u001b[4:3;58;2;200;100;60mcurly\u001b[0m  \u001b[4:2mdouble\u001b[0m",
    "   \u001b[31m██\u001b[32m██\u001b[33m██\u001b[34m██\u001b[35m██\u001b[36m██\u001b[37m██\u001b[0m   \u001b[38;5;99m▁▂▃▄▅▆▇█\u001b[0m",
    "   \u001b[38;2;105;155;222mhttps://example.org/terminal\u001b[0m",
    " \u001b[32m✓\u001b[0m Done in \u001b[1m1.4s\u001b[0m",
    " \u001b[32m❯\u001b[0m ",
).joinToString("\r\n")
