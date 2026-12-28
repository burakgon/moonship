package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type

// A key that somebody pasted among the words of a message (0.53): in its place stands its name between two signs, and the key itself goes beside the message to the computer alone.

internal object KeyPlace {
    const val OPENS = '⟦'
    private const val CLOSES = '⟧'
    private val PLACE = Regex("$OPENS([A-Za-z_][A-Za-z0-9_]{0,63})$CLOSES")

    fun of(name: String) = "$OPENS$name$CLOSES"

    /** The name of the key whose place begins [at] there, and where that ends. */
    fun at(text: String, at: Int): Pair<String, Int>? = PLACE.matchAt(text, at)?.let { it.groupValues[1] to it.range.last + 1 }

    /** The names of those that have a place in [text], each once. */
    fun names(text: String): List<String> = if (OPENS !in text) emptyList() else PLACE.findAll(text).map { it.groupValues[1] }.distinct().toList()

    /** [text] as it is read: each key by its name, as code where [marked] and nothing else on that line is code. */
    fun named(text: String, marked: Boolean = false): String {
        if (OPENS !in text) return text
        return text.lines().joinToString("\n") { line -> PLACE.replace(line) { if (marked && '`' !in line) "`${it.groupValues[1]}`" else it.groupValues[1] } }
    }
}

/** The most keys that go with one message. */
private const val MOST_KEYS = 8

/** The name [key] gets among those that are [there] in the message: its own, or with a number behind it where another key has that. Null where no more go along. */
internal fun keyName(key: KeyForms.Found, there: List<String>, value: (String) -> String?): String? {
    val free = (sequenceOf(key.name) + (2..MOST_KEYS + 1).asSequence().map { "${key.name}_$it" }).first { it !in there || value(it) == key.value }
    return free.takeIf { it in there || there.size < MOST_KEYS && it.length <= 64 }
}

/** A key in the field that this phone does not have: it can be given here again, for this message alone. */
@Composable
internal fun KeyAgain(room: ChatRoom) {
    val name = room.writing.asksKey ?: return
    val value = remember(name) { TextFieldState() }
    val close = { room.writing.asksKey = null }
    AlertDialog(onDismissRequest = close, modifier = Modifier.testTag("key-again"), title = { Text(name) }, text = {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            NameText(t(if (room.writing.hasKey(name)) R.string.key_is_here else R.string.key_not_here), color = ink.muted, style = Type.second)
            Secret(value, t(R.string.secret_hint), Modifier.testTag("key-again-field"))
        }
    }, confirmButton = {
        TextButton({ room.writing.givesKey(name, value.text.toString().trim()); close() }, Modifier.testTag("key-again-save"), enabled = value.text.isNotBlank()) { Text(t(R.string.key_use)) }
    }, dismissButton = { TextButton(close) { Text(t(R.string.cancel)) } })
}
