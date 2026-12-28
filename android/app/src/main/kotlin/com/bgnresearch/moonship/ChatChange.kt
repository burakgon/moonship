package com.bgnresearch.moonship

/** What a line of a change is. */
internal enum class Tone {
    Same, Added, Removed,
    /** The name of the file that the lines after it are of; and of one that is taken away whole. */
    File, Gone,
    /** Where in the file they are; and what is said of the line before. */
    Place, Note
}

/** A line of a change, its [text] without the sign it begins with. Of the name of a file: where that is, its [path], and where it [was] before it moved. [git]: it is none of the
 * file's, but what Git says of that. */
internal class ChangeLine(val tone: Tone, val text: String, val path: String = text, val was: String? = null, val git: Boolean = false) {
    /** As it stands in the change, without the half of a break that a line from Windows ends with. */
    val words get() = when (tone) { Tone.Added -> "+"; Tone.Removed -> "-"; Tone.Same -> " "; else -> "" } + text.removeSuffix("\r")
}

/** The lines of a change, also where it is made to several places and files, each after the one before. A hunk says how many lines it has, and all
 * of them are the file's: what is taken out as "-- so" and put in as "++ so" looks like the head of a file, and is none. After a hunk that does
 * not say it, as in an edit that an agent was refused, only Git's own line begins another file. No line of a file is left out. */
internal fun changeLines(diff: String): List<ChangeLine> {
    // It ends with the break of its last line: no line after that.
    val all = diff.removeSuffix("\n").split('\n')
    val lines = ArrayList<ChangeLine>()
    // What the hunk still has, of the file as it was and as it will be.
    var old = 0
    var new = 0
    // Whether a file can be named here: at the very start, and after a hunk that had all of its lines.
    var names = true
    // In what Git says of a file before its hunks.
    var git = false
    var at = 0
    while (at < all.size) {
        val line = all[at++]
        // No line of a hunk begins so: this one said that it has more than it has.
        if (line.startsWith("@@ -") && linesOf(line) != null) { old = 0; new = 0 }
        val outside = old <= 0 && new <= 0
        if (outside) {
            val next = all.getOrNull(at)
            if (names && line.startsWith("--- ") && next?.startsWith("+++ ") == true) {
                at++
                lines += named(line, next)
                names = false
                git = false
                continue
            }
            if (line.startsWith("diff --git ")) {
                names = true
                git = true
                continue
            }
            if (git && line.startsWith("index ")) continue
            if (line.startsWith("@@")) {
                lines += ChangeLine(Tone.Place, line)
                val has = linesOf(line)
                old = has?.first ?: 0
                new = has?.second ?: 0
                names = has != null
                git = false
                continue
            }
        }
        val tone = when (line.firstOrNull()) { '+' -> Tone.Added; '-' -> Tone.Removed; '\\' -> Tone.Note; else -> Tone.Same }
        val signed = tone == Tone.Added || tone == Tone.Removed || line.startsWith(' ')
        lines += ChangeLine(tone, if (signed) line.drop(1) else line, git = outside && git && tone == Tone.Same && !signed)
        // It is the file's though no hunk has it, so what follows may be too.
        if (outside && (signed || tone == Tone.Same && !git)) names = false
        if (tone == Tone.Removed || tone == Tone.Same) old--
        if (tone == Tone.Added || tone == Tone.Same) new--
    }
    return lines
}

/** The file that the two lines of a head name; one that is moved, by both its names. */
private fun named(before: String, after: String): ChangeLine {
    val old = before.drop(4).removePrefix("a/")
    val new = after.drop(4).removePrefix("b/")
    if (new == "/dev/null") return ChangeLine(Tone.Gone, old)
    return if (old == "/dev/null" || old == new) ChangeLine(Tone.File, new) else ChangeLine(Tone.File, "$old → $new", new, old)
}

/** How many lines "@@ -1,3 +1,4 @@" says it has, before the change and after it; null where it does not say. */
private fun linesOf(hunk: String): Pair<Int, Int>? {
    val (old, new) = HUNK.find(hunk)?.destructured ?: return null
    fun count(words: String) = if (words.isEmpty()) 1 else words.toIntOrNull()
    return (count(old) ?: return null) to (count(new) ?: return null)
}

private val HUNK = Regex("^@@ -\\d+(?:,(\\d+))? \\+\\d+(?:,(\\d+))? @@")

/** Over how many files a change goes, as far as it names them. */
internal fun changedFiles(diff: String) = changeLines(diff).count { it.tone == Tone.File || it.tone == Tone.Gone }
