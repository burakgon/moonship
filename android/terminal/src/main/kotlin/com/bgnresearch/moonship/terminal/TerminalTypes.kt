package com.bgnresearch.moonship.terminal

import android.graphics.Typeface
import android.view.KeyEvent

/** Engine row IDs are absolute. Screen-relative APIs explicitly take an Int row. */
data class TerminalPosition(val row: Long, val col: Int) : Comparable<TerminalPosition> {
    init { require(row >= 0 && col >= 0) }
    override fun compareTo(other: TerminalPosition): Int =
        if (row == other.row) col.compareTo(other.col) else row.compareTo(other.row)
}

/** Endpoints are inclusive. Shapes match the Moonship wire format. */
data class TerminalSelection(val first: TerminalPosition, val last: TerminalPosition, val shape: Int = CELLS) {
    init { require(shape in CELLS..BLOCK) }
    companion object {
        const val CELLS = 0
        const val ROWS = 1
        const val BLOCK = 2
    }
}

data class TerminalMatch(val first: TerminalPosition, val last: TerminalPosition, val index: Int, val total: Int)
data class TerminalMove(val position: TerminalPosition, val start: Long)
data class TerminalPage(val top: Long, val start: Long, val end: Long, val bytes: ByteArray)
/** The screen that a program would have with so many [rows]. */
class TerminalAbove(val columns: Int, val rows: Int, val bytes: ByteArray)
data class TerminalHistoryPosition(val top: Long, val start: Long, val end: Long)
data class TerminalOutput(val replies: ByteArray, val clipboard: String?)

/** Cell dimensions are physical pixels and colors are 24-bit RGB. */
data class TerminalSize(
    val columns: Int, val rows: Int, val cellWidth: Int, val cellHeight: Int,
    val foreground: Int, val background: Int, val cursor: Int,
)

enum class TerminalHistory(internal val code: Int) {
    /** A single viewport or a passive thumbnail. */ NONE(0),
    /** A small local window with remote scrollback. */ RECENT(1),
    /** The engine owns scrollback, as for raw SSH. */ FULL(2),
}
enum class TerminalCursor { BLOCK, UNDERLINE, BAR }
enum class TerminalDirection { LEFT, RIGHT, UP, DOWN }
enum class TerminalGesture { BEGIN, UPDATE, END, CANCEL }

data class TerminalStyle(
    val theme: TerminalTheme = TerminalTheme.Dark,
    val fontSizeSp: Float = 13f,
    val lineSpacing: Float = 1.18f,
    val cursor: TerminalCursor = TerminalCursor.UNDERLINE,
    val brightBold: Boolean = true,
    val improveContrast: Boolean = true,
    val typeface: Typeface = Typeface.MONOSPACE,
    val blinkCursor: Boolean = false,
    val reduceMotion: Boolean = false,
    val haptics: Boolean = true,
) {
    init {
        require(fontSizeSp.isFinite() && fontSizeSp > 0f)
        require(lineSpacing.isFinite() && lineSpacing > 0f)
    }
}

/** The three mobile palettes share the same first sixteen ANSI colors as iOS. */
data class TerminalTheme(val foreground: Int, val background: Int, val cursor: Int, val palette: List<Int>) {
    fun indexed(index: Int): Int {
        require(index in 0..255)
        if (index < palette.size) return palette[index] and 0xffffff
        if (index < 16) return foreground and 0xffffff
        if (index >= 232) return (8 + 10 * (index - 232)) * 0x010101
        val n = index - 16
        return (cube[n / 36] shl 16) or (cube[(n / 6) % 6] shl 8) or cube[n % 6]
    }

    companion object {
        private val cube = intArrayOf(0, 95, 135, 175, 215, 255)
        val Dark = TerminalTheme(0xe2e6f2, 0x10121a, 0xa5afff, listOf(
            0x222530, 0xff808c, 0x73e3b0, 0xffcd80, 0x86aaff, 0xcba0ff, 0x65dded, 0xd7dbe5,
            0x888da3, 0xff9ea5, 0x96edc5, 0xffdf9b, 0xa3c1ff, 0xdbbdff, 0x97effa, 0xffffff,
        ))
        val Oled = TerminalTheme(0xe7e7ec, 0x000000, 0xc4c9ff, Dark.palette)
        val Light = TerminalTheme(0x1d2030, 0xffffff, 0x4855d0, listOf(
            0x1d1d1f, 0xc72741, 0x147747, 0xa05405, 0x1c53b6, 0x8944ab, 0x0071a4, 0xc7c7cc,
            0x6e6e73, 0xcd2835, 0x158348, 0xad6705, 0x1662c5, 0x9037a6, 0x14718c, 0xf2f2f7,
        ))
    }
}

/** Same codes and bit masks as mobile/Engine. F1..F35 use 21..55. */
object TerminalKey {
    const val CHAR = 0
    const val ESCAPE = 1
    const val ENTER = 2
    const val TAB = 3
    const val BACKSPACE = 4
    const val INSERT = 5
    const val DELETE = 6
    const val LEFT = 7
    const val RIGHT = 8
    const val UP = 9
    const val DOWN = 10
    const val PAGE_UP = 11
    const val PAGE_DOWN = 12
    const val HOME = 13
    const val END = 14

    const val SHIFT = 1
    const val ALT = 2
    const val CTRL = 4
    const val SUPER = 8
    const val PRESS = 0
    const val REPEAT = 1
    const val RELEASE = 2
}

object TerminalMouse {
    const val PRESS = 0
    const val RELEASE = 1
    const val DRAG = 2
    const val WHEEL_UP = 3
    const val WHEEL_DOWN = 4
}

/** All callbacks run on the main thread. A write is consumed immediately or rejected. */
interface TerminalCallbacks {
    fun onSize(size: TerminalSize) {}
    /** A tap was given, a drag has begun or a wheel was turned. The answer can be a [TerminalView.screen] in another size. */
    fun onTouched() {}
    fun onWrite(bytes: ByteArray, wheel: Boolean): Boolean = false
    fun onInputRejected() {}
    fun onActivate() {}
    /** Whether the program takes the taps on its screen itself: none of them comes to [onActivate] then, which opens the keyboard. */
    fun onTakesTaps(takes: Boolean) {}
    /** Whether a tap is the app's alone, as while something is written under the screen: none goes to the program then, and each comes to
     * [onActivate], also from the history. Nor is a keyboard offered for the program meanwhile. */
    fun keepsTaps(): Boolean = false
    fun onLink(url: String) {}
    fun onCopy(text: String) {}
    /** What is marked is for another app. */
    fun onShare(text: String) {}
    /** What is marked is more than the system's clipboard takes. It stays marked. */
    fun onTooLong() {}
    /** All that stands in this [range] of the history, of which this phone has not every row. Complete once, on the main thread. A null
     * result leaves it marked: the app says why. */
    fun onRequestText(range: TerminalSelection, complete: (String?) -> Unit) { complete(null) }
    /** A person pasted [text] from the clipboard, and the app takes it in its own way. False leaves it to the view, which writes it as words
     * of the keyboard's. */
    fun onPaste(text: String): Boolean = false
    /** The program would receive Return for line breaks. Nothing has been written. */
    fun onPasteReview(text: String): Boolean = false
    fun onSelection(selection: TerminalSelection?) {}
    fun onModifiers(modifiers: Int) {}
    fun onHistory(position: TerminalHistoryPosition?) {}
    /** How far over the view's lower edge the text of the program ends, in pixels, where that says that there is more of it below. Null where
     * it does not: the way to its end is [TerminalView.toEndOfText]. */
    fun onTextGoesOn(room: Int?) {}
    /** Complete once, on the main thread. A null result ends the pending movement. */
    fun onRequestHistory(top: Long, complete: (TerminalPage?) -> Unit) { complete(null) }
    /** Whether the program on the screen is Claude Code, whose text goes the further the closer notches of the wheel follow each other. */
    fun showsClaudeCode(): Boolean = false
    /** What that one would show on a screen of so many [rows], at the place where it stands: what is above its own is known to it alone. Complete once, on the main
     * thread, with null where the computer has none. */
    fun onRequestAbove(rows: Int, complete: (TerminalAbove?) -> Unit) { complete(null) }
    /** How long the way to the computer and back takes, in seconds, if that is known. */
    fun latency(): Double? = null
    /** A primary-screen prompt can accept mouse clicks while the transcript stays in scrollback. */
    fun preferHistoryForFingerPan(): Boolean = false
    fun canSwipe(direction: TerminalDirection): Boolean = false
    /** Direction names the destination. END commits, CANCEL restores the original pane. */
    fun onSwipe(direction: TerminalDirection, fraction: Float, phase: TerminalGesture) {}
    /** Focus coordinates are local pixels. Scale is relative to the start of this pinch. */
    fun onPinch(x: Float, y: Float, scale: Float, phase: TerminalGesture) {}
    fun onShortcut(event: KeyEvent): Boolean = false
}
