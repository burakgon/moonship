package com.bgnresearch.moonship

// Which lines of what a failed command printed say why it failed. Of a long output only the end stands in the chat, and what went wrong is told long before that: the first error it tells
// with a place or a reason, with the name of what failed over it and what was found there under it. The rule and its cases are the window's (app/talk/cause.rs).

/** How many of its lines are shown at most. */
private const val MOST = 8
/** How far over an error the name of what failed is looked for. */
private const val OVER = 4
/** How many lines of an output are looked through, from its beginning. */
private const val LOOKED = 20_000

/** What a line says of what went wrong: nothing, or that something failed at all; what it was, a test's name or a file's; or why. */
private enum class Says { Little, Which, Why }

/** The lines that say it; none where nothing does. */
internal fun causeOf(all: List<String>): IntRange? {
    val lines = all.subList(0, minOf(all.size, LOOKED))
    val says = lines.map(::says)
    val most = says.maxOrNull()?.takeIf { it > Says.Little } ?: return null
    val at = says.indexOf(most)
    val from = if (most == Says.Why) begins(lines, says, at) else at
    var to = at + 1
    // What goes on with the next one is no longer about this.
    while (to < lines.size && to - from < MOST && !(says[to] > Says.Little && !lines[to].startsWith("E  ") || aside(lines[to]))) to++
    while (to > at + 1 && lines[to - 1].isBlank()) to--
    return from until to
}

/** Where what belongs to the error in line [at] begins: at the name of what failed, at the line of code it points at, at the last call of a trace. */
private fun begins(lines: List<String>, says: List<Says>, at: Int): Int {
    val near = maxOf(at - OVER, 0) until at
    near.lastOrNull { says[it] == Says.Which }?.let { return it }
    // Python names the calls first, and what went wrong last.
    val trace = (maxOf(at - 40, 0) until at).any { lines[it].trimStart().startsWith("Traceback (") }
    near.lastOrNull { if (trace) lines[it].trimStart().startsWith("File \"") else lines[it].startsWith(">  ") }?.let { return it }
    // Node writes the place and the line of code over the error, ESLint and others the file over what they found in it.
    if (lines[at].trimStart().firstOrNull().digit()) return near.lastOrNull { lines[it].firstOrNull()?.isWhitespace() == false } ?: at
    return near.firstOrNull { place -> placed(lines[place].trimEnd()) && (place + 1 until at).any { lines[it].trim().let { line -> line == "^" || line.startsWith("^^") } } } ?: at
}

private fun Char?.digit() = this != null && this in '0'..'9'
private fun String.digits() = isNotEmpty() && all { it.digit() }

/** Whether a line is only a place: `/orbit/a.js:3`. */
private fun placed(line: String): Boolean {
    val end = line.lastIndexOf(':')
    return end > 0 && line.substring(end + 1).digits() && line.substring(0, end).let { path -> ('/' in path || '.' in path) && ' ' !in path }
}

private val ASIDE = listOf("note: run with `RUST_BACKTRACE", "stack backtrace:", "at ", "⎯⎯⎯⎯", "====", "____", "=== ", "___ ")

/** What says nothing of this error: how to have more told, the rest of the calls it went through, a rule before what comes next. */
private fun aside(line: String): Boolean = line.trimStart().let { t -> ASIDE.any(t::startsWith) }

private val WHICH = listOf("FAIL ", "FAILED ", "--- FAIL:", "✕ ", "✖ ", "✗ ", "✘ ", "× ", "not ok ", "FAIL: ", "ERROR: ", "* What went wrong:")

private fun says(all: String): Says {
    val line = all.trimEnd()
    val t = line.trimStart()
    if (t.isEmpty() || little(t)) return Says.Little
    if (why(line, t)) return Says.Why
    val which = WHICH.any(t::startsWith) || t.startsWith("● ") && !t.startsWith("● Console") || t.startsWith("---- ") && t.endsWith(" ----") || t.endsWith("... FAILED")
    return if (which) Says.Which else Says.Little
}

private val END = listOf("error: could not compile", "error: aborting due to", "error: test failed", "error: build failed", "error: process didn't exit", "error: recipe `", "error: Recipe `", "error: script \"",
    "error: no test specified", "error Command failed", "error: Command failed", "Error: Command failed", "Error: Process completed", "error: Process completed", "Error: no test specified", "npm ERR!",
    "npm error Lifecycle", "npm error code", "npm error path", "npm error command", "FAIL\t")

/** That something failed, and no more: what stands at the end. */
private fun little(t: String): Boolean = END.any(t::startsWith) || ": *** " in t || t.startsWith("error: ") && " target" in t && "failed" in t

/** What a program says before it ends, in its own words or the shell's. */
private val FIRST = listOf("error[", "error: ", "Error: ", "ERROR: ", "fatal: ", "fatal error: ", "panic: ", "e: ", "Uncaught ", "Unhandled ", "CONFLICT (", "ld: ", "Undefined symbols", "→ ")

private fun why(line: String, t: String): Boolean {
    if (FIRST.any(t::startsWith) && !t.startsWith("Error: \t")) return true
    if (": command not found" in t || "command not found: " in t || t.endsWith(": No such file or directory") || t.endsWith(": Permission denied")) return true
    // Rust and pytest.
    if (t.startsWith("thread '") && "panicked at" in t || line.startsWith("E   ")) return true
    if (named(t)) return true
    // `src/a.ts(3,5): error TS2322: …`, `main.c:3:5: error: …`, ESLint's `3:5  error  …`, and Go, which says no more than the place.
    if (listOf(": error", ": fatal error", " - error").any { word -> t.indexOf(word).let { it >= 0 && t.getOrNull(it + word.length).let { next -> next == ':' || next == ' ' } && place(t.substring(0, it)) } }) return true
    val blank = t.indexOfFirst { it.isWhitespace() }
    if (blank > 0 && t[0].digit() && place(t.substring(0, blank)) && t.substring(blank).trimStart().startsWith("error ")) return true
    val go = t.indexOf(".go:")
    if (go < 0 || ' ' in t.substring(0, go)) return false
    val after = t.substring(go + 4)
    val end = after.indexOf(": ")
    return end >= 0 && end + 2 < after.length && after.substring(0, end).split(':').all { it.digits() }
}

/** `src/a.ts(3,5)`, `main.c:3:5`. */
private fun place(words: String): Boolean {
    val open = if (words.endsWith(')')) words.lastIndexOf('(') else -1
    return if (open >= 0) words.substring(open + 1, words.length - 1).split(',').all { it.digits() } else words.substringAfterLast(':').digits()
}

/** `TypeError: x is not a function`, `java.lang.IllegalStateException: …`. */
private fun named(t: String): Boolean {
    val name = t.takeWhile { it.isLetterOrDigit() || it == '.' || it == '_' || it == '$' }
    var rest = t.substring(name.length)
    if (rest.startsWith(" [") && ']' in rest) rest = rest.substringAfter(']')
    fun ends(word: String) = name.length > word.length && name.endsWith(word)
    return (ends("Error") || ends("Exception") || name == "KeyboardInterrupt" || name == "SystemExit") && (rest.isEmpty() || rest.startsWith(": "))
}
