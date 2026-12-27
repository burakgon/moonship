package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.*

/** What a row says of its agents, in the desktop's order: the one that asks
 * most speaks for the workspace. */
internal enum class Signal(val label: Int) {
    /** Its agent was put to sleep. The least of all: whoever is awake beside it is told of first. */
    Asleep(R.string.sleep_asleep),
    None(0),
    /** Its agent is being woken. */
    Waking(R.string.sleep_waking),
    /** Its conversation waits for its plan, which goes on by itself or could once the person sets it to (0.29). */
    Plan(R.string.space_plan),
    Done(R.string.space_done), Working(R.string.space_working),
    /** Its conversation waits for its plan, and nothing goes on without the person (0.29). */
    PlanNeedsYou(R.string.space_plan_needs),
    Waiting(R.string.space_waiting), Failed(R.string.space_failed);

    /** Nothing goes on, and nothing is asked. */
    val rests get() = this == Asleep || this == None

    /** It wants the person: it asks, it failed, it came to something nobody looked at yet, or nothing goes on without them. */
    val wants get() = this == Waiting || this == Failed || this == Done || this == PlanNeedsYou

    /** What it says is said to the person, and not of what it does right now. */
    val tells get() = wants || this == Plan
}

/** What its computer told of its conversation waiting for its plan (0.29): only while its program runs with the Status
 * `error`, which a computer or a phone of before shows as the failure. */
internal val Session.plan: PlanStop?
    get() = host.sidebar.list?.plans?.get(id)?.takeIf { facts.status == "error" && facts.exitStatus == null && !ended }

/** What the list, the tabs and a pane's title show of its facts: a Status of `error` waits as it was before for the Sidebar
 * answer that may name its plan's stop ([StatusHold]). */
internal val Session.shownFacts: Facts get() = host.hold.shown(facts, android.os.SystemClock.elapsedRealtime())

internal val Session.signal: Signal
    get() {
        val told = facts
        val shown = host.hold.shown(told, android.os.SystemClock.elapsedRealtime())
        // While it waits, no failure of its turn is told either.
        val turn = latestTurn?.takeUnless { shown !== told && it.state == Turn.State.Failed }
        return signal(shown, turn, id in host.sidebar.unseen, ended, plan, System.currentTimeMillis() / 1000)
    }

/** A wait status as a shell says it: the exit code, or 128 and the signal. */
internal val Facts.exitCode: Int?
    get() = exitStatus?.let { if (it and 0x7f == 0) (it shr 8) and 0xff else 128 + (it and 0x7f) }

internal val shells = setOf("sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu", "pwsh")

/** A folder as its owner reads it: the home folder as `~`. The phone is not
 * told the computer's home, so the usual places stand for it. */
internal fun abbreviate(path: String): String {
    val home = Regex("^(/Users/[^/]+|/home/[^/]+|/root)(?=/|$)").find(path)?.value ?: return path
    val tail = path.removePrefix(home)
    return if (tail.isEmpty()) "~" else "~$tail"
}

internal fun Computer.speaker(row: WorkspaceInfo): Session? {
    val open = row.terminals.mapNotNull(sessions::get).filterNot { it.closing }
    val last = projects.destination(row)
    return open.maxWithOrNull(compareBy<Session> { it.signal }.thenBy { it === last })
}

internal fun Fleet.waiting() = saved.filter { it.interactive }.flatMap { computer ->
    computer.projects.listing.let { it.workspaces + it.temps }.mapNotNull { row ->
        computer.speaker(row)?.takeIf { it.signal == Signal.Waiting && (computer !== selected || computer.selected !in row.terminals) }
    }
}

internal fun Fleet.nextWaiting() {
    waiting().firstOrNull()?.let { show(it.host, it.id) }
}

/** A workspace's title outside the list: its project for the project's own
 * folder, else its own name. */
internal val WorkspaceInfo.displayName get() =
    if (folder == root && !shared && (name == branch || name == project || branch.isEmpty())) project else name
