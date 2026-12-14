package com.bgnresearch.moonship.terminal

import android.icu.text.BreakIterator
import android.text.Editable
import android.text.InputType
import android.text.Selection
import android.text.SpannableStringBuilder
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import java.util.Locale

/**
 * Keep only the IME's pre-edit text. The shell owns everything already sent.
 * A disposable zero-width boundary lets keyboards repeat Delete at the left
 * edge without giving them the command line, passwords or screen contents.
 */
internal class TerminalInput(private val view: TerminalView) {
    private var current: Connection? = null
    private val held = mutableMapOf<Long, Stroke>()
    private var accent = 0
    private val graphemes by lazy { BreakIterator.getCharacterInstance(Locale.ROOT) }
    var composing = ""
        private set

    fun cancel() {
        current?.retire()
        current = null
        held.clear()
        accent = 0
        if (composing.isNotEmpty()) {
            composing = ""
            view.invalidate()
        }
    }

    fun connect(info: EditorInfo): InputConnection? {
        if (!view.acceptsInput) return null
        info.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or
            InputType.TYPE_TEXT_FLAG_MULTI_LINE
        info.imeOptions = EditorInfo.IME_ACTION_NONE or EditorInfo.IME_FLAG_NO_EXTRACT_UI or
            EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING or
            EditorInfo.IME_FLAG_NO_ENTER_ACTION
        current?.retire()
        info.initialSelStart = 1 + composing.length
        info.initialSelEnd = info.initialSelStart
        return Connection().also { current = it }
    }

    private fun type(value: String): Boolean {
        return when (value) {
            "" -> true
            "\n", "\r", "\r\n" -> view.sendKey(TerminalKey.ENTER)
            "\t" -> view.sendKey(TerminalKey.TAB)
            "\u007f", "\b" -> view.sendKey(TerminalKey.BACKSPACE)
            else -> {
                val single = value.length == 1 || (value.length <= 256 && graphemes.run {
                    setText(value)
                    first()
                    val one = next() == value.length
                    setText("")
                    one
                })
                if (single && !value[0].isISOControl()) view.sendKey(TerminalKey.CHAR, text = value)
                else view.paste(value)
            }
        }
    }

    private inner class Connection : BaseInputConnection(view, true) {
        private val buffer = SpannableStringBuilder("\u200b").apply {
            append(composing)
            Selection.setSelection(this, length)
        }
        private val valid get() = current === this && view.acceptsInput
        private var depth = 0
        private var pendingUpdate = false
        private var posted = false
        private val publishSelection = Runnable {
            posted = false
            if (valid && view.isAttachedToWindow) {
                view.context.getSystemService(InputMethodManager::class.java)?.updateSelection(
                    view, Selection.getSelectionStart(buffer), Selection.getSelectionEnd(buffer),
                    if (composing.isEmpty()) -1 else 1, if (composing.isEmpty()) -1 else buffer.length,
                )
            }
        }

        fun retire() {
            if (posted) view.removeCallbacks(publishSelection)
            posted = false
            buffer.clear()
        }

        override fun getEditable(): Editable = buffer
        override fun beginBatchEdit(): Boolean {
            if (!valid) return false
            depth++
            return true
        }
        override fun endBatchEdit(): Boolean {
            if (depth > 0) depth--
            if (depth == 0 && valid && pendingUpdate) update()
            return depth > 0
        }
        override fun closeConnection() {
            // BaseInputConnection can call finishComposingText. Retire this
            // connection first so an old IME can never commit into another pane.
            if (current === this) {
                current = null
                composing = ""
                view.invalidate()
            }
            retire()
            super.closeConnection()
        }

        private fun update() {
            pendingUpdate = depth > 0
            if (pendingUpdate || !valid) return
            view.invalidate()
            // updateSelection may synchronously replace this connection during a
            // focus handoff. Finish the current edit before notifying the IME.
            if (!posted && view.isAttachedToWindow) posted = view.post(publishSelection)
        }

        private fun replace(text: String, cursor: Int) {
            composing = text
            buffer.replace(1, buffer.length, text)
            val at = if (cursor > 0) buffer.length else 1
            Selection.setSelection(buffer, at)
            update()
        }

        override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean {
            if (!valid) return false
            replace(text?.toString().orEmpty(), newCursorPosition)
            return true
        }
        override fun setComposingRegion(start: Int, end: Int): Boolean =
            valid && start in 0..buffer.length && end in 0..buffer.length

        override fun finishComposingText(): Boolean {
            if (!valid) return false
            val pending = composing
            if (pending.isEmpty()) return true
            replace("", 1)
            return valid && type(pending)
        }
        override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
            if (!valid) return false
            val value = text?.toString().orEmpty()
            replace("", 1)
            return valid && type(value)
        }
        override fun setSelection(start: Int, end: Int): Boolean {
            if (!valid || start !in 0..buffer.length || end !in 0..buffer.length) return false
            Selection.setSelection(buffer, start.coerceAtLeast(1), end.coerceAtLeast(1))
            update()
            return true
        }
        override fun getExtractedText(request: ExtractedTextRequest?, flags: Int): ExtractedText? {
            if (!valid) return null
            return ExtractedText().apply {
                text = buffer.toString()
                selectionStart = Selection.getSelectionStart(buffer)
                selectionEnd = Selection.getSelectionEnd(buffer)
                partialStartOffset = -1
                partialEndOffset = -1
                startOffset = 0
            }
        }

        override fun deleteSurroundingText(beforeLength: Int, afterLength: Int) =
            delete(beforeLength, afterLength, codePoints = false)
        override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int) =
            delete(beforeLength, afterLength, codePoints = true)

        private fun delete(beforeLength: Int, afterLength: Int, codePoints: Boolean): Boolean {
            if (!valid || beforeLength < 0 || afterLength < 0) return false
            var before = beforeLength.coerceAtMost(256)
            var after = afterLength.coerceAtMost(256)
            if (composing.isNotEmpty()) {
                val value = composing
                val point = (Selection.getSelectionStart(buffer) - 1).coerceIn(0, value.length)
                val prior = if (codePoints) value.codePointCount(0, point) else point
                val later = if (codePoints) value.codePointCount(point, value.length) else value.length - point
                val a = if (codePoints) value.offsetByCodePoints(point, -minOf(prior, before)) else maxOf(0, point - before)
                val b = if (codePoints) value.offsetByCodePoints(point, minOf(later, after)) else minOf(value.length, point + after)
                graphemes.setText(value)
                val start = if (graphemes.isBoundary(a)) a else graphemes.preceding(a)
                val end = if (graphemes.isBoundary(b)) b else graphemes.following(b)
                graphemes.setText("")
                replace(value.removeRange(start, end), 1)
                before = maxOf(0, before - prior)
                after = maxOf(0, after - later)
            }
            if (before > 0 && (!valid || !view.deleteKeys(TerminalKey.BACKSPACE, before))) return false
            if (after > 0 && (!valid || !view.deleteKeys(TerminalKey.DELETE, after))) return false
            if (valid) update()
            return valid
        }

        override fun performEditorAction(actionCode: Int): Boolean =
            valid && finishComposingText() && valid && view.sendKey(TerminalKey.ENTER)

        override fun performContextMenuAction(id: Int): Boolean = valid && when (id) {
            android.R.id.copy -> view.copySelection()
            android.R.id.paste, android.R.id.pasteAsPlainText -> view.pasteClipboard()
            android.R.id.selectAll -> { view.selectAll(); true }
            else -> false
        }

        override fun sendKeyEvent(event: KeyEvent): Boolean {
            if (!valid) return false
            if (event.keyCode == KeyEvent.KEYCODE_DEL && composing.isNotEmpty()) {
                return event.action != KeyEvent.ACTION_DOWN || delete(1, 0, codePoints = true)
            }
            if (event.action == KeyEvent.ACTION_DOWN && composing.isNotEmpty() &&
                !KeyEvent.isModifierKey(event.keyCode) && !finishComposingText()
            ) return false
            return valid && key(event)
        }
    }

    private data class Stroke(val code: Int, val modifiers: Int, val text: String, val downTime: Long)

    /** A repeat or release is meaningful only for a press in this input session. */
    @Suppress("DEPRECATION") // Legacy IMEs on API 26–28 still send ACTION_MULTIPLE.
    fun key(event: KeyEvent): Boolean {
        val keyCode = event.keyCode
        val id = (event.deviceId.toLong() shl 32) or (keyCode.toLong() and 0xffffffffL)
        if (event.action == KeyEvent.ACTION_UP) {
            val previous = held[id] ?: return false
            if (previous.downTime != event.downTime) return true
            held.remove(id)
            if (!event.isCanceled && view.acceptsInput)
                view.sendStroke(previous.code, previous.modifiers, previous.text, TerminalKey.RELEASE)
            return true
        }
        if (event.action == KeyEvent.ACTION_MULTIPLE) {
            val value = event.characters ?: return false
            return view.acceptsInput && type(value)
        }
        if (event.action != KeyEvent.ACTION_DOWN || KeyEvent.isModifierKey(keyCode)) return false
        if (event.repeatCount > 0) {
            val previous = held[id] ?: return code(keyCode) != null || event.isPrintingKey
            if (view.acceptsInput && event.downTime == previous.downTime)
                view.sendStroke(previous.code, previous.modifiers, previous.text, TerminalKey.REPEAT)
            return true
        }
        held.remove(id)
        if (view.previewOnly) return false
        val generation = view.inputGeneration
        if (view.acceptsInput && view.callbacks.onShortcut(event)) return true
        if (generation != view.inputGeneration) return true
        val command = event.isMetaPressed || event.isCtrlPressed && event.isShiftPressed
        when {
            (command && keyCode == KeyEvent.KEYCODE_C || keyCode == KeyEvent.KEYCODE_COPY) && view.selection != null ->
                return view.copySelection()
            command && keyCode == KeyEvent.KEYCODE_V || keyCode == KeyEvent.KEYCODE_PASTE ||
                event.isShiftPressed && keyCode == KeyEvent.KEYCODE_INSERT -> return view.pasteClipboard()
            command && keyCode == KeyEvent.KEYCODE_A -> { view.selectAll(); return true }
            keyCode == KeyEvent.KEYCODE_ESCAPE && view.selection != null -> { view.clearSelection(); return true }
            event.isShiftPressed && keyCode == KeyEvent.KEYCODE_PAGE_UP -> { view.scrollRows(-view.pageStep); return true }
            event.isShiftPressed && keyCode == KeyEvent.KEYCODE_PAGE_DOWN -> { view.scrollRows(view.pageStep); return true }
        }
        val special = code(keyCode)
        var mods = event.terminalModifiers()
        var text = ""
        if (special == null) {
            val plain = event.getUnicodeChar(event.metaState and
                (KeyEvent.META_SHIFT_ON or KeyEvent.META_CAPS_LOCK_ON or KeyEvent.META_NUM_LOCK_ON))
            var unicode = event.unicodeChar
            val altGr = event.metaState and KeyEvent.META_ALT_RIGHT_ON != 0 && unicode >= 32 && unicode != plain
            if (altGr) mods = mods and (TerminalKey.ALT or TerminalKey.CTRL).inv()
            else if (mods and (TerminalKey.ALT or TerminalKey.CTRL or TerminalKey.SUPER) != 0) unicode = plain
            if (unicode and KeyCharacterMap.COMBINING_ACCENT != 0) {
                accent = unicode and KeyCharacterMap.COMBINING_ACCENT_MASK
                return true
            }
            if (unicode < 32 || !Character.isValidCodePoint(unicode)) return false
            if (accent != 0) {
                val combined = KeyCharacterMap.getDeadChar(accent, unicode)
                if (combined != 0) unicode = combined else text = String(Character.toChars(accent))
                accent = 0
            }
            text += String(Character.toChars(unicode))
        } else accent = 0
        val stroke = Stroke(special ?: 0, mods or view.modifiers, text, event.downTime)
        held[id] = stroke
        if (!view.sendStroke(stroke.code, stroke.modifiers, stroke.text, TerminalKey.PRESS)) held.remove(id)
        return true
    }

    private fun code(key: Int): Int? = when (key) {
        KeyEvent.KEYCODE_ESCAPE -> TerminalKey.ESCAPE
        KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> TerminalKey.ENTER
        KeyEvent.KEYCODE_TAB -> TerminalKey.TAB
        KeyEvent.KEYCODE_DEL -> TerminalKey.BACKSPACE
        KeyEvent.KEYCODE_INSERT -> TerminalKey.INSERT
        KeyEvent.KEYCODE_FORWARD_DEL -> TerminalKey.DELETE
        KeyEvent.KEYCODE_DPAD_LEFT -> TerminalKey.LEFT
        KeyEvent.KEYCODE_DPAD_RIGHT -> TerminalKey.RIGHT
        KeyEvent.KEYCODE_DPAD_UP -> TerminalKey.UP
        KeyEvent.KEYCODE_DPAD_DOWN -> TerminalKey.DOWN
        KeyEvent.KEYCODE_PAGE_UP -> TerminalKey.PAGE_UP
        KeyEvent.KEYCODE_PAGE_DOWN -> TerminalKey.PAGE_DOWN
        KeyEvent.KEYCODE_MOVE_HOME -> TerminalKey.HOME
        KeyEvent.KEYCODE_MOVE_END -> TerminalKey.END
        in KeyEvent.KEYCODE_F1..KeyEvent.KEYCODE_F12 -> 21 + key - KeyEvent.KEYCODE_F1
        else -> null
    }
}

internal fun KeyEvent.terminalModifiers(): Int =
    (if (isShiftPressed) TerminalKey.SHIFT else 0) or
        (if (isAltPressed) TerminalKey.ALT else 0) or
        (if (isCtrlPressed) TerminalKey.CTRL else 0) or
        (if (isMetaPressed) TerminalKey.SUPER else 0)
