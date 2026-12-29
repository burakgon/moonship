package com.bgnresearch.moonship

// What stands in a message's words with a name of its own: a file or a folder after an "@", a command or a skill after a "/", what is called by its name with the way to reach it, and what a mark
// stands for. The words are what the agent reads. The window reads them by the same rules (`app/talk/pills.rs`).

/** What a thing in a message's words is. Its sign and its colour go by that. A mark stands for something that goes beside the words. */
internal enum class PieceSort { File, Folder, Skill, Talk, Agent, Computer, Mark,
    /** A key that goes with the message and stands nowhere in it. */
    Key }

/** A thing in the words [from] … [to] of a text, called [name] there. */
internal data class WordPiece(
    val from: Int, val to: Int, val sort: PieceSort, val name: String,
    /** The path of the file or the folder, or the name of the command. */
    val leads: String = "", val line: Int? = null,
    /** What its words call and how that is reached, where it is no file. */
    val reached: Reached? = null,
    /** More letters behind it would make another name of it. */
    val goesOn: Boolean = true)

/** What a message calls by its [name] and says how to reach, alike in every client: the name in curly quotes, and the command that the agent runs for it. [on]: the computer it is on, where that is
 * another than the message's. A conversation has an [agent] and a [session], an agent that can be asked has no session, and a computer has neither. */
internal data class Reached(val name: String, val on: String? = null, val agent: String? = null, val session: String? = null) {
    val sort get() = if (session != null) PieceSort.Talk else if (agent != null) PieceSort.Agent else PieceSort.Computer

    val words: String
        get() {
            val bare = oneLine(name).replace('“', '"').replace('”', '"').ifEmpty { "A conversation" }
            val called = if (bare.length > CALLED) bare.take(CALLED).trimEnd() + "…" else bare
            val on = on?.let { "--on " + if (it.any(Char::isWhitespace)) "'$it'" else it }
            return "“$called” (moonship ${listOfNotNull(on, if (session != null) "chat read $agent:$session" else agent?.let { "ask $it" }).joinToString(" ")})"
        }

    companion object {
        /** So much of a name is said in a message. */
        private const val CALLED = 80
        // One that is called longer than any is written so by nobody but who would hide something in the middle of it.
        private val WORDS = Regex("“([^“”\n]{1,${CALLED + 1}})” \\(moonship (?:--on (?:'([^'\n]+)'|([^\\s')]+)))? ?(?:chat read ([A-Za-z0-9._@-]+):([A-Za-z0-9._@-]+)|ask ([A-Za-z0-9._@-]+))?\\)")

        private fun of(found: MatchResult): Reached? {
            fun part(at: Int) = found.groupValues[at].ifEmpty { null }
            return Reached(found.groupValues[1], part(2) ?: part(3), part(4) ?: part(6), part(5)).takeIf { it.on != null || it.agent != null }
        }

        /** The one that stands in [text] from [at] on, and where it ends. */
        fun at(text: String, at: Int): Pair<Reached, Int>? = WORDS.matchAt(text, at)?.let { found -> of(found)?.let { it to found.range.last + 1 } }

        /** Every one in [text], with where it stands. */
        fun all(text: String): List<Pair<IntRange, Reached>> = if ("” (moonship " !in text) emptyList() else WORDS.findAll(text).mapNotNull { found -> of(found)?.let { found.range to it } }.toList()
    }
}

/** How a message names the file or the folder at [path]: in quotes where the path has a blank. */
internal fun namedAt(path: String) = if (path.any(Char::isWhitespace)) "@\"$path\"" else "@$path"

/** What the words of a message may name, as far as that is known: the [files] and folders, by their ways from the [folder] the agent works in; its [commands] by their names with the "/", each with
 * whether it can be named within a message too; and the [marks] that stand for what goes beside the words. */
internal class PieceNames(private val files: NamedFiles?, private val folder: String, private val commands: Map<String, Boolean>, private val marks: List<String>,
    /** The last letters of each key by its name, as far as somebody told them. */
    private val keys: Map<String, String> = emptyMap()) {
    private var last: Pair<String, List<WordPiece>>? = null

    fun with(keys: Map<String, String>) = PieceNames(files, folder, commands, marks, keys)

    /** Those in [text] in their order: none across the end of a line, and none in code. */
    fun pieces(text: String): List<WordPiece> {
        last?.let { (of, all) -> if (of == text) return all }
        return find(text).also { last = text to it }
    }

    private fun find(text: String): List<WordPiece> {
        if (text.length > LONGEST || text.none { it in SIGNS }) return emptyList()
        val found = ArrayList<WordPiece>()
        FieldLists.lines(text) { from, to, code ->
            if (!code) for (words in outsideTicks(text, from, to)) {
                var at = words.first
                while (at <= words.last) {
                    val begins = text[at] == KeyPlace.OPENS || text[at] in SIGNS && (at == 0 || text[at - 1].let { it.isWhitespace() || it in OPENS })
                    val one = if (begins) begins(text, at, words.last + 1) else null
                    if (one != null) found += one
                    at = one?.to ?: (at + 1)
                }
            }
            true
        }
        return apart(found)
    }

    /** The one that begins [at] a place of a line that ends at [end]. */
    private fun begins(text: String, at: Int, end: Int): WordPiece? = when (text[at]) {
        '@' -> file(text, at, end)
        KeyPlace.OPENS -> KeyPlace.at(text, at)?.takeIf { it.second <= end }?.let { (name, to) -> WordPiece(at, to, PieceSort.Key, keys[name].orEmpty().let { if (it.isEmpty()) name else "$name •••• $it" }, name, goesOn = false) }
        '/' -> command(text, at, end)
        '[' -> marks.firstOrNull { text.startsWith(it, at) && at + it.length <= end }?.let { WordPiece(at, at + it.length, PieceSort.Mark, it.removeSurrounding("[", "]"), goesOn = false) }
        else -> Reached.at(text, at)?.takeIf { it.second <= end }?.let { (one, to) -> WordPiece(at, to, one.sort, one.name, reached = one, goesOn = false) }
    }

    private fun file(text: String, at: Int, end: Int): WordPiece? {
        if (files == null) return null
        val from = at + 1
        // Its path has a blank in it.
        if (from < end && text[from] == '"') {
            val to = text.indexOf('"', from + 1).takeIf { it in from + 2 until end } ?: return null
            return named(text.substring(from + 1, to))?.copy(from = at, to = to + 1, goesOn = false)
        }
        var to = from
        while (to < end && !text[to].isWhitespace()) to++
        while (to > from) {
            named(text.substring(from, to))?.let { return it.copy(from = at, to = to) }
            // What ends a sentence behind it is none of it.
            if (text[to - 1] !in ENDS) return null
            to--
        }
        return null
    }

    /** The file or the folder of this [name], with the lines behind it: ":12", ":12-30", "#L12-30". */
    private fun named(name: String): WordPiece? {
        val files = files ?: return null
        fun way(name: String) = if (folder.isNotEmpty() && name.startsWith("$folder/")) name.substring(folder.length + 1) else name.removePrefix("./")
        val whole = way(name)
        val isFolder = files.holds(whole)
        if (isFolder != null) return WordPiece(0, 0, if (isFolder) PieceSort.Folder else PieceSort.File, last(whole), whole)
        val lines = LINES.find(name) ?: return null
        val bare = way(name.take(lines.range.first))
        if (files.holds(bare) != false) return null
        return WordPiece(0, 0, PieceSort.File, last(bare) + lines.value, bare, lines.value.dropWhile { it !in '0'..'9' }.takeWhile { it in '0'..'9' }.toIntOrNull())
    }

    private fun command(text: String, at: Int, end: Int): WordPiece? {
        var to = at + 1
        while (to < end && (text[to].isLetterOrDigit() || text[to] in "-_:.")) to++
        // What goes on behind it, as a path does, is no name of one.
        if (to < end && text[to] == '/') return null
        val word = text.substring(at, to)
        val first = text.substring(0, at).isBlank()
        val name = listOf(word, word.trimEnd('.', ':')).firstOrNull { name -> commands[name].let { within -> within == true || within != null && first } } ?: return null
        return WordPiece(at, at + name.length, PieceSort.Skill, name, name)
    }

    /** Files of one name are called with the folder each is in too, as far as it takes to tell them apart. */
    private fun apart(all: List<WordPiece>): List<WordPiece> {
        val files = all.filter { it.sort == PieceSort.File || it.sort == PieceSort.Folder }
        if (files.size < 2 || files.size > TOLD_APART) return all
        return all.map { one ->
            if (one.sort != PieceSort.File && one.sort != PieceSort.Folder) return@map one
            val others = files.filter { it.leads != one.leads }
            val most = one.leads.trimEnd('/').count { it == '/' } + 1
            val parts = (1 until most).firstOrNull { parts -> others.none { last(it.leads, parts) == last(one.leads, parts) } } ?: most
            if (parts == 1) one else one.copy(name = last(one.leads, parts) + one.name.removePrefix(last(one.leads)))
        }
    }

    companion object {
        val None = PieceNames(null, "", emptyMap(), emptyList())
        /** A text longer than this is not looked through, and no more than so many files of one are told apart. */
        private const val LONGEST = 100_000
        private const val TOLD_APART = 64
        private const val SIGNS = "@/“[⟦"
        /** What may stand before the sign of a name, but for a blank, and behind a name without being of it. */
        const val OPENS = "([{\"'“‘«"
        private const val ENDS = ",.;:!?)]}\"'”’»…"
        private val LINES = Regex("(?::\\d+(?:[-:]\\d+)?|#L\\d+(?:-L?\\d+)?)$")

        /** The last [parts] of a path; a folder's with its "/". */
        private fun last(path: String, parts: Int = 1): String {
            var from = path.trimEnd('/').length
            repeat(parts) { from = path.lastIndexOf('/', from - 1).also { if (it < 0) return path } }
            return path.substring(from + 1)
        }

        /** The parts of the line [from] … [to] that do not stand between two rows of as many ticks. */
        private fun outsideTicks(text: String, from: Int, to: Int): List<IntRange> {
            val words = ArrayList<IntRange>()
            fun tick(at: Int) = text.indexOf('`', at).takeIf { it in from until to }
            fun row(at: Int): Int {
                var end = at
                while (end < to && text[end] == '`') end++
                return end - at
            }
            var start = from
            var at = from
            while (true) {
                val opens = tick(at) ?: break
                val long = row(opens)
                var next = tick(opens + long)
                while (next != null && row(next) != long) next = tick(next + row(next))
                at = opens + long
                if (next == null) continue
                if (opens > start) words += start until opens
                at = next + long
                start = at
            }
            if (to > start) words += start until to
            return words
        }
    }
}
