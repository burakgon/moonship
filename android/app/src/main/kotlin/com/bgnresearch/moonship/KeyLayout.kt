package com.bgnresearch.moonship

import com.bgnresearch.moonship.terminal.TerminalKey

internal enum class KeyFamily { Essentials, Navigation, Control, Characters, Functions, Tools }
internal enum class KeyTool { Paste, Search, Top, PreviousPrompt, NextPrompt, Settings, ProjectFile }

/** Keys are chosen only from these definitions. Stored IDs and terminal
 * labels never supply text or escape sequences to a live session. */
internal class BarKey private constructor(
    val id: String,
    val family: KeyFamily,
    val code: Int = TerminalKey.CHAR,
    val text: String = "",
    val modifier: Int = 0,
    val tool: KeyTool? = null,
) {
    /** Held, a key that moves or deletes goes on. Esc, Tab, Return and the like are pressed once however long the finger stays: a second
     * Esc is another command to an agent. */
    val repeats get() = code == TerminalKey.BACKSPACE || code in TerminalKey.DELETE..TerminalKey.PAGE_DOWN
    val switch get() = modifier != 0 && text.isEmpty() && code == TerminalKey.CHAR

    companion object {
        val all: List<BarKey> = buildList {
            fun key(code: Int, family: KeyFamily) { add(BarKey("key-$code", family, code = code)) }
            key(TerminalKey.ESCAPE, KeyFamily.Essentials)
            key(TerminalKey.TAB, KeyFamily.Essentials)
            // ⇧tab (0.31): Claude Code changes its mode with it.
            add(BarKey("key-backtab", KeyFamily.Essentials, code = TerminalKey.TAB, modifier = TerminalKey.SHIFT))
            for (bit in listOf(TerminalKey.CTRL, TerminalKey.ALT, TerminalKey.SHIFT, TerminalKey.SUPER)) {
                add(BarKey("mod-$bit", KeyFamily.Essentials, modifier = bit))
            }
            for (code in listOf(7, 8, 9, 10, 13, 14, 11, 12, 5, 6, 4, 2)) key(code, KeyFamily.Navigation)
            for (letter in 'A'..'Z') {
                add(BarKey("ctrl-$letter", KeyFamily.Control, text = letter.lowercase(), modifier = TerminalKey.CTRL))
            }
            for (c in "/-|~:_$`\\&*!={}()[]<>'\"?@+#%.^,; ") {
                add(BarKey("char-${c.code}", KeyFamily.Characters, text = c.toString()))
            }
            for (code in 21..55) key(code, KeyFamily.Functions)
            for (tool in KeyTool.entries) add(BarKey("tool-${tool.name}", KeyFamily.Tools, tool = tool))
        }
        private val index = all.associateBy(BarKey::id)
        fun find(id: String) = index[id]
    }
}

internal data class KeyLayout(
    val left: List<String> = primary,
    val right: List<String> = secondary,
    val delay: Int = 330,
    val horizontal: Int = 70,
    val vertical: Int = 70,
    val symbols: Boolean = false,
) {
    fun interval(code: Int) = when (code) {
        TerminalKey.LEFT, TerminalKey.RIGHT -> horizontal
        TerminalKey.UP, TerminalKey.DOWN -> vertical
        else -> 50
    }.toLong()

    fun side(first: Boolean) = if (first) left else right
    fun visible(first: Boolean) = side(first).mapNotNull(BarKey::find)
    fun canToggle(id: String) = BarKey.find(id) != null && left.singleOrNull() != id && right.singleOrNull() != id
    fun toggle(first: Boolean, id: String): KeyLayout {
        if (!canToggle(id)) return this
        fun updated(ids: List<String>, here: Boolean) = when {
            id in ids -> ids - id
            here -> ids + id
            else -> ids
        }
        return copy(left = updated(left, first), right = updated(right, !first))
    }

    fun move(first: Boolean, id: String, to: Int): KeyLayout {
        val ids = side(first)
        val from = ids.indexOf(id)
        if (from == to || from < 0 || to !in ids.indices) return this
        val next = ids.toMutableList().apply { add(to, removeAt(from)) }
        return if (first) copy(left = next) else copy(right = next)
    }

    fun restore() = copy(left = primary, right = secondary)

    /** Append or move across the hinge. Changing a timer must not pan the bar. */
    fun revealAfter(previous: KeyLayout): String? {
        if (left == previous.left && right == previous.right) return null
        for (first in listOf(true, false)) {
            val items = side(first)
            val before = previous.side(first)
            if (items.size == before.size + 1 && items.dropLast(1) == before) return items.last()
        }
        return if (left == primary && right == secondary) primary.first() else null
    }

    fun safe(): KeyLayout {
        val used = mutableSetOf<String>()
        fun check(ids: List<String>) = ids.filter { BarKey.find(it) != null && used.add(it) }
        val lhs = check(left)
        val rhs = check(right)
        val fallback = lhs.isEmpty() || rhs.isEmpty()
        // The old default row, saved with the bar's other settings, was nobody's arrangement: the arrows leave it.
        val untouched = (lhs == before || lhs == before030) && (rhs == secondary || rhs == secondary030)
        return copy(
            left = if (fallback || untouched) primary else lhs,
            right = if (fallback || untouched) secondary else rhs,
            // Repeat speeds and symbols left in 0.17: saved values give way to the defaults.
            delay = 330, horizontal = 70, vertical = 70, symbols = false,
        )
    }

    /** What is saved keeps its seven parts, though the last, a keyboard that comes only by hand, is no longer a choice. */
    fun encode() = listOf(left.joinToString(","), right.joinToString(","), delay, horizontal, vertical,
        symbols, false).joinToString(":")

    companion object {
        // esc, tab, ⇧tab, ctrl and ^C come first, so that they are in sight; the keyboard has its own Return. The arrows have a key of
        // their own beside the row, always in sight (DirectionKey); the rest follows in the same line, a scroll away.
        private val primary = listOf("key-1", "key-3", "key-backtab", "mod-4", "ctrl-C")
        /** The row of 0.30, kept by nobody's choice: it becomes the new one, and what it had comes after that. */
        private val before030 = listOf("key-1", "key-3", "mod-4", "key-2", "key-4", "mod-2", "mod-1", "key-13", "key-14")
        /** The row before the direction key: kept by nobody's choice, so it becomes the new one. */
        private val before = listOf(
            "key-1", "key-3", "mod-4", "key-9", "key-10", "key-7", "key-8",
            "key-2", "key-4", "mod-2", "mod-1", "key-13", "key-14",
        )
        private val secondary = listOf("key-2", "key-4", "mod-2", "mod-1", "key-13", "key-14", "ctrl-D", "ctrl-Z", "ctrl-L") +
            "/-|~:_$`\\&*!={}".map { "char-${it.code}" }

        private val secondary030 = listOf("ctrl-C", "ctrl-D", "ctrl-Z", "ctrl-L") + "/-|~:_$`\\&*!={}".map { "char-${it.code}" }

        fun decode(encoded: String?): KeyLayout {
            val items = encoded?.takeIf { it.length <= 4096 }?.split(':', limit = 8)
            if (items?.size != 7) return KeyLayout()
            return KeyLayout(
                items[0].split(','), items[1].split(','),
                items[2].toIntOrNull() ?: 330,
                items[3].toIntOrNull() ?: 70,
                items[4].toIntOrNull() ?: 70,
                items[5] == "true",
            ).safe()
        }
    }
}

/** A second tap on the same selected modifier locks it. A single tap
 * on a locked key always turns it off. Input epochs reset the sequence. */
internal class ModifierLatch {
    private var last = 0
    private var stamp = 0L

    fun toggle(mask: Int, active: Int, locked: Int, now: Long): Pair<Int, Int> {
        if (mask == last && now - stamp in 0L..309L && active and mask != 0 && locked and mask == 0) {
            last = 0
            return active to (locked or mask)
        }
        last = mask
        stamp = now
        return (active xor mask) to (locked and mask.inv())
    }
}
