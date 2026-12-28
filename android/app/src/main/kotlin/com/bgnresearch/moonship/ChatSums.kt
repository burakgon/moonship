package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem

// What the rows of the work say of several steps, or of a lot that one printed: counted here, as the desktop's window counts it (feed.rs), and said in ChatWork.

/** The step of a sub-agent. */
internal val ChatItem.helper: Boolean get() = kind == "step" && json.optString("verb") == "agent"

/** How many of something there are, and what a step did with them: its verb, "thought", or nothing for any other. */
internal data class Tally(val kind: String, val count: Int)

private val KINDS = setOf("read", "search", "edit", "run", "fetch", "agent")

/** The files that a step read or changed, each by its way there. */
internal fun filesOf(step: ChatItem): List<String> = step.json.optString("what").split('\n', ',').map(String::trim).filter(String::isNotEmpty)

/** What a run of [steps] did, each kind where it was first used. A file that was read or changed more than once is one file. */
internal fun sums(steps: List<ChatItem>): List<Tally> {
    val counts = LinkedHashMap<String, Int>()
    val seen = HashSet<Pair<String, String>>()
    for (step in steps) {
        val kind = if (step.kind == "thought") "thought" else step.json.optString("verb").takeIf { it in KINDS }.orEmpty()
        val files = if (kind == "read" || kind == "edit") filesOf(step) else emptyList()
        counts.merge(kind, if (files.isEmpty()) 1 else files.count { seen.add(kind to it) }, Int::plus)
    }
    return counts.map { (kind, count) -> Tally(kind, count) }
}

/** Whether a step failed, or its command ended with another code than 0. */
internal fun failed(step: ChatItem): Boolean = step.kind == "step" && !step.json.has("mended") && (step.state == "failed" || (step.json.opt("exit") as? Number)?.toDouble()?.let { it != 0.0 } == true)

/** How many of [steps] failed at last: of each kind those after the last that went well. What was mended since is no failure any more. */
internal fun failedAtLast(steps: List<ChatItem>): Int {
    val well = HashSet<String>()
    var count = 0
    for (step in steps.asReversed()) if (step.kind == "step") {
        val verb = step.json.optString("verb")
        if (failed(step)) { if (verb !in well) count++ } else if (step.state == "done") well.add(verb)
    }
    return count
}

/** How much a search found: in how many files, where its lines name some, else how many lines. */
internal data class Found(val count: Int, val files: Boolean)

internal fun found(out: String): Found {
    val files = HashSet<String>()
    var lines = 0
    for (line in out.lineSequence()) if (line.isNotBlank()) {
        lines++
        val end = line.indexOf(':')
        if (end >= 0) files.add(line.substring(0, end))
    }
    return if (files.isEmpty()) Found(lines, files = false) else Found(files.size, files = true)
}

/** How many bytes are missing at the beginning of what a step printed. */
internal val ChatItem.missing: Long get() = (json.opt("cut") as? Number)?.toLong()?.coerceAtLeast(0) ?: 0

/** As many lines of what a step printed as stand in the conversation, and how many of it are not among them. */
internal data class SomeLines(val text: String, val others: Int)

/** So many lines of an output, and of a change, stand in the conversation. */
internal const val FIT = 12

/** The last [fit] lines of [out], where a command says how it went; or the first, of what was read or found. The empty lines at its end are none. */
internal fun someOf(out: String, end: Boolean, fit: Int = FIT): SomeLines {
    val last = out.indexOfLast { it != '\n' && it != '\r' } + 1
    var breaks = 0
    for (at in 0 until last) if (out[at] == '\n') breaks++
    val others = breaks + 1 - fit
    if (others <= 0) return SomeLines(out.substring(0, last), 0)
    var at = if (end) last else -1
    repeat(fit) { at = if (end) out.lastIndexOf('\n', at - 1) else out.indexOf('\n', at + 1) }
    return SomeLines(if (end) out.substring(at + 1, last) else out.substring(0, at), others)
}

/** Three sub-agents or more that were begun in a row, as one line tells them: how many work, failed and were stopped, and for how long, until [now] while one works. */
internal data class CrewSum(val works: Int, val failed: Int, val stopped: Int, val began: Long?, val ms: Long?) {
    companion object {
        const val LEAST = 3

        fun of(steps: List<ChatItem>): CrewSum {
            fun of(state: String) = steps.count { it.state == state }
            val began = steps.mapNotNull { it.json.optLong("began").takeIf { at -> at > 0 } }
            val works = of("doing")
            // One that does not say when it began took as long as the longest of them.
            val ended = steps.mapNotNull { step -> step.json.optLong("ms").takeIf { it > 0 }?.let { ms -> step.json.optLong("began").takeIf { it > 0 }?.plus(ms) } }.maxOrNull()
            val took = if (began.size == steps.size && ended != null) ended - began.min() else steps.maxOf { it.json.optLong("ms") }
            return CrewSum(works, of("failed"), of("stopped"), began.minOrNull(), took.takeIf { works == 0 && it >= 1_000 })
        }
    }
}
