package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatNow

/** The fixed words the engine sends in a chat ("Run this command?", "Allow", "Edited", "It was not sent."), in the
 * phone's language, from `engine-words.tsv`: English, a tab, the translation; `%s` a place filled in, and where a key has
 * two or more, `%1$s`, `%2$s`, … in the order the English says them, which the translation may turn round. What is not in
 * the table stays as it came. */
internal class EngineWords(table: String) {
    /** A key with its places: its words with a place between each two, and the translation with its places marked. */
    private class Placed(val key: Regex, val said: String, val places: Int, val words: Int = 0) {
        /** The translation with each place filled by what [found] took there, as [told] says it. */
        fun fill(found: MatchResult, told: (String) -> String = { it }): String {
            if (places == 1) return said.replace("%s", told(found.groupValues[1]))
            return PLACE.replace(said) { place -> found.groupValues.getOrNull(place.groupValues[1].toInt())?.let(told) ?: place.value }
        }
    }

    private val whole = HashMap<String, String>()
    private val placed = ArrayList<Placed>()
    /** The keys with a place that are more than one sentence: "%s was not started. Its folder is not trusted." */
    private val across = ArrayList<Placed>()
    /** Who made a task, in the computer's three forms: said only where a maker stands, as a place of
     * another key or by [maker], never as a sentence of its own ("Codex in Terminal 3 is working. …" is not a maker). */
    private val makers = ArrayList<Placed>()
    private var anyTerminal: String? = null
    /** "%s sent this.": its place is a sender, said by [sender] (0.29). */
    private var sentThis: Placed? = null
    /** "Recap: %s": its place is the agent's own words. */
    private var recap: Placed? = null
    /** "Run the tests and 2 more". */
    private var others: Placed? = null

    init {
        for (line in table.lineSequence()) {
            if (line.isBlank() || line.startsWith('#')) continue
            val tab = line.indexOf('\t')
            if (tab <= 0) continue
            val english = line.substring(0, tab)
            val said = line.substring(tab + 1).trimEnd('\r')
            if (said.isEmpty()) continue
            val key = read(english, said) ?: continue
            if (english in MAKERS) {
                if (key.places == 0) anyTerminal = said else makers += key
                continue
            }
            if (english == SENT_THIS) sentThis = key
            if (english == RECAP) recap = key
            if (english == OTHERS) others = key
            if (key.places == 0) whole[english] = said
            else {
                placed += key
                // A place can begin the next one: "%1$s was added. %2$s has it from the next message on."
                if (BREAK.containsMatchIn(english.replace(ANY, "A"))) across += key
            }
        }
        // The most words first: "Searching the web for %s" before "Searching %s", "It did not start (%s)." before
        // "%1$s did not start (%2$s).".
        placed.sortByDescending { it.words }
        across.sortByDescending { it.words }
        makers.sortByDescending { it.words }
    }

    /** A maker as the computer names it ("A program in Terminal 24", "Codex in Terminal 3", "A program in a Terminal",
     * its first letter small as "Made by" goes on), in the table's language; null for anything else. Where [older], a
     * Terminal alone, as a task's maker was named before 0.29, is a program in it. */
    fun maker(by: String, older: Boolean = false): String? {
        val named = by.replaceFirstChar { it.uppercase() }.let { if (older && it.startsWith("Terminal ")) "A program in $it" else it }
        if (named == MAKERS[2]) return anyTerminal
        for (key in makers) {
            val found = key.key.matchEntire(named) ?: continue
            val number = found.groupValues.last()
            val agent = if (key.places == 2) found.groupValues[1] else "a"
            if (number.isEmpty() || !number.all(Char::isDigit) || agent.length > 40 || agent.any { it == '.' || it.isISOControl() }) return null
            return key.fill(found)
        }
        return null
    }

    /** Who sent a message the person did not write, as the computer names it (`chat::sender`: "Pull requests", "Scheduled
     * task “Nightly”", "A program in a Terminal", "Terminal 2", "Moonship", a computer's own name), in the table's language;
     * a name the table does not know stays as it came. */
    fun sender(name: String): String = maker(name) ?: say(name)

    /** [text] in the table's language, or as it came. A reason in it that is a sentence of the table is said too
     * ("…, so it cannot be taken back: Git could not keep the files."). */
    fun say(text: String): String {
        if (text.isEmpty()) return text
        whole[text]?.let { return it }
        asked(text)?.let { return it }
        for (key in placed) {
            val found = key.key.matchEntire(text) ?: continue
            // A sender inside a sentence: "Bunu bir Terminal’deki bir program gönderdi."
            if (key === sentThis) return key.fill(found) { place -> sender(place).let { if (it.startsWith("Bir ")) "b" + it.substring(1) else it } }
            return key.fill(found) { place -> maker(place) ?: place.takeIf { it.endsWith('.') }?.let(whole::get) ?: place }
        }
        return text
    }

    /** What an agent asks for with why, as its computer tells that in one line: "It needs the network · Run npm ci?", or the question first where it says
     * itself what it is about. Each of the two as the table says it; null for any other line, and where the question is none of the table's. */
    private fun asked(text: String): String? {
        fun question(words: String) = if (words.endsWith('?')) say(words).takeIf { it != words } else null
        var at = text.indexOf(APART)
        while (at >= 0) {
            val first = text.substring(0, at)
            val last = text.substring(at + APART.length)
            question(last)?.let { return sentences(first) + APART + it }
            question(first)?.let { return it + APART + sentences(last) }
            at = text.indexOf(APART, at + APART.length)
        }
        return null
    }

    /** What the agent says a conversation stands at ("Recap: …"): its own words as they are, though one of them may be a sentence of the table, behind the
     * table's word for that. */
    fun recap(text: String): String = recap?.let { key -> key.key.matchEntire(text)?.let { found -> key.fill(found) { it } } } ?: text

    /** What the agent does now, as its chat tells it in one line (0.48). Of a [step] the agent's own words for that stay as they are; else it is the step's
     * title and what that is done to, as its row has them. How many more go on beside it comes last. */
    fun now(text: String, step: ChatItem?): String {
        val own = step?.about.orEmpty()
        if (own.startsWith(text)) return text
        val beside = others?.key?.matchEntire(text)
        val words = beside?.groupValues?.get(1) ?: text
        val told = when {
            own.isNotEmpty() -> words
            step?.kind == "step" -> listOf(step(step.title, step.json.optString("verb"), step.state), step.acted.lineSequence().first()).filter { it.isNotEmpty() }.joinToString(": ")
            // Of a stop that is not heard it says two sentences (0.49).
            else -> say(words).let { if (it == words) sentences(words) else it }
        }
        return if (beside == null) told else others!!.fill(beside) { if (it == words) told else it }
    }

    /** Words of more than one line, each said on its own: one of the engine's may stand under the agent's. */
    fun lines(text: String): String = text.split('\n').joinToString("\n", transform = ::say)

    /** A note of the engine's, made of several sentences ("Went back to before “Fix it”. The files were taken back too."):
     * as the table says it whole where it can, else each sentence on its own, where a key of one sentence never takes in
     * the next, and what follows one as a whole again where the table has that. One of several lines ("Claude Code did not
     * start (exit 1).", under it "Send Again to try once more.") is said line by line, or as one where no line of it is
     * known by itself. What is said of one of several repositories begins with its name ("server: No space left on the disk.
     * Nothing was made."). What the table does not know stays as it came. */
    fun sentences(text: String): String {
        whole[text]?.let { return it }
        if ('\n' in text) {
            val told = text.split('\n').joinToString("\n", transform = ::sentences)
            return if (told == text) say(text) else told
        }
        asked(text)?.let { return it }
        val parts = text.split(BREAK)
        if (parts.size > 1) together(text)?.let { return it }
        // Where a row has the words before the colon they are no name: "server could not be taken back: …"
        if (say(parts[0]) == parts[0]) NAMED.matchEntire(text)?.takeIf { ". " !in it.groupValues[1] }?.let { found ->
            val why = found.groupValues[2]
            val told = sentences(why)
            if (told != why) return found.groupValues[1] + told
        }
        if (parts.size == 1) return say(text)
        val told = StringBuilder()
        var from = 0
        for ((at, part) in parts.withIndex()) {
            val lead = part.takeWhile { it == ' ' }
            told.append(lead)
            val rest = text.substring(from + lead.length)
            if (at in 1 until parts.lastIndex) (whole[rest] ?: together(rest))?.let { return told.append(it).toString() }
            told.append(say(part.substring(lead.length)))
            from += part.length
        }
        return told.toString()
    }

    /** Several sentences that are one key with a place in the table; null for any others. */
    private fun together(text: String) = across.firstNotNullOfOrNull { key -> key.key.matchEntire(text)?.let { key.fill(it) } }

    /** A step's title: as the table says it, else by its verb and state, else as it came. */
    fun step(title: String, verb: String, state: String): String {
        val told = say(title)
        if (title.isNotEmpty() && told != title) return told
        // One refused, failed or stopped keeps its title as told: a verb's done words would say it ran ("Not run", 0.29).
        if (title.isNotEmpty() && state in setOf("refused", "failed", "stopped")) return title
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
        /** What stands between why an agent asks and what for. */
        private const val APART = " · "
        /** Where one sentence ends and the next begins: after its stop, before the spaces and a capital, a digit or a quote. */
        private val BREAK = Regex("(?<=[.!?])(?= +[\\p{Lu}\\d“\"])")
        /** A name and what is said of it: "server: No space left on the disk." */
        private val NAMED = Regex("([^:\\n]{1,100}: )([\\p{Lu}\\d“].*)", RegexOption.DOT_MATCHES_ALL)
        /** A place of a key of two or more: `%1$s`. */
        private val PLACE = Regex("%(\\d)\\\$s")
        /** A place of any key. */
        private val ANY = Regex("%(\\d\\\$)?s")
        private val NONE = Regex("")
        /** The computer's three forms of a maker (`tasks::caller`), as the table's keys. */
        private val MAKERS = listOf("%1\$s in Terminal %2\$s", "A program in Terminal %s", "A program in a Terminal")
        /** The note over a message the person did not write (`chat::sent_by`). */
        private const val SENT_THIS = "%s sent this."
        /** What the agent says a conversation stands at (0.48). */
        private const val RECAP = "Recap: %s"
        /** What the agent does now, and how many things more (0.48). */
        private const val OTHERS = "%1\$s and %2\$s more"

        /** A row of the table as the reader takes it: none of no place, one `%s`, or `%1$s` … `%n$s` in order, each once in
         * its translation; any other is not read, and its sentence stays as it came. */
        private fun read(english: String, said: String): Placed? {
            val plain = english.split("%s")
            if (plain.size > 2) return null
            if (plain.size == 2) {
                if (PLACE.containsMatchIn(english) || said.split("%s").size != 2 || PLACE.containsMatchIn(said)) return null
                return Placed(Regex(Regex.escape(plain[0]) + "(.+)" + Regex.escape(plain[1]), RegexOption.DOT_MATCHES_ALL), said, 1,
                    plain[0].length + plain[1].length)
            }
            val places = PLACE.findAll(english).map { it.groupValues[1].toInt() }.toList()
            if (places.isEmpty()) return if (PLACE.containsMatchIn(said) || "%s" in said) null else Placed(NONE, said, 0)
            if (places.size < 2 || places != (1..places.size).toList() || "%s" in said) return null
            val told = PLACE.findAll(said).map { it.groupValues[1].toInt() }.toList()
            if (told.sorted() != places) return null
            val words = PLACE.split(english)
            val pattern = buildString {
                for ((at, part) in words.withIndex()) {
                    append(Regex.escape(part))
                    if (at < places.size) append(if (at == places.size - 1) "(.+)" else "(.+?)")
                }
            }
            return Placed(Regex(pattern, RegexOption.DOT_MATCHES_ALL), said, places.size, words.sumOf { it.length })
        }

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

/** The words of a computer in the phone's language; none where that is the computer's own. */
@Composable
internal fun saidThere(): EngineWords? = EngineWords.of(LocalContext.current, LocalConfiguration.current.locales[0].language)

/** A step's title in the phone's language. */
@Composable
internal fun saidStep(title: String, verb: String, state: String): String {
    val language = LocalConfiguration.current.locales[0].language
    if (language != "tr") return title.ifEmpty { verb }
    return EngineWords.of(LocalContext.current, language)?.step(title, verb, state) ?: title.ifEmpty { verb }
}

/** Who sent a message, as the computer names it, in the phone's language. */
@Composable
internal fun saidSender(name: String): String {
    val language = LocalConfiguration.current.locales[0].language
    if (language != "tr" || name.isEmpty()) return name
    return EngineWords.of(LocalContext.current, language)?.sender(name) ?: name
}

/** An engine's fixed words in the phone's language. */
@Composable
internal fun said(text: String): String {
    val language = LocalConfiguration.current.locales[0].language
    if (language != "tr" || text.isEmpty()) return text
    return EngineWords.of(LocalContext.current, language)?.say(text) ?: text
}

/** What the agent does now, in the phone's language: [step] is the one it speaks of. */
@Composable
internal fun saidNow(now: ChatNow, step: ChatItem?): String = saidNow(now.text, step)

/** The same of what a sub-agent does, whose own steps nobody knows. */
@Composable
internal fun saidNow(text: String, step: ChatItem? = null): String = saidThere()?.now(text, step) ?: text

/** A note of the engine's in the phone's language, sentence by sentence where the whole is not in the table. */
@Composable
internal fun saidSentences(text: String): String {
    val language = LocalConfiguration.current.locales[0].language
    if (language != "tr" || text.isEmpty()) return text
    return EngineWords.of(LocalContext.current, language)?.sentences(text) ?: text
}

/** Why a card asks, line by line: the agent's own words, and the engine's under them. */
@Composable
internal fun saidLines(text: String): String {
    val language = LocalConfiguration.current.locales[0].language
    if (language != "tr" || text.isEmpty()) return text
    return EngineWords.of(LocalContext.current, language)?.lines(text) ?: text
}
