package com.bgnresearch.moonship

import androidx.annotation.StringRes
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.AgentSetup
import com.bgnresearch.moonship.bridge.ByItself
import com.bgnresearch.moonship.bridge.UpdateEntry
import com.bgnresearch.moonship.bridge.UpdateThing
import com.bgnresearch.moonship.bridge.VersionReading

/** What can be done about a thing that is kept up to date, as its row offers it. */
internal enum class UpdateAct(@param:StringRes val words: Int) {
    Update(R.string.updates_one),
    /** Agents at work are waited for no longer. */
    Now(R.string.updates_now),
    /** It is taken back before it begins. */
    Out(R.string.updates_out),
    Answer(R.string.net_answer),
    Terminal(R.string.updates_terminal),
    Again(R.string.kit_try_again),
    Copy(R.string.chat_copy_command),
}

/** A line under a thing's name, and how loud it is. [spoken]: as it is heard, where that is not how it is written. */
internal data class UpdateLine(val words: Say, val tone: Tone = Tone.Quiet, val spoken: Say = words) {
    enum class Tone { Quiet, Asks, Failed }
}

/** What the page says of a thing's update: the one under way, or what came of it. That one did not go through is old news once the version is there all the same. */
private val UpdateThing.tells get() = if (underWay) entry else told

/** What is offered for how it stands, as the computer's own window offers it. [takes]: it can be brought up to date from here now. */
internal fun UpdateThing.acts(takes: Boolean): List<UpdateAct> {
    val copies = reading.command.isNotEmpty() && !reading.runs
    val entry = tells ?: return if (takes) listOf(UpdateAct.Update) else if (reading.state == VersionReading.State.Behind && copies) listOf(UpdateAct.Copy) else emptyList()
    val terminal = listOfNotNull(UpdateAct.Terminal.takeIf { entry.terminal != null })
    return when (entry.state) {
        UpdateEntry.State.Waits -> listOf(UpdateAct.Now, UpdateAct.Out)
        UpdateEntry.State.Queued -> listOf(UpdateAct.Out)
        UpdateEntry.State.Runs, UpdateEntry.State.Done -> emptyList()
        UpdateEntry.State.Asks -> listOf(UpdateAct.Answer)
        UpdateEntry.State.Quiet -> listOf(UpdateAct.Terminal)
        // To try it again does not make another user's folder one's own.
        UpdateEntry.State.Failed -> listOf(if (reading.command.isNotEmpty() && entry.says.removeSuffix(".").endsWith("with sudo")) UpdateAct.Copy else UpdateAct.Again) + terminal
        UpdateEntry.State.Cut -> listOf(UpdateAct.Again) + terminal
    }
}

/** What stands under a thing's name: whose it is where that is to be said, its version and the newest, and how its update goes, or when one came by itself, by the
 * computer's [clock]. */
internal fun UpdateThing.lines(clock: PlanClock? = null): List<UpdateLine> = buildList {
    if (isMoonship && named.isNotEmpty()) add(UpdateLine(Say.name(named)))
    if (profiles.size > 1) add(UpdateLine(Say.name(profiles.joinToString(", ") { it.name.ifEmpty { it.title } })))
    val entry = tells
    if (entry == null) {
        versions(null)?.let(::add)
        why(reading)?.let { add(UpdateLine(it)) }
        came?.let {
            val itself = Say.of(R.string.updates_itself)
            add(UpdateLine(if (it.at == 0L || clock == null) itself else Say.all(itself, " · ", saidOn(it.at * 1000, clock.now * 1000, clock.zone, clock.locale))))
            if (it.windowWaits) add(UpdateLine(Say.of(R.string.updates_window)))
        }
        return@buildList
    }
    when (entry.state) {
        // The version it goes to is in the words.
        UpdateEntry.State.Runs -> add(UpdateLine(says(entry)))
        UpdateEntry.State.Quiet if entry.minutes == 0 -> add(UpdateLine(says(entry)))
        UpdateEntry.State.Done -> {
            add(UpdateLine(if (entry.to.isEmpty()) says(entry) else Say.all(entry.to, " · ", says(entry))))
            if (entry.kept > 0) add(UpdateLine(Say.some(R.plurals.updates_kept, entry.kept)))
            if (entry.windowWaits) add(UpdateLine(Say.of(R.string.updates_window)))
        }
        else -> {
            versions(entry)?.let(::add)
            add(UpdateLine(says(entry), when (entry.state) {
                UpdateEntry.State.Asks, UpdateEntry.State.Quiet -> UpdateLine.Tone.Asks
                UpdateEntry.State.Failed, UpdateEntry.State.Cut -> UpdateLine.Tone.Failed
                else -> UpdateLine.Tone.Quiet
            }))
        }
    }
}

/** `0.46.0 → 0.47.0`, or the one that is there and whether that is the newest. */
private fun UpdateThing.versions(entry: UpdateEntry?): UpdateLine? {
    val from = entry?.from.orEmpty().ifEmpty { reading.installed }
    val to = entry?.to.orEmpty().ifEmpty { reading.newest }
    val behind = entry != null || reading.state == VersionReading.State.Behind
    return when {
        behind && to.isNotEmpty() && from.isEmpty() -> UpdateLine(Say.all("→ ", to), spoken = Say.of(R.string.updates_newest, to))
        behind && to.isNotEmpty() && from != to -> UpdateLine(Say.all(from, " → ", to), spoken = Say.of(R.string.updates_from, from, to))
        from.isEmpty() -> null
        reading.state == VersionReading.State.Current -> UpdateLine(Say.all(from, " · ", Say.of(R.string.updates_current)))
        else -> UpdateLine(Say.name(from))
    }
}

/** Why nothing is done about it from here, or why its newest version is not known, where that takes a sentence; and why one that is installed already is not taken on. */
private fun why(reading: VersionReading): Say? = when {
    reading.state == VersionReading.State.Current -> null
    reading.said.isNotEmpty() -> Say.theirs(reading.said)
    reading.runs && reading.state == VersionReading.State.Behind -> null
    reading.state != VersionReading.State.Behind || reading.command.isNotEmpty() -> null
    else -> Say.of(when (reading.method) {
        "app" -> R.string.updates_by_app
        "nix" -> R.string.updates_by_nix
        else -> R.string.updates_by_hand
    })
}

/** How an update stands, in the words the computers say it with. */
private fun says(entry: UpdateEntry): Say = when (entry.state) {
    UpdateEntry.State.Waits -> Say.some(R.plurals.updates_waits, maxOf(1, entry.atWork))
    UpdateEntry.State.Queued -> Say.of(R.string.updates_queued)
    UpdateEntry.State.Runs -> goes(entry)
    UpdateEntry.State.Asks -> if (entry.says.isEmpty()) Say.of(R.string.updates_asks) else Say.of(R.string.updates_asks_line, Say.name(entry.says))
    // One that this phone looks after is slow, and nothing is known of what it prints.
    UpdateEntry.State.Quiet -> when (entry.minutes) {
        0 -> goes(entry)
        1 -> Say.of(R.string.updates_quiet_minute)
        in 2..59 -> Say.some(R.plurals.updates_quiet_minutes, entry.minutes)
        in 60..119 -> Say.of(R.string.updates_quiet_hour)
        else -> Say.some(R.plurals.updates_quiet_hours, entry.minutes / 60)
    }
    UpdateEntry.State.Done -> Say.of(if (entry.from == entry.to && entry.to.isNotEmpty()) R.string.updates_same else R.string.updates_done)
    UpdateEntry.State.Failed -> when {
        entry.says.isEmpty() -> Say.of(if (entry.kind == UpdateEntry.Kind.Moonship) R.string.updates_failed_moonship else R.string.updates_failed)
        // The version is all of it that the row does not say.
        entry.from.isNotEmpty() && entry.says.removeSuffix(".").endsWith(" is still ${entry.from}") -> Say.of(R.string.updates_still, entry.from)
        // The computer tells a reason without its stop.
        else -> Say.theirs(if (entry.says.last() in ".…!?") entry.says else entry.says + ".")
    }
    // The two things that cut one off, as the computer names them.
    UpdateEntry.State.Cut -> Say.of(when (entry.says) {
        "the computer restarted" -> R.string.updates_cut_computer
        "Moonship ended" -> R.string.updates_cut_moonship
        else -> R.string.updates_cut
    })
}

/** What a computer does of itself about newer versions. */
internal fun ByItself.says(): Say = Say.of(when {
    on -> R.string.updates_itself_all
    moonship == ByItself.How.Install -> R.string.updates_itself_moonship
    agents == ByItself.How.Install -> R.string.updates_itself_agents
    moonship == ByItself.How.Off && agents == ByItself.How.Off -> R.string.updates_itself_off
    else -> R.string.updates_itself_told
})

/** How what Moonship gives to agents stands in those of a computer with these [profiles]. [able]: it can be put there from here. */
internal fun AgentSetup.lines(profiles: List<AgentProfile>, able: Boolean = true): List<UpdateLine> = buildList {
    fun say(id: Int, names: List<String>) = add(UpdateLine(Say.of(id, RepositoryWords.listed(names))))
    val lacks = ids(AgentSetup.State.Never, AgentSetup.State.Gone)
    if (lacks.isNotEmpty() && lacks.size < rows.size) say(R.string.updates_setup_lacks, names(lacks, profiles))
    else if (lacks.isNotEmpty()) for (id in listOf(R.string.updates_setup_none, R.string.updates_setup_what)) add(UpdateLine(Say.of(id)))
    for (row in rows) if (row.state == AgentSetup.State.Cannot)
        add(UpdateLine(Say.of(R.string.updates_setup_cannot, Say.name(names(listOf(row.id), profiles).single()), Say.theirs(row.why)), UpdateLine.Tone.Failed))
    if (!able && wishes.isNotEmpty()) add(UpdateLine(Say.of(R.string.updates_setup_first)))
    ids(AgentSetup.State.Changed).let { if (it.isNotEmpty()) say(R.string.updates_setup_changed, names(it, profiles)) }
    if (ids(AgentSetup.State.Asks).isNotEmpty()) add(UpdateLine(Say.of(R.string.updates_setup_asks)))
    if (isEmpty()) say(R.string.updates_setup_is, names(ids(AgentSetup.State.Set), profiles))
}.distinct()

/** The agents of these profiles, each once. A profile is called by its own name where another of the same agent stands otherwise. */
private fun AgentSetup.names(ids: List<String>, profiles: List<AgentProfile>): List<String> = ids.map { id ->
    val agent = id.substringBefore('@')
    val whole = rows.all { it.id.substringBefore('@') != agent || it.id in ids }
    (if (whole) null else profiles.firstOrNull { it.id == id }?.title) ?: AgentProgram.named(agent)?.label ?: agent
}.distinct()

private fun goes(entry: UpdateEntry) = if (entry.to.isEmpty()) Say.of(R.string.changes_updating) else Say.of(R.string.updates_to, entry.to)

/** What Update All is for: "Moonship on 2 computers, 5 agents". [alone]: there is but one computer. */
internal fun UpdateSum.covers(alone: Boolean): Say {
    val parts = listOfNotNull(if (moonships == 0) null else if (alone) Say.name("Moonship") else Say.some(R.plurals.updates_moonships, moonships),
        if (agents == 0) null else Say.some(R.plurals.updates_agents, agents))
    val all = if (parts.size == 2) Say.all(parts[0], ", ", parts[1]) else parts.singleOrNull() ?: Say.name("")
    return if (going == 0) all else Say.all(all, " · ", underWay())
}

internal fun UpdateSum.underWay() = Say.some(R.plurals.updates_going, going)
