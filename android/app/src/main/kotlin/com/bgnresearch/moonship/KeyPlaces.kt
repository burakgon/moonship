package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type
import java.util.UUID

// A key that somebody pasted among the words of a message (0.53): in its place stands its name between two signs, and the key itself goes beside the message to the computer alone.

internal object KeyPlace {
    const val OPENS = '⟦'
    const val CLOSES = '⟧'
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

/** The keys whose places stand in a field, as far as this phone was given them, for as long as the app runs: they are in no draft, and nothing that is written down says them. */
@Stable
internal class PastedKeys {
    /** The last letters of each, by its name. */
    val tails = mutableStateMapOf<String, String>()
    private val values = HashMap<String, String>()
    /** Those that a person had stand among the words as they are. */
    private val plain = HashSet<String>()
    /** The one that a person is asked for. */
    var asks by mutableStateOf<String?>(null)
    /** What the computer knows those of a start by (0.54): another for each start. */
    var token: String = fresh()
        private set

    fun has(name: String) = name in values
    fun value(name: String): String? = values[name]
    fun gives(name: String, value: String) {
        if (value.isEmpty()) return
        values[name] = value
        // Of one so short its end would tell it.
        tails[name] = if (value.length < 16) "" else value.takeLast(4)
    }

    /** The place of the key that was [pasted] among words with those of [there]; it is kept here. Null where it is none, or no more go along. */
    fun place(pasted: String, there: List<String>): String? {
        if (pasted.length < KeyForms.LEAST) return null
        val key = KeyForms.key(pasted)?.takeIf { it.value !in plain } ?: return null
        val name = keyName(key, there) { values[it] } ?: return null
        gives(name, key.value)
        return KeyPlace.of(name)
    }

    /** The key itself stands among the words of [field], as any other. */
    fun asWords(name: String, field: TextFieldState) {
        val value = values.remove(name) ?: return
        plain += value
        put(name, value, field)
    }

    fun remove(name: String, field: TextFieldState) {
        values -= name
        put(name, "", field)
    }

    private fun put(name: String, words: String, field: TextFieldState) = field.edit {
        val place = KeyPlace.of(name)
        while (true) {
            val at = asCharSequence().toString().indexOf(place)
            if (at < 0) break
            replace(at, at + place.length, words)
        }
    }

    /** They went with a start: here stay those that [words] name still. */
    fun went(words: String) {
        val here = KeyPlace.names(words)
        values.keys.retainAll(here.toSet())
        token = fresh()
    }

    private fun fresh() = UUID.randomUUID().toString().replace("-", "")
    override fun toString() = "PastedKeys(${values.keys})"
}

/** The keys of a start, and what its computer knows them by. */
internal class StartKeys private constructor(val token: String, val all: Map<String, String>) {
    /** [words] as they go to the computer: the place of each says the start's, too. */
    fun handed(words: String): String = all.keys.fold(words) { said, name -> said.replace(KeyPlace.of(name), "${KeyPlace.OPENS}$name:$token${KeyPlace.CLOSES}") }
    override fun toString() = "StartKeys(${all.keys})"

    companion object {
        fun of(words: String, keys: PastedKeys): StartKeys? =
            KeyPlace.names(words).mapNotNull { name -> keys.value(name)?.let { name to it } }.toMap().ifEmpty { null }?.let { StartKeys(keys.token, it) }
    }
}

/** A key in a [field]: one that this phone does not have can be given here again, for this message alone; and any can stand among the words after all, or go. */
@Composable
internal fun KeyAgain(keys: PastedKeys, field: TextFieldState) {
    val name = keys.asks ?: return
    val value = remember(name) { TextFieldState() }
    val close = { keys.asks = null }
    AlertDialog(onDismissRequest = close, modifier = Modifier.testTag("key-again"), title = { Text(name) }, text = {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            NameText(t(if (keys.has(name)) R.string.key_is_here else R.string.key_not_here), color = ink.muted, style = Type.second)
            Secret(value, t(R.string.secret_hint), Modifier.testTag("key-again-field"))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
                if (keys.has(name)) WordButton(t(R.string.key_as_words), "key-as-words") { close(); keys.asWords(name, field) }
                WordButton(t(R.string.remove), "key-remove") { close(); keys.remove(name, field) }
            }
        }
    }, confirmButton = {
        TextButton({ keys.gives(name, value.text.toString().trim()); close() }, Modifier.testTag("key-again-save"), enabled = value.text.isNotBlank()) { Text(t(R.string.key_use)) }
    }, dismissButton = { TextButton(close) { Text(t(R.string.cancel)) } })
}
