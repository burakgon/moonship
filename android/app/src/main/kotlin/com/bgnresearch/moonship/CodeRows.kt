package com.bgnresearch.moonship

import android.content.ClipData
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.Clipboard
import androidx.compose.ui.platform.LocalClipboard

// Code whose long lines go on in the next row, instead of beyond an edge.

/** A blank at which no row ends. */
internal const val TIED = '\u00a0'

/** [code] with the blanks at the beginning of each line held to the word after them. A row ends at a blank where it can: those before a word that is longer than the rest of the row would
 * have a row of their own, with nothing in it. As long as it was, letter for letter. */
internal fun held(code: String): String {
    if (' ' !in code) return code
    val out = StringBuilder(code)
    var from = 0
    while (from < code.length) {
        val end = code.indexOf('\n', from).let { if (it < 0) code.length else it }
        var word = from
        while (word < end && code[word] == ' ') word++
        // Of a line of blanks alone nothing is held to anything.
        if (word < end) for (at in from until word) out.setCharAt(at, TIED)
        from = end + 1
    }
    return out.toString()
}

/** Code that one marks and copies: as it was written. */
@Composable
internal fun CodeSelection(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val own = LocalClipboard.current
    val board = remember(own) {
        object : Clipboard by own {
            override suspend fun setClipEntry(clipEntry: ClipEntry?) = own.setClipEntry(clipEntry?.let(::written))
        }
    }
    CompositionLocalProvider(LocalClipboard provides board) { SelectionContainer(modifier, content) }
}

private fun written(entry: ClipEntry): ClipEntry {
    val words = entry.clipData.takeIf { it.itemCount == 1 }?.getItemAt(0)?.text ?: return entry
    return ClipEntry(ClipData.newPlainText(entry.clipData.description.label, words.toString().replace(TIED, ' ')))
}
