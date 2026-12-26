package com.bgnresearch.moonship

import androidx.annotation.StringRes
import com.bgnresearch.moonship.bridge.McpAlong
import com.bgnresearch.moonship.bridge.McpEntry
import com.bgnresearch.moonship.bridge.McpPlace
import com.bgnresearch.moonship.bridge.lacking
import com.bgnresearch.moonship.bridge.sourcesOf

/** A computer as it stands under a server's name: how the server is there. */
internal data class McpRow(
    val id: String,
    val computer: String,
    val line: Say,
    val tone: UpdateLine.Tone = UpdateLine.Tone.Quiet,
    /** Why it is so, in whole sentences. */
    val why: Say? = null,
    /** Whether the server is there, or is to be; none where nothing can be done about that. */
    val on: Boolean? = null,
    /** Something goes on there, and the switch waits for that. */
    val waits: Boolean = false,
    /** What was not done there last, and why. */
    val refused: Say? = null,
    /** The computer whose Moonship is to be updated first. */
    val update: String? = null,
)

/** A server on all computers. */
internal class McpGroup(val name: String, /** Its address or its command, told without values. */ val shown: String, val rows: List<McpRow>, /** One press puts it on all that lack it. */ val all: Boolean) {
    val id get() = name.lowercase()
}

/** What a page has to know of a computer besides its list. */
internal class McpComputer(val place: McpPlace, val name: String, /** How it is while it is not here. */ @param:StringRes val away: Int = R.string.not_connected,
    /** Why it did not tell its list. */ val failure: String? = null, /** Its Moonship is of before 0.47. */ val before: Boolean = false)

/** The server called [name] on these computers, in their order. */
internal fun mcpGroup(name: String, computers: List<McpComputer>, doing: (String) -> McpDoes? = { null }, refusal: (String) -> McpRefusal? = { null }): McpGroup {
    val places = computers.map { it.place }
    val source = places.sourcesOf(name).firstOrNull()?.server(name)
    val rows = computers.map { it.row(name, source, doing(it.place.id), refusal(it.place.id)) }
    return McpGroup(source?.name ?: name, source?.shown.orEmpty(), rows, places.count { it.here } > 1 && places.lacking(name).any { doing(it.id) == null })
}

/** A computer that has something to say while there is no server to say it at; null for one whose list is empty, or on its way. */
internal fun McpComputer.alone(): McpRow? = if (place.reads || place.here && place.able != false && !place.failed && place.list == null) null else row("", null, null, null)

private fun McpComputer.row(name: String, source: McpEntry?, does: McpDoes?, refusal: McpRefusal?): McpRow {
    val there = place.server(name)
    val row = McpRow(place.id, computer, Say.of(R.string.task_reading), refused = refusal?.words, update = refusal?.let { it.update ?: place.id.takeIf { before } })
    fun line(@StringRes id: Int, vararg values: Any) = row.copy(line = Say.of(id, *values))
    val list = place.list
    return when {
        does != null -> line(when (does) {
            McpDoes.Puts -> R.string.mcp_puts
            McpDoes.Removes -> R.string.mcp_removes
            McpDoes.Tries -> R.string.mcp_tries
        }).copy(on = does != McpDoes.Removes, waits = true)
        place.able == false -> line(R.string.mcp_older).copy(tone = UpdateLine.Tone.Asks, refused = null, update = place.id)
        !place.here -> line(away)
        place.failed -> row.copy(line = Say.theirs(failure.orEmpty()), tone = UpdateLine.Tone.Failed)
        place.able == null || list == null -> row
        list.problem.isNotEmpty() -> row.copy(line = Say.theirs(list.problem), tone = UpdateLine.Tone.Failed)
        there == null -> line(R.string.mcp_absent).copy(on = false)
        source != null && !there.isAs(source) -> line(R.string.mcp_other, Say.name(there.shown)).copy(on = true)
        else -> when (there.state) {
            McpEntry.State.Untried -> line(R.string.mcp_untried)
            McpEntry.State.Works -> if (there.tools == 0) line(R.string.mcp_works_bare) else row.copy(line = Say.some(R.plurals.mcp_works, there.tools))
            McpEntry.State.SignIn -> line(R.string.mcp_signin).copy(tone = UpdateLine.Tone.Asks)
            McpEntry.State.Failed -> line(R.string.mcp_failed).copy(tone = UpdateLine.Tone.Failed, why = there.why.takeIf { it.isNotEmpty() }?.let(Say::theirs))
        }.copy(on = true)
    }
}

private val McpComputer.computer get() = visibleText(name)

/** "Put github on studio and pc?" */
internal fun McpAlong.asked(computers: List<String>): Say = Say.of(if (computers.size == 1) R.string.mcp_ask else R.string.mcp_ask_several, Say.name(name), RepositoryWords.listed(computers))

/** What the person is told before it leaves [source], a line for each kind of thing. [kept] says what becomes of a key. */
internal fun McpAlong.lines(source: String, @StringRes kept: Int = R.string.mcp_goes): List<Say> = buildList {
    val from = Say.name(source)
    if (keys.isNotEmpty()) {
        val named = and(keys.map { if (it.isNotEmpty()) Say.name(it) else Say.of(if (address) R.string.mcp_in_address else R.string.mcp_in_command) })
        val says = when {
            keys.size == 1 -> Say.of(if (sure) R.string.mcp_key else R.string.mcp_key_may, named)
            sure -> Say.some(R.plurals.mcp_keys, keys.size, named)
            else -> Say.of(R.string.mcp_keys_may, named)
        }
        add(Say.all(says, " ", Say.of(kept)))
    }
    if (program.isNotEmpty()) add(Say.of(R.string.mcp_starts, Say.name(starts), Say.name(program), from))
    if (places.isNotEmpty()) add(Say.of(R.string.mcp_places, and(places.map(Say::name)), from))
    for (address in own) add(Say.of(R.string.mcp_own, Say.name(address)))
    for (address in leads) add(Say.of(R.string.mcp_leads, Say.name(address), from))
}

/** The ways to say yes: with its keys, and without them; or the one there is where it has none. */
internal fun McpAlong.answers(): List<Pair<Int, Boolean>> = when (keys.size) {
    0 -> listOf(R.string.mcp_put to false)
    1 -> listOf(R.string.mcp_send to true, R.string.mcp_without to false)
    else -> listOf(R.string.mcp_send_all to true, R.string.mcp_without_all to false)
}

/** "A, B and C" of what may be words of the app, too. */
private fun and(all: List<Say>): Say = if (all.size < 2) all.single() else
    Say.of(R.string.task_and, Say.all(*all.dropLast(1).flatMap { listOf(", ", it) }.drop(1).toTypedArray()), all.last())
