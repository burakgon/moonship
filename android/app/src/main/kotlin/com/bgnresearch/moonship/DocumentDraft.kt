package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange
import androidx.compose.foundation.text.input.TextFieldState
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.RemoteFiles
import com.bgnresearch.moonship.bridge.RemoteRevision
import com.bgnresearch.moonship.bridge.Shell
import java.nio.charset.CharacterCodingException

/** Normalize one consistent newline style for the IME, keeping mixed endings
 * untouched. A BOM, CRLF and the final newline survive a round trip. */
internal class SourceText(bytes: ByteArray) {
    private val bom: Boolean
    private val ending: String
    val text: String

    init {
        if (bytes.size > RemoteRevision.LIMIT) throw LinkException(Failure.Overflow)
        val value = try {
            bytes.decodeToString(throwOnInvalidSequence = true)
        } catch (_: CharacterCodingException) {
            throw LinkException(Failure.CannotRead)
        }
        if ('\u0000' in value) throw LinkException(Failure.CannotRead)
        bom = value.startsWith('\ufeff')
        val original = value.removePrefix("\ufeff")
        val rest = original.replace("\r\n", "")
        ending = when {
            '\n' !in rest && '\r' !in rest && rest.length != original.length -> "\r\n"
            '\r' in original && '\n' !in original -> "\r"
            else -> "\n"
        }
        text = if (ending == "\n") original else original.replace(ending, "\n")
    }

    fun encode(text: String): ByteArray {
        if (text.length > RemoteRevision.LIMIT) throw LinkException(Failure.Overflow)
        if ('\u0000' in text) throw LinkException(Failure.CannotRead)
        val value = if (ending == "\n") text else text.replace("\r\n", "\n").replace("\n", ending)
        val bytes = try {
            (if (bom) "\ufeff$value" else value).encodeToByteArray(throwOnInvalidSequence = true)
        } catch (_: CharacterCodingException) {
            throw LinkException(Failure.CannotRead)
        }
        if (bytes.size > RemoteRevision.LIMIT) throw LinkException(Failure.Overflow)
        return bytes
    }
}

internal class DocumentDraft(val account: String, val folder: String, val original: RemoteRevision? = null) {
    private val source = SourceText(original?.bytes() ?: byteArrayOf())
    var name by mutableStateOf(original?.file?.name.orEmpty())
    val value = TextFieldState(source.text, TextRange(0))
    var uncertain by mutableStateOf(false)
    val canUndo get() = value.undoState.canUndo
    val canRedo get() = value.undoState.canRedo
    val changed get() = !source.text.contentEquals(value.text) || (original == null && name.isNotEmpty())
    val savable get() = !uncertain && changed && Shell.validName(name)
    val position: Pair<Int, Int> get() {
        val text = value.text
        val end = value.selection.end
        var line = 1
        var start = 0
        for (i in 0 until end) if (text[i] == '\n') {
            line++
            start = i + 1
        }
        return line to (Character.codePointCount(text, start, end) + 1)
    }

    fun undo(redo: Boolean) {
        if (redo) value.undoState.redo() else value.undoState.undo()
    }

    fun insert(text: String) {
        value.edit {
            val start = selection.min
            if (length - selection.length + text.length <= RemoteRevision.LIMIT) {
                replace(start, selection.max, text)
                selection = TextRange(start + text.length)
            }
        }
    }

    fun find(query: String, reverse: Boolean, sensitive: Boolean): Boolean {
        if (query.isEmpty()) return false
        val text = value.text
        val index = if (reverse) {
            text.lastIndexOf(query, value.selection.min - 1, !sensitive).takeIf { it >= 0 }
                ?: text.lastIndexOf(query, ignoreCase = !sensitive)
        } else {
            text.indexOf(query, value.selection.max, !sensitive).takeIf { it >= 0 }
                ?: text.indexOf(query, ignoreCase = !sensitive)
        }
        if (index < 0) return false
        value.edit { selection = TextRange(index, index + query.length) }
        return true
    }

    fun selected(query: String, sensitive: Boolean): Boolean {
        val range = value.selection
        return query.isNotEmpty() && range.length == query.length &&
            value.text.regionMatches(range.min, query, 0, query.length, ignoreCase = !sensitive)
    }

    suspend fun save(files: RemoteFiles, copy: String?) {
        if (files.account != account) throw LinkException(Failure.Identity)
        if (copy == null && uncertain) throw LinkException(Failure.FileChanged)
        val bytes = source.encode(value.text.toString())
        val destination = copy ?: name
        if (!Shell.validName(destination)) throw LinkException(Failure.Invalid)
        try {
            if (original != null && copy == null) files.replace(original, bytes)
            else files.upload(bytes, destination, folder)
        } catch (error: Exception) {
            if (error.failure().retryable || error is kotlinx.coroutines.CancellationException) uncertain = true
            throw error
        }
    }
}
