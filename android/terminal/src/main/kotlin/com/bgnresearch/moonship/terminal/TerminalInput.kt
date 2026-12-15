package com.bgnresearch.moonship.terminal

import android.icu.text.BreakIterator
import android.os.Build
import android.os.Handler
import android.text.Editable
import android.text.InputType
import android.text.Selection
import android.text.SpannableStringBuilder
import android.util.SparseArray
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.CursorAnchorInfo
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.view.inputmethod.TextAttribute
import androidx.annotation.RequiresApi
import java.util.Locale

/**
 * Keep only the IME's pre-edit text. The shell owns everything already sent.
 * A disposable zero-width boundary lets keyboards repeat Delete at the left
 * edge without giving them the command line, passwords or screen contents.
 */
internal class TerminalInput(private val view: TerminalView) {
    private var current: Connection? = null
    private var offered: Connection? = null
    private val held = mutableMapOf<Long, Stroke>()
    private val buttons = SparseArray<Button>()
    private var accent = 0
    private val graphemes by lazy { BreakIterator.getCharacterInstance(Locale.ROOT) }
    var composing = ""
        private set(value) {
            val changed = field.isEmpty() != value.isEmpty()
            field = value
            if (changed) view.inputActionsChanged()
        }
    val cursor get() = current?.cursor ?: composing.length

    fun drawn() = current?.updateCursor()

    fun cancel() {
        offered?.retire()
        offered = null
        current?.retire()
        current = null
        held.clear()
        buttons.clear()
        accent = 0
        if (composing.isNotEmpty()) {
            composing = ""
            view.invalidate()
        }
    }

    fun connect(info: EditorInfo): InputConnection? {
        if (!view.acceptsKeyboard) return null
        info.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or
            InputType.TYPE_TEXT_FLAG_MULTI_LINE
        info.imeOptions = EditorInfo.IME_ACTION_NONE or EditorInfo.IME_FLAG_NO_EXTRACT_UI or
            EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING or
            EditorInfo.IME_FLAG_NO_ENTER_ACTION
        val active = current
        val edit = active?.snapshot()
        offered?.retire()
        offered = null
        info.initialSelStart = edit?.start ?: (1 + composing.length)
        info.initialSelEnd = edit?.end ?: info.initialSelStart
        val next = if (Build.VERSION.SDK_INT >= 34) ModernConnection() else Connection()
        if (edit != null) next.restore(edit)
        // During window focus gain Android can ask for two connections but
        // install only the first. Do not silence a served editor merely
        // because a speculative replacement has been constructed.
        if (active?.served == true) offered = next
        else {
            current = next
            active?.retire()
        }
        return next
    }

    private fun type(value: String, preserveModifiers: Boolean = false): Boolean {
        fun key(code: Int, text: String = "") = view.typeKey(code, text, preserveModifiers)
        return when (value) {
            "" -> true
            "\n", "\r", "\r\n" -> key(TerminalKey.ENTER)
            "\t" -> key(TerminalKey.TAB)
            "\u007f", "\b" -> key(TerminalKey.BACKSPACE)
            else -> {
                val single = value.length == 1 || (value.length <= 256 && graphemes.run {
                    setText(value)
                    first()
                    val one = next() == value.length
                    setText("")
                    one
                })
                if (single && !value[0].isISOControl()) key(TerminalKey.CHAR, value)
                else view.userPaste(value)
            }
        }
    }

    fun finishBeforeCommand(): Boolean {
        if (composing.isEmpty()) return true
        val editor = current ?: return false
        val generation = view.inputGeneration
        return editor.finish(preserveModifiers = true) && generation == view.inputGeneration &&
            current === editor && view.acceptsInput
    }

    /** The strip supplies text with each phase. Retain only the original
     * chord and whether the press has left the preedit buffer. */
    private class Button(val modifiers: Int, var sent: Boolean = false)

    fun externalKey(code: Int, mods: Int, text: String, action: Int): Boolean {
        val button = if (action == TerminalKey.PRESS) Button(mods).also { buttons.put(code, it) }
            else buttons[code] ?: return false
        if (action == TerminalKey.RELEASE) {
            buttons.remove(code)
            return !button.sent || view.sendStroke(code, button.modifiers, text, action)
        }
        if (!button.sent) {
            if (code == TerminalKey.ESCAPE && action == TerminalKey.REPEAT) return true
            if (current?.editLocally(code) == true) return true
        }
        val phase = if (button.sent) TerminalKey.REPEAT else TerminalKey.PRESS
        val accepted = finishBeforeCommand() && buttons[code] === button &&
            view.sendStroke(code, button.modifiers, text, phase)
        if (accepted) button.sent = true else if (buttons[code] === button) buttons.remove(code)
        return accepted
    }

    @RequiresApi(34)
    private inner class ModernConnection : Connection() {
        override fun replaceText(
            start: Int, end: Int, text: CharSequence, newCursorPosition: Int, textAttribute: TextAttribute?,
        ): Boolean {
            if (text.isEmpty() && composing.isEmpty() && minOf(start, end) == 0 && maxOf(start, end) == 1)
                return deleteSurroundingText(1, 0)
            return setComposingRegion(start, end) && commitText(text, newCursorPosition)
        }
    }

    private data class Edit(val start: Int, val end: Int, val markStart: Int, val markEnd: Int)

    private open inner class Connection : BaseInputConnection(view, true) {
        private val buffer = SpannableStringBuilder("\u200b").apply {
            append(composing)
            Selection.setSelection(this, length)
        }
        var served = false
            private set
        private val valid get() = view.acceptsKeyboard && (current === this || takeOver())
        val cursor get() = (Selection.getSelectionEnd(buffer) - 1).coerceIn(0, composing.length)
        // Indices include the disposable boundary at 0. Mark only text we
        // still own. A keyboard cannot replace previously submitted output.
        private var markStart = 1
        private var markEnd = buffer.length

        fun snapshot() = Edit(Selection.getSelectionStart(buffer), Selection.getSelectionEnd(buffer), markStart, markEnd)

        fun restore(edit: Edit) {
            markStart = edit.markStart
            markEnd = edit.markEnd
            Selection.setSelection(buffer, edit.start, edit.end)
        }

        /** The system requests the handler when binding. The first actual
         * edit is also sufficient on clients that skip that query. */
        override fun getHandler(): Handler? {
            served = valid
            return super.getHandler()
        }

        private fun takeOver(): Boolean {
            if (offered !== this) return false
            val old = current ?: return false
            offered = null
            current = this
            // The served connection could still edit while the offer waited.
            buffer.replace(1, buffer.length, composing)
            restore(old.snapshot())
            old.retire()
            return true
        }
        private var cursorMode = 0
        private var cursorPosted = false
        private var lastAnchor: CursorAnchorInfo? = null
        private val publishCursor = Runnable {
            cursorPosted = false
            if (!valid || cursorMode == 0 || !view.isAttachedToWindow) return@Runnable
            val marker = view.imeAnchor(
                Selection.getSelectionStart(buffer), Selection.getSelectionEnd(buffer),
                markStart, buffer.substring(markStart, markEnd),
            )
            val immediate = cursorMode and InputConnection.CURSOR_UPDATE_IMMEDIATE != 0
            cursorMode = cursorMode and InputConnection.CURSOR_UPDATE_MONITOR
            if (immediate || lastAnchor != marker) {
                lastAnchor = marker
                view.context.getSystemService(InputMethodManager::class.java)?.updateCursorAnchorInfo(view, marker)
            }
        }
        private var depth = 0
        private var pendingUpdate = false
        private var posted = false
        private val publishSelection = Runnable {
            posted = false
            if (valid && view.isAttachedToWindow) {
                view.context.getSystemService(InputMethodManager::class.java)?.updateSelection(
                    view, Selection.getSelectionStart(buffer), Selection.getSelectionEnd(buffer),
                    if (markStart == markEnd) -1 else markStart, if (markStart == markEnd) -1 else markEnd,
                )
            }
        }

        fun retire() {
            if (posted) view.removeCallbacks(publishSelection)
            if (cursorPosted) view.removeCallbacks(publishCursor)
            cursorPosted = false
            cursorMode = 0
            lastAnchor = null
            posted = false
            buffer.clear()
        }

        fun updateCursor() {
            if (cursorMode != 0 && !cursorPosted && valid && depth == 0 && view.isAttachedToWindow)
                cursorPosted = view.post(publishCursor)
        }

        override fun requestCursorUpdates(cursorUpdateMode: Int, cursorUpdateFilter: Int): Boolean {
            if (Build.VERSION.SDK_INT < 33 ||
                cursorUpdateFilter and InputConnection.CURSOR_UPDATE_FILTER_INSERTION_MARKER.inv() != 0
            ) return false
            return requestCursorUpdates(cursorUpdateMode)
        }

        override fun requestCursorUpdates(cursorUpdateMode: Int): Boolean {
            if (!valid) return false
            val supported = InputConnection.CURSOR_UPDATE_IMMEDIATE or InputConnection.CURSOR_UPDATE_MONITOR
            if (cursorUpdateMode and supported.inv() != 0) return false
            cursorMode = cursorUpdateMode
            if (cursorMode == 0) lastAnchor = null else updateCursor()
            return true
        }

        override fun getEditable(): Editable {
            if (offered === this) takeOver()
            return buffer
        }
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
            if (offered === this) offered = null
            if (current === this && offered?.takeOver() != true) {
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

        private fun replace(text: String, at: Int, start: Int = 1, end: Int = text.length + 1) {
            composing = text
            buffer.replace(1, buffer.length, text)
            markStart = start
            markEnd = end
            Selection.setSelection(buffer, boundary(at.coerceIn(1, buffer.length), true))
            update()
        }

        private fun replaceMarked(value: String) = composing.replaceRange(markStart - 1, markEnd - 1, value)

        private fun boundary(index: Int, forward: Boolean): Int {
            val point = maxOf(1, index) - 1
            if (point == 0 || point == composing.length) return point + 1
            graphemes.setText(composing)
            val at = when {
                graphemes.isBoundary(point) -> point
                forward -> graphemes.following(point)
                else -> graphemes.preceding(point)
            }
            graphemes.setText("")
            return 1 + at
        }

        override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean {
            if (!valid) return false
            val inserted = text?.toString().orEmpty()
            val next = replaceMarked(inserted)
            val end = markStart + inserted.length
            val target = if (newCursorPosition > 0) end.toLong() + newCursorPosition - 1
                else markStart.toLong() + newCursorPosition
            replace(next, target.coerceIn(1, next.length + 1L).toInt(), markStart, end)
            return true
        }
        override fun setComposingRegion(start: Int, end: Int): Boolean {
            if (!valid || start !in 0..buffer.length || end !in 0..buffer.length) return false
            markStart = boundary(minOf(start, end), start == end)
            markEnd = boundary(maxOf(start, end), true)
            update()
            return true
        }

        override fun finishComposingText(): Boolean = finish(preserveModifiers = false)

        fun finish(preserveModifiers: Boolean): Boolean {
            if (!valid) return false
            val pending = composing
            if (pending.isEmpty()) return true
            replace("", 1)
            return valid && type(pending, preserveModifiers)
        }
        override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
            if (!valid) return false
            val value = replaceMarked(text?.toString().orEmpty())
            replace("", 1)
            return valid && type(value)
        }
        override fun setSelection(start: Int, end: Int): Boolean {
            if (!valid || start !in 0..buffer.length || end !in 0..buffer.length) return false
            Selection.setSelection(buffer, boundary(start, start >= end), boundary(end, end >= start))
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
            if (beforeLength == 0 && afterLength == 0) return true
            var before = beforeLength.coerceAtMost(256)
            var after = afterLength.coerceAtMost(256)
            if (composing.isNotEmpty()) {
                val value = composing
                val anchor = (Selection.getSelectionStart(buffer) - 1).coerceIn(0, value.length)
                val point = cursor
                val left = minOf(anchor, point)
                val right = maxOf(anchor, point)
                val prior = if (codePoints) value.codePointCount(0, left) else left
                val later = if (codePoints) value.codePointCount(right, value.length) else value.length - right
                val a = if (codePoints) value.offsetByCodePoints(left, -minOf(prior, before)) else maxOf(0, left - before)
                val b = if (codePoints) value.offsetByCodePoints(right, minOf(later, after)) else minOf(value.length, right + after)
                val start = boundary(1 + a, false) - 1
                val end = boundary(1 + b, true) - 1
                // deleteSurroundingText excludes the selected range.
                val next = value.removeRange(right, end).removeRange(start, left)
                val removed = left - start
                replace(next, 1 + point - removed)
                if (anchor != point) Selection.setSelection(buffer, 1 + anchor - removed, 1 + point - removed)
                before = maxOf(0, before - prior)
                after = maxOf(0, after - later)
            }
            if (before > 0 && (!valid || !view.sendKeys(TerminalKey.BACKSPACE, before))) return false
            if (after > 0 && (!valid || !view.sendKeys(TerminalKey.DELETE, after))) return false
            if (valid) update()
            return valid
        }

        override fun performEditorAction(actionCode: Int): Boolean =
            valid && finishBeforeCommand() && valid && view.typeKey(TerminalKey.ENTER)

        override fun performContextMenuAction(id: Int): Boolean = valid && when (id) {
            android.R.id.copy -> view.copySelection()
            android.R.id.paste, android.R.id.pasteAsPlainText -> view.pasteClipboard()
            android.R.id.selectAll -> { view.selectAll(); true }
            else -> false
        }

        fun editLocally(code: Int): Boolean {
            if (!valid || composing.isEmpty()) return false
            if (code == TerminalKey.ESCAPE) {
                replace("", 1)
                return true
            }
            if (code != TerminalKey.BACKSPACE && code != TerminalKey.DELETE) return false
            val anchor = (Selection.getSelectionStart(buffer) - 1).coerceIn(0, composing.length)
            var left = minOf(anchor, cursor)
            var right = maxOf(anchor, cursor)
            if (left == right) {
                if (code == TerminalKey.BACKSPACE) left = boundary(left, false) - 1
                else right = boundary(minOf(buffer.length, right + 2), true) - 1
            }
            if (left != right) replace(composing.removeRange(left, right), left + 1)
            return true
        }

        override fun sendKeyEvent(event: KeyEvent): Boolean = valid && key(event)
    }

    private class Stroke(val code: Int, val modifiers: Int, val text: String, val downTime: Long) {
        var sent = false
    }

    private fun emit(id: Long, stroke: Stroke) {
        if (!stroke.sent && current?.editLocally(stroke.code) == true) return
        val action = if (stroke.sent) TerminalKey.REPEAT else TerminalKey.PRESS
        if (finishBeforeCommand() && held[id] === stroke &&
            view.sendStroke(stroke.code, stroke.modifiers, stroke.text, action)) {
            stroke.sent = true
        } else if (held[id] === stroke) held.remove(id)
    }

    /** A repeat or release is meaningful only for a press in this input session. */
    @Suppress("DEPRECATION") // Legacy IMEs on API 26–28 still send ACTION_MULTIPLE.
    fun key(event: KeyEvent): Boolean {
        if (!view.acceptsKeyboard) return false
        val keyCode = event.keyCode
        val id = (event.deviceId.toLong() shl 32) or (keyCode.toLong() and 0xffffffffL)
        if (event.action == KeyEvent.ACTION_UP) {
            val previous = held[id] ?: return false
            if (previous.downTime != event.downTime) return true
            held.remove(id)
            if (previous.sent && !event.isCanceled && view.acceptsInput)
                view.sendStroke(previous.code, previous.modifiers, previous.text, TerminalKey.RELEASE)
            return true
        }
        if (event.action == KeyEvent.ACTION_MULTIPLE) {
            if (!view.acceptsInput) return false
            event.characters?.let { return finishBeforeCommand() && type(it) }
            val special = code(event) ?: return false
            if (special !in TerminalKey.LEFT..TerminalKey.DOWN && special != TerminalKey.BACKSPACE &&
                special != TerminalKey.DELETE) return false
            var count = event.repeatCount.coerceIn(0, 256)
            while (count > 0 && current?.editLocally(special) == true) count--
            return count == 0 || finishBeforeCommand() && view.sendKeys(special, count, event.terminalModifiers())
        }
        if (event.action != KeyEvent.ACTION_DOWN || KeyEvent.isModifierKey(keyCode)) return false
        if (event.repeatCount > 0) {
            val previous = held[id] ?: return code(event) != null || event.isPrintingKey
            if (view.acceptsInput && event.downTime == previous.downTime &&
                (previous.sent || previous.code != TerminalKey.ESCAPE)) emit(id, previous)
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
        val special = code(event)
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
        emit(id, stroke)
        return true
    }

    private fun code(event: KeyEvent): Int? {
        val key = event.keyCode
        if (!event.isNumLockOn && !event.isShiftPressed) {
            when (key) {
                KeyEvent.KEYCODE_NUMPAD_0 -> return TerminalKey.INSERT
                KeyEvent.KEYCODE_NUMPAD_1 -> return TerminalKey.END
                KeyEvent.KEYCODE_NUMPAD_2 -> return TerminalKey.DOWN
                KeyEvent.KEYCODE_NUMPAD_3 -> return TerminalKey.PAGE_DOWN
                KeyEvent.KEYCODE_NUMPAD_4 -> return TerminalKey.LEFT
                KeyEvent.KEYCODE_NUMPAD_6 -> return TerminalKey.RIGHT
                KeyEvent.KEYCODE_NUMPAD_7 -> return TerminalKey.HOME
                KeyEvent.KEYCODE_NUMPAD_8 -> return TerminalKey.UP
                KeyEvent.KEYCODE_NUMPAD_9 -> return TerminalKey.PAGE_UP
                KeyEvent.KEYCODE_NUMPAD_DOT -> return TerminalKey.DELETE
            }
        }
        return specialKey(key)
    }

    private fun specialKey(key: Int): Int? = when (key) {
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
        else -> if (Build.VERSION.SDK_INT >= 36 && key in KeyEvent.KEYCODE_F13..KeyEvent.KEYCODE_F24)
            33 + key - KeyEvent.KEYCODE_F13 else null
    }
}

internal fun KeyEvent.terminalModifiers(): Int =
    (if (isShiftPressed) TerminalKey.SHIFT else 0) or
        (if (isAltPressed) TerminalKey.ALT else 0) or
        (if (isCtrlPressed) TerminalKey.CTRL else 0) or
        (if (isMetaPressed) TerminalKey.SUPER else 0)
