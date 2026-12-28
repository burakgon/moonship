package com.bgnresearch.moonship

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import com.bgnresearch.moonship.kit.MainAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WholeSheet
import java.io.File
import java.io.IOException
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** A long text that is pasted goes with the words as a file, so that what is written to it can still be read. What is long is counted as in the window. */
internal object ChatPasted {
    const val NAME = "Pasted text.txt"
    /** More lines than the field shows at once and then some, */
    const val LINES = 40
    /** or a page of words, in bytes. */
    const val LETTERS = 5_000
    /** So much a message says at most, and quotes together. */
    const val MOST = 1_000_000
    /** So much of it can be words again: a field with more of them would stand still. */
    const val WORDS = 100_000

    fun long(text: CharSequence): Boolean = bytes(text) > LETTERS || lines(text) > LINES

    /** As the computer counts it. */
    fun bytes(text: CharSequence): Int {
        var bytes = 0
        for (letter in text) bytes += if (letter.code < 0x80) 1 else if (letter.code < 0x800 || letter.isSurrogate()) 2 else 3
        return bytes
    }

    /** How many lines it has; the break that ends the last begins none. */
    fun lines(text: CharSequence): Int = maxOf(1, text.count { it == '\n' } + if (text.endsWith('\n')) 0 else 1)

    /** What came into a text: it stands [at] a place there [over] so many letters that it took the place of. */
    class New(val text: String, val at: Int, val over: Int)

    /** What came into [before] at once to make it [now]. */
    fun new(before: CharSequence, now: CharSequence): New {
        val most = minOf(before.length, now.length)
        var front = 0
        while (front < most && before[front] == now[front]) front++
        var end = 0
        while (end < most - front && before[before.length - 1 - end] == now[now.length - 1 - end]) end++
        // No letter of two halves is cut.
        if (front > 0 && now[front - 1].isHighSurrogate()) front--
        if (end > 0 && now[now.length - end].isLowSurrogate()) end--
        return New(now.substring(front, now.length - end), front, before.length - end - front)
    }

    /** What the file of a quote is called that is too much for a message: by the last part of where it is [from]. */
    fun quoteName(from: String): String {
        val short = from.split('/').map { it.trim() }.lastOrNull { it.isNotEmpty() } ?: "a selection"
        return "Quote of ${short.filterNot { it.isISOControl() }.take(60)}.txt"
    }

    /** Keeps [text] in the [folder] of what goes with a message; one that was pasted says its [lines]. */
    suspend fun kept(folder: File, name: String, text: String, lines: Int?): ChatFile = withContext(Dispatchers.IO) {
        val file = File(folder.apply { mkdirs() }, UUID.randomUUID().toString() + "-" + name)
        file.writeText(text)
        ChatFile(name, "text/plain", file.length(), file, pasted = lines)
    }
}

/** How many lines something has. */
@Composable
internal fun linesSaid(lines: Int): String = pluralStringResource(R.plurals.foot_lines, lines, lines)

/** A long text that was pasted, to be read before it is sent, or to be made [words] again. */
@Composable
internal fun PastedSheet(file: ChatFile, words: () -> Unit, leave: () -> Unit) = WholeSheet(t(R.string.foot_pasted), leave, "pasted", about = linesSaid(file.pasted ?: 1)) { go ->
    val parts by produceState(emptyList<RanPart>(), file) {
        value = withContext(Dispatchers.IO) { try { inParts(file.file.readText(), 0) } catch (_: IOException) { emptyList() } }
    }
    LazyColumn(Modifier.fillMaxWidth().weight(1f).testTag("pasted-text"), contentPadding = PaddingValues(horizontal = Measure.margin, vertical = Measure.gap)) {
        items(parts, { it.at }) { part -> SelectionContainer { Text(part.text, Modifier.fillMaxWidth(), color = ink.text, style = Type.code) } }
    }
    if (file.size <= ChatPasted.WORDS) MainAnswer(t(R.string.foot_pasted_words), Modifier.padding(horizontal = Measure.margin, vertical = Measure.gap), "pasted-words") {
        words()
        go()
    }
}
