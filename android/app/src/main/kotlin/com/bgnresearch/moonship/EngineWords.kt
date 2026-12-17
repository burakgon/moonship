package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext

/** The fixed words the engine sends in a chat ("Run this command?", "Allow", "Edited", "It was not sent."), in the
 * phone's language, from `engine-words.tsv`: English, a tab, the translation; `%s` a place filled in. Whole sentences
 * and those with one place; what is not in the table stays as it came. */
internal class EngineWords(table: String) {
    private val whole = HashMap<String, String>()
    private val placed = ArrayList<Pair<Regex, String>>()

    init {
        for (line in table.lineSequence()) {
            if (line.isBlank() || line.startsWith('#')) continue
            val tab = line.indexOf('\t')
            if (tab <= 0) continue
            val english = line.substring(0, tab)
            val said = line.substring(tab + 1).trimEnd('\r')
            if (said.isEmpty()) continue
            val parts = english.split("%s")
            if (parts.size == 1) whole[english] = said
            else if (parts.size == 2) placed += Regex(Regex.escape(parts[0]) + "(.+)" + Regex.escape(parts[1]), RegexOption.DOT_MATCHES_ALL) to said
        }
        // The longest first: "Searching the web for %s" before "Searching %s".
        placed.sortByDescending { it.first.pattern.length }
    }

    /** [text] in the table's language, or as it came. */
    fun say(text: String): String {
        if (text.isEmpty()) return text
        whole[text]?.let { return it }
        for ((english, said) in placed) {
            val found = english.matchEntire(text) ?: continue
            return said.replace("%s", found.groupValues[1])
        }
        return text
    }

    /** Words of more than one line, each said on its own: one of the engine's may stand under the agent's. */
    fun lines(text: String): String = text.split('\n').joinToString("\n", transform = ::say)

    /** A step's title: as the table says it, else by its verb and state, else as it came. */
    fun step(title: String, verb: String, state: String): String {
        val told = say(title)
        if (title.isNotEmpty() && told != title) return told
        val english = when (verb) {
            "read" -> "Reading" to "Read"
            "edit" -> "Editing" to "Edited"
            "run" -> "Running" to "Ran"
            "search" -> "Searching" to "Searched"
            "fetch" -> "Fetching" to "Fetched"
            "agent" -> "Asking a sub-agent" to "Asked a sub-agent"
            "tool" -> "Using" to "Used"
            else -> return title.ifEmpty { verb }
        }.let { if (state == "doing") it.first else it.second }
        val byVerb = say(english)
        return if (byVerb != english) byVerb else title.ifEmpty { english }
    }

    companion object {
        @Volatile private var turkish: EngineWords? = null

        /** The table for the phone's language: Turkish has one, English needs none. */
        fun of(context: Context, language: String): EngineWords? {
            if (language != "tr") return null
            return turkish ?: synchronized(this) {
                turkish ?: EngineWords(context.resources.openRawResource(R.raw.engine_words).use { it.readBytes().decodeToString() })
                    .also { turkish = it }
            }
        }
    }
}

/** A step's title in the phone's language. */
@Composable
internal fun saidStep(title: String, verb: String, state: String): String {
    val language = LocalConfiguration.current.locales[0].language
    if (language != "tr") return title.ifEmpty { verb }
    return EngineWords.of(LocalContext.current, language)?.step(title, verb, state) ?: title.ifEmpty { verb }
}

/** An engine's fixed words in the phone's language. */
@Composable
internal fun said(text: String): String {
    val language = LocalConfiguration.current.locales[0].language
    if (language != "tr" || text.isEmpty()) return text
    return EngineWords.of(LocalContext.current, language)?.say(text) ?: text
}

/** Why a card asks, line by line: the agent's own words, and the engine's under them. */
@Composable
internal fun saidLines(text: String): String {
    val language = LocalConfiguration.current.locales[0].language
    if (language != "tr" || text.isEmpty()) return text
    return EngineWords.of(LocalContext.current, language)?.lines(text) ?: text
}
