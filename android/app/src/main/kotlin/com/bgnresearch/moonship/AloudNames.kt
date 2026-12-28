package com.bgnresearch.moonship

import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import java.util.Locale

/** What is said in place of something shown: `{a}` and `{b}` stand for what it names. The table is that of `crates/moonship/tests/aloud/cases.json`. */
internal class AloudWords(
    val code: String, val lineOfCode: String, val diagram: String, val formula: String, val line: String, val lines: String, val pull: String, val merge: String, val issue: String, val commit: String,
    /** Of an address: a file in a repository, and a repository at a site. */
    val within: String, val site: String,
    /** The arrows of a keyboard: up, down, left, right. */
    val arrows: List<String>,
) {
    companion object {
        private val ENGLISH = AloudWords("Code, {a} lines", "Code, 1 line", "Diagram", "formula", "line {a}", "lines {a} to {b}", "{a} pull request {b}", "{a} merge request {b}", "{a} issue {b}", "{a} commit {b}",
            "{a} in {b}", "{a} on {b}", listOf("Up", "Down", "Left", "Right"))
        private val TURKISH = AloudWords("Kod, {a} satır", "Kod, 1 satır", "Diyagram", "formül", "satır {a}", "satır {a} ile {b} arası", "{a} pull request {b}", "{a} merge request {b}", "{a} issue {b}", "{a} commit {b}",
            "{b} içindeki {a}", "{b}’daki {a}", listOf("Yukarı", "Aşağı", "Sol", "Sağ"))

        /** In the [language] of the answer: in English where it has none of its own here. */
        fun of(language: String?) = if (language == "tr") TURKISH else ENGLISH
    }
}

/** Which language words are in, for the voice that reads them: by the script of their letters, or by the small words of the languages of Latin letters that voices are most asked for. */
internal object AloudLanguages {
    /** The small words of a language; those that hardly another has first, which count twice. */
    private class Small(val language: String, own: String, shared: String) {
        val own = own.split(' ').toSet()
        val shared = shared.split(' ').toSet()
    }

    private val SMALL = listOf(
        Small("en", "the and are this that with for it was were be not you now from have has will which when all their your should would", "is to of in on a an as by or at can no me do so"),
        Small("tr", "ve bir bu için ile değil olarak gibi daha çok ama yok sonra şimdi kadar artık ise her şu bunu bunun olan oldu yeni içinde üzerinde", "de da mi ne ki var hem o en son iki"),
        Small("de", "und der das ist nicht ein eine einen mit auf für werden wird wurde auch sich noch oder jetzt von dem zum zur", "die den des im zu so an in es"),
        Small("fr", "les est et une dans qui pas sur avec sont cette du au aux ce mais ou nous vous", "le la un des que pour plus par en on ne se"),
        Small("es", "el los las una está son pero como más ya también del al ahora hay", "la un que para por con es y se no en de lo"),
        Small("it", "il che di è non sono della dei delle gli nel nella alla più anche questo questa ora", "per una un con del si la le e come i"),
        Small("pt", "não os um uma são está também ao dos das em foi mais ou isso agora pelo pela", "o a as que para com do da no na e por se"),
        Small("nl", "het een van niet voor met zijn wordt dat ook nog aan naar deze maar", "de en is op te in er om bij of was"),
    )
    /** The letters of Turkish that English and its neighbours do not have. */
    private const val TURKISH = "ığşİĞŞ"

    private fun scores(text: String): IntArray {
        val scores = IntArray(SMALL.size)
        var at = 0
        while (at < text.length) {
            if (!text[at].isLetter()) { at++; continue }
            val from = at
            while (at < text.length && text[at].isLetter()) at++
            val word = text.substring(from, at)
            val small = word.replace('İ', 'i').lowercase(Locale.ROOT)
            SMALL.forEachIndexed { n, one ->
                if (small in one.own || one.language == "tr" && word.any { it in TURKISH }) scores[n] += 2 else if (small in one.shared) scores[n]++
            }
        }
        return scores
    }

    /** The language that all of [text] is written in by its letters: of those with a script of their own. */
    private fun byScript(text: String): String? {
        var latin = 0
        val counts = IntArray(10)
        for (c in text) if (c.isLetter()) when (c) {
            in '\u3040'..'\u30ff' -> counts[0]++
            in '\u1100'..'\u11ff', in '\uac00'..'\ud7af' -> counts[1]++
            in '\u4e00'..'\u9fff', in '\u3400'..'\u4dbf' -> counts[2]++
            in '\u0600'..'\u06ff', in '\u0750'..'\u077f' -> counts[3]++
            in '\u0590'..'\u05ff' -> counts[4]++
            in '\u0400'..'\u04ff' -> counts[5]++
            in '\u0370'..'\u03ff', in '\u1f00'..'\u1fff' -> counts[6]++
            in '\u0900'..'\u097f' -> counts[7]++
            in '\u0980'..'\u09ff' -> counts[8]++
            in '\u0e00'..'\u0e7f' -> counts[9]++
            else -> latin++
        }
        // Japanese is known by its own letters among those it has of China.
        if (counts[0] > 0) {
            counts[0] += counts[2]
            counts[2] = 0
        }
        val most = counts.max()
        // Names of programs in Latin letters are among the words of any.
        if (most == 0 || most * 2 < latin) return null
        fun has(letters: String) = text.any { it in letters }
        return when (counts.indexOf(most)) {
            0 -> "ja"
            1 -> "ko"
            2 -> "zh"
            3 -> if (has("ٹڈڑےں")) "ur" else if (has("پچژگ")) "fa" else "ar"
            4 -> "he"
            5 -> if (has("іїєґІЇЄҐ")) "uk" else "ru"
            6 -> "el"
            7 -> "hi"
            8 -> "bn"
            else -> "th"
        }
    }

    /** The language of [text], where enough in it tells. */
    fun of(text: String): String? {
        byScript(text)?.let { return it }
        val scores = scores(text)
        val first = scores.indices.maxByOrNull { scores[it] } ?: return null
        val second = scores.indices.filter { it != first }.maxOf { scores[it] }
        return SMALL[first].language.takeIf { scores[first] >= 2 && scores[first] > second }
    }

    /** The language of one sentence of a text that is in [most]: another only where more speaks for that. */
    fun ofSentence(sentence: String, most: String?): String? {
        byScript(sentence)?.let { return it }
        val own = SMALL.indexOfFirst { it.language == most }
        if (own < 0) return of(sentence) ?: most
        val scores = scores(sentence)
        val other = scores.indices.filter { it != own }.maxByOrNull { scores[it] } ?: return most
        return if (scores[other] >= scores[own] + 2) SMALL[other].language else most
    }
}

/** What is said by a name of its own: the file a path leads to, a page's address, the signs of keys; and what is not said at all, as a tag of HTML is. The rules are those of
 * `crates/moonship/src/chat/aloud/names.rs`, most of them T3 Code's `readAloud.ts` under the MIT License: see LICENSE-T3CODE. */
internal object AloudNames {
    /** A file as it is said: its [name] and the [lines] after it, each by where it stands in what was written. */
    class Named(val name: IntRange, val lines: List<IntRange>)

    /** Where files are on a computer of its own: a path from anywhere else, as `/api/users.json`, may be one of a server. */
    private val ROOTS = "Users home tmp var etc opt mnt Volumes private root usr bin sbin lib lib64 srv dev proc sys run boot media workspace workspaces".split(' ').toSet()
    /** What the name of a computer ends with, not that of a file. */
    private val HOSTS = "com net org io dev app ai co edu gov mil info biz xyz me tv gg chat cloud site online tech store link".split(' ').toSet()
    /** Files that never have an ending. */
    private val BARE = "Appfile Brewfile CODEOWNERS Caddyfile Containerfile Dockerfile Fastfile Gemfile Jenkinsfile Justfile LICENSE Makefile Podfile Procfile Rakefile Vagrantfile justfile".split(' ').toSet()

    private fun digit(c: Char) = c in '0'..'9'
    private fun asciiLetter(c: Char) = c in 'a'..'z' || c in 'A'..'Z'

    /** Whether [name] is that of a file: with an ending of one to eight letters and digits, a letter among them; one that begins with a dot; or one that never has an ending. */
    fun named(name: String): Boolean {
        val dot = name.lastIndexOf('.')
        if (dot < 0) return name in BARE
        val ending = name.substring(dot + 1)
        if (dot == 0) return ending.length > 1 && ending.all { asciiLetter(it) || digit(it) || it in "_-" }
        return ending.length in 1..8 && ending.all { asciiLetter(it) || digit(it) } && ending.any(::asciiLetter)
    }

    /** What [written] names, where it is the path of a file: whole, as in a pair of backticks where it is [code], else in plain words, where only what cannot be anything else is one. */
    fun file(written: String, code: Boolean): Named? {
        val (end, lines) = placed(written)
        val path = written.substring(0, end)
        val drive = path.length > 2 && asciiLetter(path[0]) && path[1] == ':' && path[2] in "/\\"
        val divides = if (drive) charArrayOf('/', '\\') else charArrayOf('/')
        val from = path.lastIndexOfAny(divides) + 1
        val name = path.substring(from)
        val folders = path.substring(0, maxOf(0, from - 1)).split(*divides)
        val rooted = drive || listOf("/", "~/", "./", "../", "file://").any(path::startsWith)
        if (!named(name) || path.any(Char::isWhitespace) && !(code && spaced(path)) || "://" in path && !path.startsWith("file://")) return null
        if (path.any { it.isISOControl() || it in "`<>|*?\"#" || !rooted && it in ",;:=&!%'" }) return null
        val first = path.split(*divides).first()
        val host = !rooted && first.lastIndexOf('.').let { it > 0 && first.substring(it + 1).lowercase(Locale.ROOT) in HOSTS }
        val stands = when {
            // A name alone is said as it is written in any case.
            code -> !host && (from > 0 || lines.isNotEmpty()) && !first.startsWith("$")
            path.startsWith("/") -> lines.isNotEmpty() || folders.getOrNull(1) in ROOTS
            rooted -> true
            // "Node.js/Bun.js", "1/2.5x" are two things and not a path.
            else -> from > 0 && !host && folders.all { folder -> folder.any(Char::isLetter) && '.' !in folder.trimStart('.') }
        }
        return if (stands) Named(from until end, lines) else null
    }

    /** Whether a path with blanks in it is one, and no command with what it is given: below a person's folders, with no flag in it. */
    private fun spaced(path: String): Boolean = listOf("/Users/", "/home/", "/Volumes/", "~/").any(path::startsWith) && path.split(' ').none { it.startsWith("-") && it.length > 1 } &&
        path.substringBefore(' ').split('/').none { it == "bin" || it == "sbin" }

    /** Where the path in [written] ends, and the lines named after it: `:42`, `:42:7`, whose column is not said, `:10-20`, `#L42`, `#L4-L9`. */
    private fun placed(written: String): Pair<Int, List<IntRange>> {
        val none = written.length to emptyList<IntRange>()
        val mark = written.lastIndexOf('#')
        if (mark >= 0 && mark + 1 < written.length && written[mark + 1] in "Ll") {
            val told = LINES.matchEntire(written.substring(mark)) ?: return none
            return mark to listOfNotNull(told.groups[1], told.groups[2]).map { mark + it.range.first..mark + it.range.last }
        }
        fun digits(end: Int): Int { var at = end; while (at > 0 && digit(written[at - 1])) at--; return at }
        val last = digits(written.length)
        if (last == written.length || last == 0) return none
        val before = digits(last - 1)
        val colon = before < last - 1 && before > 0 && written[before - 1] == ':'
        return when (written[last - 1]) {
            ':' -> if (colon) before - 1 to listOf(before until last - 1) else last - 1 to listOf(last until written.length)
            '-' -> if (colon) before - 1 to listOf(before until last - 1, last until written.length) else none
            else -> none
        }
    }

    private val LINES = Regex("#[Ll]([0-9]+)(?:[Cc][0-9]*)?(?:-[Ll]?([0-9]+)(?:[Cc][0-9]*)?)?")

    /** Whether a path may begin after [c]. */
    fun beforeAPath(c: Char) = c.isWhitespace() || c in "([\"'“”‘’‚‛«»„‟‹›,;" || ofChina(c)

    /** The marks of Chinese, Japanese and Arabic, which part words without a blank. */
    private fun ofChina(c: Char) = c in '\u3001'..'\u3003' || c in '\u3008'..'\u3011' || c in '\uff01'..'\uff0f' || c in '\uff1a'..'\uff20' || c in "،؛؟۔"

    /** The longest path there is on a computer, about. */
    private const val LONGEST = 1024

    /** The word that [text] has [from] a place on, as far as a path may go in it: without the marks of the sentence after it. Nothing where no path can be in it. */
    fun pathIn(text: String, from: Int): String {
        var end = from
        while (end < text.length && end - from <= LONGEST && !text[end].isWhitespace() && text[end] !in "<>\"'“”‘’‚‛«»„‟‹›`" && !ofChina(text[end])) end++
        if (end - from > LONGEST || (from until end).none { text[it] in "/\\" }) return ""
        var word = text.substring(from, end)
        fun more(close: Char, open: Char) = word.count { it == close } > word.count { it == open }
        while (word.isNotEmpty() && when (val last = word.last()) { ')' -> more(')', '('); ']' -> more(']', '['); else -> last in ".,;!?:…" }) word = word.dropLast(1)
        return word
    }

    /** The file that a link leads [to], where its [words] name just that one: its name, and its lines. */
    fun linked(words: String, to: String): Pair<String, List<String>>? {
        if ("://" in to && !to.startsWith("file://")) return null
        val target = to.removePrefix("file://").let { decoded(it) ?: it }
        val (end, lines) = placed(target)
        val path = trimmed(target.substring(0, end))
        val said = words.trim()
        val (last, named) = placed(said)
        val label = trimmed(said.substring(0, last))
        val name = path.substringAfterLast('/')
        val fits = named(name) && label.isNotEmpty() && (path == label || path.endsWith("/$label")) && named.size <= lines.size && named.indices.all { said.substring(named[it]) == target.substring(lines[it]) }
        return if (fits) name to lines.map { target.substring(it) } else null
    }

    private fun trimmed(path: String): String { var it = path; while (it.startsWith("./")) it = it.substring(2); return it }

    /** Whether a link's words are the address it leads [to]. */
    fun bare(words: String, to: String): Boolean = (to.startsWith("https://") || to.startsWith("http://")) && (words == to || words == to.substringAfter("://"))

    /** The most of an address with one short part after its computer's name. */
    private const val SHORT = 32

    /** What a page's address is said as: what it is of a repository, else the name of its computer, with the one short part after it. */
    fun address(to: String, words: AloudWords): String {
        if ("://" !in to) return to
        val rest = to.substringAfter("://")
        val place = rest.substringBefore('?').substringBefore('#')
        var host = place.substringBefore('/').substringAfterLast('@')
        // The port goes, but not a part of an address of numbers.
        host.lastIndexOf(':').let { at -> if (at >= 0 && host.substring(at + 1).all(::digit) && host.substring(0, at).let { '[' !in it || it.endsWith("]") }) host = host.substring(0, at) }
        host = host.lowercase(Locale.ROOT).removePrefix("www.")
        val parts = place.substringAfter('/', "").split('/').filter { it.isNotEmpty() }
        repository(host, parts, words)?.let { return it }
        val part = parts.singleOrNull()
        return if (part != null && place.length == rest.length && host.length + 1 + part.length <= SHORT) "$host/${shown(part)}" else host
    }

    /** What an address is of a repository on GitHub or GitLab. */
    private fun repository(host: String, parts: List<String>, words: AloudWords): String? {
        val site = when (host) { "github.com" -> "GitHub"; "gitlab.com" -> "GitLab"; else -> return null }
        // GitLab has groups in groups, and "-" between a project and its pages.
        val dash = if (site == "GitLab") parts.indexOf("-") else -1
        val upTo = if (dash > 0) dash else if (site == "GitLab") parts.size else minOf(2, parts.size)
        val project = parts.take(upTo).lastOrNull() ?: return null
        val pages = parts.drop(if (dash > 0) dash + 1 else upTo)
        val id = pages.getOrNull(1)
        return when {
            id != null && pages[0] == "pull" -> filled(words.pull, project, id)
            id != null && pages[0] == "merge_requests" -> filled(words.merge, project, id)
            id != null && pages[0] == "issues" -> filled(words.issue, project, id)
            id != null && pages[0] == "commit" -> filled(words.commit, project, id.take(7))
            pages.size > 2 && pages[0] == "blob" -> filled(words.within, shown(pages.last()), project)
            else -> filled(words.site, project, site)
        }
    }

    private fun filled(words: String, a: String, b: String) = words.split("{b}").joinToString(b) { it.replace("{a}", a) }
    private fun shown(part: String) = (decoded(part) ?: part).split(Regex("\\p{Cntrl}")).filter { it.isNotEmpty() }.joinToString(" ")

    /** [text] with each `%20` as the letter it stands for; none where one stands for nothing. */
    private fun decoded(text: String): String? {
        if ('%' !in text) return text
        val out = ByteArrayOutputStream()
        var at = 0
        while (at < text.length) {
            if (text[at] == '%') {
                out.write(text.substring(at + 1, minOf(at + 3, text.length)).takeIf { it.length == 2 }?.toIntOrNull(16) ?: return null)
                at += 3
            } else {
                val next = text.indexOf('%', at).let { if (it < 0) text.length else it }
                out.write(text.substring(at, next).toByteArray())
                at = next
            }
        }
        return try { Charsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(out.toByteArray())).toString() } catch (_: CharacterCodingException) { null }
    }

    /** How many signs of keys [text] has [from] a place on: those of one key or more held, with the arrow after them, or one that is a key alone. An arrow alone is none: "A → B". */
    fun keys(text: String, from: Int): Int {
        var held = 0
        while (from + held < text.length && text[from + held] in "⌘⌥⇧⌃") held++
        val next = text.getOrNull(from + held)
        return when {
            held > 0 -> if (next != null && next in "↑↓←→") held + 1 else held
            // With this after it, it is a picture and no key.
            next == '↩' && text.getOrNull(from + 1) == '\ufe0f' -> 0
            next != null && next in "⎋⏎↵↩⌤⌫⌦⇥⇪⇞⇟" -> 1
            else -> 0
        }
    }

    /** What the [sign] of a key is called. */
    fun key(sign: Char, words: AloudWords): String = when (sign) {
        '⌘' -> "Command"
        '⌥' -> "Option"
        '⇧' -> "Shift"
        '⌃' -> "Control"
        '⎋' -> "Escape"
        '⏎', '↵', '↩' -> "Return"
        '⌤' -> "Enter"
        '⌫' -> "Delete"
        '⌦' -> "Forward Delete"
        '⇥' -> "Tab"
        '⇪' -> "Caps Lock"
        '⇞' -> "Page Up"
        '⇟' -> "Page Down"
        else -> words.arrows["↑↓←→".indexOf(sign).coerceAtLeast(0)]
    }

    /** The HTML that answers have in their words, which only marks: any other word in angle brackets is one of the answer's, as `Vec<String>` is. */
    private val TAGS = "a abbr blockquote br center details div em font h1 h2 h3 hr img ins li mark ol p picture small span strong sub summary sup table td u ul".split(' ').toSet()

    /** How much of [text] is not said [from] a place on: a tag, the brackets of a secret's name. */
    fun silent(text: String, from: Int): Int {
        if (text[from] == '⟦' || text[from] == '⟧') return 1
        if (text[from] != '<') return 0
        val name = from + if (text.getOrNull(from + 1) == '/') 2 else 1
        var end = name
        while (end < text.length && (asciiLetter(text[end]) || digit(text[end]))) end++
        if (text.substring(minOf(name, end), end).lowercase(Locale.ROOT) !in TAGS) return 0
        while (end < text.length && text[end] !in "><\n") end++
        return if (end < text.length && text[end] == '>') end + 1 - from else 0
    }

    private val ENTITIES = listOf("&nbsp;" to '\u00a0', "&amp;" to '&', "&lt;" to '<', "&gt;" to '>', "&quot;" to '"', "&#39;" to '\'', "&apos;" to '\'')

    /** The letter that an HTML name in [text] stands for, and how long it is. */
    fun entity(text: String, from: Int): Pair<Char, Int>? = if (text[from] != '&') null else ENTITIES.firstOrNull { text.startsWith(it.first, from) }?.let { it.second to it.first.length }
}
