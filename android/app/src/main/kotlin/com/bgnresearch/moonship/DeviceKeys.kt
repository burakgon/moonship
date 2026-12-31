package com.bgnresearch.moonship

import android.text.Editable
import android.text.InputType
import android.text.Selection
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import kotlin.math.max
import kotlin.math.min

/** The keys of a keyboard that type nothing, or that a device has to be pressed itself to do what they do there; by their numbers in USB HID, which both systems go
 * by. */
internal object DeviceKey {
    const val RETURN = 40
    const val ESCAPE = 41
    const val DELETE = 42
    const val TAB = 43
    const val RIGHT = 79
    const val LEFT = 80
    const val DOWN = 81
    const val UP = 82
    const val DELETE_AFTER = 76
    /** V, which pastes together with [COMMAND] or [CONTROL]. */
    const val PASTES = 25
    const val COMMAND = 0xE3
    const val CONTROL = 0xE0
    private const val SHIFT = 0xE1
    private const val ALTERNATE = 0xE2

    private val special = mapOf(
        KeyEvent.KEYCODE_ENTER to RETURN, KeyEvent.KEYCODE_NUMPAD_ENTER to RETURN, KeyEvent.KEYCODE_ESCAPE to ESCAPE, KeyEvent.KEYCODE_DEL to DELETE,
        KeyEvent.KEYCODE_TAB to TAB, KeyEvent.KEYCODE_INSERT to 73, KeyEvent.KEYCODE_MOVE_HOME to 74, KeyEvent.KEYCODE_PAGE_UP to 75,
        KeyEvent.KEYCODE_FORWARD_DEL to DELETE_AFTER, KeyEvent.KEYCODE_MOVE_END to 77, KeyEvent.KEYCODE_PAGE_DOWN to 78, KeyEvent.KEYCODE_DPAD_RIGHT to RIGHT,
        KeyEvent.KEYCODE_DPAD_LEFT to LEFT, KeyEvent.KEYCODE_DPAD_DOWN to DOWN, KeyEvent.KEYCODE_DPAD_UP to UP,
    )

    /** What [code], a key of Android's, is there; none where it types something, or is this phone's own. */
    fun special(code: Int): Int? = special[code] ?: if (code in KeyEvent.KEYCODE_F1..KeyEvent.KEYCODE_F12) 58 + code - KeyEvent.KEYCODE_F1 else null

    /** The keys held with it, from the left hand's. [command]: what the one with the picture on it is on the device. */
    fun held(meta: Int, command: Int = COMMAND) = listOf(
        KeyEvent.META_CTRL_ON to CONTROL, KeyEvent.META_SHIFT_ON to SHIFT, KeyEvent.META_ALT_ON to ALTERNATE, KeyEvent.META_META_ON to command,
    ).filter { meta and it.first != 0 }.map { it.second }

    private val signs = mapOf(' ' to 44, '-' to 45, '=' to 46, '+' to 46, '[' to 47, ']' to 48, '\\' to 49, ';' to 51, '\'' to 52, '`' to 53, ',' to 54, '.' to 55, '/' to 56)

    /** The key of a letter, a figure or a sign that is pressed together with Control or Command: by what it says on it, wherever that is on this keyboard. */
    fun letter(says: Int): Int? = when (val one = Character.toLowerCase(says).toChar()) {
        in 'a'..'z' -> 4 + (one - 'a')
        in '1'..'9' -> 30 + (one - '1')
        '0' -> 39
        'ı' -> 12
        else -> signs[one]
    }
}

/** The device in front, as the keyboards of this phone reach it. */
internal interface DeviceHand {
    fun type(text: String)
    /** One key, [with] those that are held meanwhile. */
    fun keys(usage: Int, with: List<Int> = emptyList())
    /** The same by something else than the keyboard on this phone's glass. */
    fun strike(usage: Int, with: List<Int> = emptyList())
    /** Puts a text into the device's own clipboard, and pastes it where it types. */
    fun paste(text: String?)
    /** What was just copied there is on this phone's clipboard then. */
    fun takesCopied()
    /** The key that Copy and Paste are pressed with there. */
    val command: Int
}

/** What a keyboard on this phone's glass writes, as a device takes it, which has only keys. A word is typed there as it is written, and whatever the keyboard changes of it
 * later is changed there as well, with the fewest keys: mostly by Backspace, for a device shows what is typed and knows of no word that is not done yet. */
internal class DeviceTyped(private val types: (String) -> Unit, private val strikes: (Int) -> Unit) {
    /** What was written here lately and stands on the device. */
    var text = ""
        private set
    /** Where the device's cursor is in it. */
    var at = 0
        private set

    /** It says [next] now, with the cursor at [cursor]. */
    fun becomes(next: String, cursor: Int = next.length) {
        if (next != text) {
            var before = text.commonPrefixWith(next).length
            // Mostly it was written where the cursor is, and what stands behind that is left alone.
            val rest = (next.length - cursor).takeIf { it > 0 && text.endsWith(next.substring(cursor)) }
            if (rest != null) before = minOf(before, cursor, text.length - rest)
            while (!parts(text, before) || !parts(next, before)) before--
            // At its end no other key is needed than Backspace, and that does the same everywhere.
            var behind = rest ?: if (at == text.length && cursor == next.length) 0 else text.substring(before).commonSuffixWith(next.substring(before)).length
            while (!parts(text, text.length - behind) || !parts(next, next.length - behind)) behind--
            goes(text.length - behind)
            repeat(signs(text, before, at)) { strikes(DeviceKey.DELETE) }
            says(next.substring(before, next.length - behind))
            text = next
            at = next.length - behind
        }
        goes(cursor)
    }

    /** Takes away what stands [before] all of this, and what stands [behind] it: that is on the device alone. */
    fun takesMore(before: Int, behind: Int) {
        val was = at
        if (before > 0) {
            goes(0)
            repeat(min(before, MOST)) { strikes(DeviceKey.DELETE) }
        }
        if (behind > 0) {
            goes(text.length)
            repeat(min(behind, MOST)) { strikes(DeviceKey.DELETE_AFTER) }
        }
        goes(was)
    }

    /** The first [count] of its characters are the device's alone from now on. */
    fun drops(count: Int) {
        text = text.substring(count)
        at = max(0, at - count)
    }

    fun forgets() = drops(text.length)

    private fun goes(to: Int) {
        repeat(signs(text, min(at, to), max(at, to))) { strikes(if (to > at) DeviceKey.RIGHT else DeviceKey.LEFT) }
        at = to
    }

    /** A new line and a tab are keys: what is written in does with them what it does with a keyboard. */
    private fun says(text: String) {
        var from = 0
        for ((at, one) in text.withIndex()) {
            val key = when (one) {
                '\n' -> DeviceKey.RETURN
                '\t' -> DeviceKey.TAB
                else -> continue
            }
            if (at > from) types(text.substring(from, at))
            strikes(key)
            from = at + 1
        }
        if (from < text.length) types(text.substring(from))
    }

    companion object {
        private const val MOST = 256
        private const val JOINS = 0x200d

        /** How often a key goes over what stands there: a heart and the sign that makes it red are one. */
        fun signs(text: String, from: Int, to: Int) = (from + 1..to).count { parts(text, it) }

        /** Whether one sign ends at [at] and another begins. */
        fun parts(text: String, at: Int): Boolean {
            if (at <= 0 || at >= text.length) return true
            if (text[at].isLowSurrogate() && text[at - 1].isHighSurrogate()) return false
            val (before, next) = text.codePointBefore(at) to text.codePointAt(at)
            if (before == JOINS || next == JOINS || next in 0xfe00..0xfe0f || next in 0x1f3fb..0x1f3ff || next == 0x20e3 || next in 0xe0020..0xe007f) return false
            if (!isFlag(before) || !isFlag(next)) return true
            // Two letters are one flag, and the next two another.
            var (from, count) = at to 0
            while (from > 0 && isFlag(text.codePointBefore(from))) {
                from -= 2
                count++
            }
            return count % 2 == 0
        }

        private fun isFlag(one: Int) = one in 0x1f1e6..0x1f1ff
    }
}

/** What Android's keyboard writes into for a device: what was written lately, which it may change in many ways. Whatever it does with it, what stands here then is what the
 * device has as well. Before all of it stands one character that is never seen, so that there is something to take back at any time. */
internal class DeviceField(private val view: View, private val hand: DeviceHand, private val key: (KeyEvent) -> Boolean) : BaseInputConnection(view, true) {
    private val typed = DeviceTyped(hand::type) { hand.keys(it) }
    private val field = Editable.Factory.getInstance().newEditable(NOTHING).also { Selection.setSelection(it, FIRST) }
    private var depth = 0
    private var told = listOf(FIRST, FIRST, -1, -1)

    override fun getEditable(): Editable = field

    // Each of its ways to change something is one of these, those that a later Android brings as well.
    override fun beginBatchEdit(): Boolean {
        depth++
        return true
    }

    override fun endBatchEdit(): Boolean {
        if (depth > 0) depth--
        if (depth == 0) follows()
        return depth > 0
    }

    private val open get() = getComposingSpanStart(field) >= 0
    private val from get() = Selection.getSelectionStart(field)
    private val to get() = Selection.getSelectionEnd(field)

    private fun follows() {
        if (!field.startsWith(NOTHING)) field.insert(0, NOTHING)
        if (min(from, to) < FIRST) Selection.setSelection(field, max(from, FIRST), max(to, FIRST))
        val here = field.substring(FIRST)
        // What is only marked here is not on the device.
        typed.becomes(here, if (from == to) to - FIRST else min(typed.at, here.length).takeIf { here == typed.text } ?: here.length)
        // After a new line or a tab it may be another field that is written in.
        if (here.any { it == '\n' || it == '\t' }) empties() else if (!open && here.length > MANY) {
            val much = (here.length - KEPT..here.length).first { DeviceTyped.parts(here, it) }
            field.delete(FIRST, FIRST + much)
            typed.drops(much)
        }
        tells()
    }

    private fun empties() {
        removeComposingSpans(field)
        field.replace(0, field.length, NOTHING)
        Selection.setSelection(field, FIRST)
        typed.forgets()
    }

    /** Something else than this keyboard was at the device: where its cursor is by now nobody knows. */
    fun forgets() {
        empties()
        tells()
    }

    private fun tells() {
        val now = listOf(from, to, getComposingSpanStart(field), getComposingSpanEnd(field))
        if (now == told) return
        told = now
        view.context.getSystemService(InputMethodManager::class.java)?.updateSelection(view, now[0], now[1], now[2], now[3])
    }

    override fun setComposingRegion(start: Int, end: Int) = super.setComposingRegion(max(start, FIRST), max(end, FIRST)).also { if (depth == 0) follows() }

    override fun setSelection(start: Int, end: Int): Boolean {
        // Before what is written here is only what the device has.
        if (start == end && start < FIRST && from == FIRST && to == FIRST) {
            hand.keys(DeviceKey.LEFT)
            told = listOf(start, end, -1, -1)
            forgets()
            return true
        }
        return super.setSelection(start, end).also { if (depth == 0) follows() }
    }

    override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
        val first = min(from, to).let { if (open) min(it, getComposingSpanStart(field)) else it } - FIRST
        val last = field.length - max(from, to).let { if (open) max(it, getComposingSpanEnd(field)) else it }
        super.deleteSurroundingText(min(beforeLength, first), min(afterLength, last))
        // All that was changed so far has to be there first.
        if (beforeLength > first || afterLength > last) {
            follows()
            typed.takesMore(beforeLength - first, afterLength - last)
        }
        return true
    }

    override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int): Boolean {
        fun units(text: CharSequence, count: Int, from: Int, by: Int): Int {
            var at = from
            repeat(count) { at = if (by < 0) { if (at <= FIRST) at - 1 else Character.offsetByCodePoints(text, at, -1) } else if (at >= text.length) at + 1 else Character.offsetByCodePoints(text, at, 1) }
            return at - from
        }
        return deleteSurroundingText(-units(field, min(beforeLength, MOST), min(from, to), -1), units(field, min(afterLength, MOST), max(from, to), 1))
    }

    override fun performEditorAction(actionCode: Int): Boolean {
        hand.strike(DeviceKey.RETURN)
        return true
    }

    override fun performContextMenuAction(id: Int): Boolean {
        when (id) {
            android.R.id.paste, android.R.id.pasteAsPlainText -> hand.paste(view.context.pasted())
            android.R.id.selectAll -> hand.strike(DeviceKey.letter('a'.code)!!, listOf(hand.command))
            android.R.id.copy, android.R.id.cut -> {
                hand.takesCopied()
                hand.strike(DeviceKey.letter(if (id == android.R.id.copy) 'c'.code else 'x'.code)!!, listOf(hand.command))
            }
            else -> return false
        }
        return true
    }

    override fun sendKeyEvent(event: KeyEvent): Boolean {
        if (key(event)) return true
        // A keyboard that writes with keys: what one says is typed as it goes down.
        val says = event.unicodeChar and KeyCharacterMap.COMBINING_ACCENT_MASK
        if (event.action == KeyEvent.ACTION_DOWN && says != 0) commitText(String(Character.toChars(says)), 1)
        return true
    }

    companion object {
        private const val NOTHING = "\u200b"
        private const val FIRST = NOTHING.length
        private const val MOST = 256
        /** So much of what was written stands here at the most, and so much of it stays then. */
        private const val MANY = 400
        private const val KEPT = 100

        /** It types what it is given, and nothing of its own. */
        fun asks(about: EditorInfo) {
            about.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or InputType.TYPE_TEXT_FLAG_MULTI_LINE
            about.imeOptions = EditorInfo.IME_ACTION_NONE or EditorInfo.IME_FLAG_NO_ENTER_ACTION or EditorInfo.IME_FLAG_NO_EXTRACT_UI or
                EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            about.initialSelStart = FIRST
            about.initialSelEnd = FIRST
        }
    }
}

/** What a keyboard that is connected types: letters by what they say, two keys that make one letter together, and none of its shortcuts. */
internal class DeviceLetters {
    private var accent = 0

    /** What [event] types; nothing yet where it is an accent that waits for its letter, and none where it types nothing. */
    fun typed(event: KeyEvent): String? {
        // What stands on the key's third place comes by Alt on the right, with Control as some keyboards have it.
        val says = event.getUnicodeChar(event.metaState and (KeyEvent.META_CTRL_MASK or KeyEvent.META_META_MASK).inv())
        if (says == 0) return null
        if (says and KeyCharacterMap.COMBINING_ACCENT != 0) {
            val before = accent
            accent = says and KeyCharacterMap.COMBINING_ACCENT_MASK
            // Pressed twice it is the accent itself.
            if (before != accent) return ""
            accent = 0
            return String(Character.toChars(before))
        }
        val before = accent.also { accent = 0 }
        if (before == 0) return String(Character.toChars(says))
        val one = KeyCharacterMap.getDeadChar(before, says)
        return if (one != 0) String(Character.toChars(one)) else String(Character.toChars(before)) + String(Character.toChars(says))
    }

    fun forgets() { accent = 0 }
}
