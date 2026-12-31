package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.PlanReading
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.grown
import java.util.Locale
import java.util.TimeZone
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

/** What a row of the menu at "+" does, besides opening an agent. */
internal enum class NewTabAct { Terminal, Browser, Devices, Options, Resume }

/** An agent that "+" opens at a press: [profile] as it is set up there, or, on a computer of before profiles, the program. [note] is the
 * account and how its plan stands. */
internal class AgentOffer(val program: AgentProgram, val profile: AgentProfile? = null, val note: String? = null,
    /** Who starts in its place, as [note] says, while its plan is used up. */
    val instead: StandIn? = null) {
    val tag get() = if (profile != null) "new-tab-profile-" + profile.id else "new-tab-agent-" + program.command
}

/** What "+" offers. */
internal class NewTabOffers(
    val agents: List<AgentOffer> = emptyList(),
    /** What the project's work starts with, a profile or "" for a Terminal only: there the keys of a keyboard begin. */
    val last: String? = null,
    val resumes: Boolean = false,
    /** Whether the computer has simulators or emulators to look at (0.61). */
    val devices: Boolean = false,
)

/** "+" of a session, one menu: each account of each agent, opened at once by a press; a Terminal and the Browser; then a tab that is
 * asked about first, and a conversation of before. */
internal fun MenuRows.newTabRows(can: NewTabOffers, open: (AgentOffer) -> Unit, act: (NewTabAct) -> Unit) {
    group {
        for (agent in can.agents) item(agent.program.label, tag = agent.tag, note = agent.note, first = agent.profile != null && agent.profile.id == can.last,
            mark = { MakerMark(agent.program, 20.dp.grown(), ink.muted) }) { open(agent) }
    }
    group {
        item(t(R.string.terminal), G.SquareTerminal, "launch-shell", first = can.last == "") { act(NewTabAct.Terminal) }
        item(t(R.string.browser), G.Globe, "launch-browser") { act(NewTabAct.Browser) }
        if (can.devices) item(t(R.string.dev_title), G.Smartphone, "launch-devices") { act(NewTabAct.Devices) }
    }
    group {
        if (can.agents.isNotEmpty()) item(t(R.string.tab_with_options), G.SlidersHorizontal, "new-tab-with-options") { act(NewTabAct.Options) }
        if (can.resumes) item(t(R.string.home_resume), G.RotateCcwClock, "launch-resume") { act(NewTabAct.Resume) }
    }
}

/** The menu of a new tab where it stands: at "+", and at the one button of a session with no tab. */
internal class NewTabMenu(
    /** To be called as it is opened. What it offers is read then and stays: in an open menu nothing comes, goes or says something else
     * under the finger. */
    val opening: () -> Unit,
    val rows: MenuRows.() -> Unit,
)

@Composable
internal fun newTabMenu(state: WorkspaceState): NewTabMenu {
    val host = state.host
    val say = appWords()
    val locale = LocalConfiguration.current.locales[0] ?: Locale.ROOT
    var offers by remember(host) { mutableStateOf(NewTabOffers()) }
    return NewTabMenu({
        offers = host.newTabOffers(say, PlanClock(host.clockNow, TimeZone.getDefault(), locale))
        // For the next time it is opened.
        host.scope.launch { host.readAgents() }
        host.scope.launch { host.lookForDevices() }
    }) { newTabRows(offers, { host.launch(it, state.fleet) }) { state.act(it) } }
}

private fun WorkspaceState.act(act: NewTabAct) = when (act) {
    NewTabAct.Terminal -> stateNewTab()
    NewTabAct.Browser -> fleet.open(BrowserPage(host))
    NewTabAct.Devices -> fleet.openDevices(host, terminal = host.selected)
    NewTabAct.Options -> fleet.open(NewTab(host))
    NewTabAct.Resume -> fleet.resume(host)
}

/** Opens an agent at once, as it is set up there: as a chat where this phone opens them so and this one can be one, else in its Terminal.
 * Where its plan is used up the one starts that its row names, and the new tab says so. */
private fun Computer.launch(offer: AgentOffer, fleet: Fleet) {
    val chat = fleet.opensChats
    val starts = offer.instead?.profile ?: offer.profile
    when {
        starts != null -> launchWords(AgentStarts.press(starts, chat, canChat(starts.program))) { id -> offer.instead?.let { fleet.say(it, this, id) } }
        chat && canChat(offer.program) -> launchWords(AgentStarts.earlier(offer.program, chat = true, canChat = true))
        else -> launch(offer.program)
    }
}

/** What "+" of this computer offers now: of its profiles those that are not put away, in its own order. */
private fun Computer.newTabOffers(say: Words, clock: PlanClock) = NewTabOffers(
    agentProfiles?.filter { !it.hidden }?.map { AgentOffer(it.program, it, offerNote(it.account, standing(it, say, clock)), standIn(it, say, clock)) }
        ?: installedAgents.map { AgentOffer(it) },
    // Where a project's work starts in a Terminal only that is no reason to pass over the agents here: a Terminal has a row of its own.
    lastStarted(projects.active?.folder).profile?.takeUnless { it.isEmpty() && projects.listing.lastStart?.always != null }, conversations.able, hasDevices,
)

/** The account and how its plan stands, in one line; none where there is nothing to say. */
internal fun offerNote(account: String, standing: String?) =
    listOf(account, standing.orEmpty()).filter(String::isNotEmpty).joinToString(" · ").ifEmpty { null }

/** How the plan of [profile] stands, in a few words; none where nobody can tell. */
internal fun Computer.standing(profile: AgentProfile, say: Words, clock: PlanClock): String? =
    PlanStanding.words(reading(profile), startsInstead(profile)?.beside(profile), say, clock)

/** A plan in the few words that fit under a name. */
internal object PlanStanding {
    /** Not signed in; used up, until when and who starts in its place; or what is left of the window that is to be watched. */
    fun words(reading: PlanReading?, instead: String?, say: Words, clock: PlanClock): String? = when {
        reading == null -> null
        reading.problem == PlanReading.Problem.SignedOut -> say(R.string.not_signed_in, emptyArray())
        else -> usedUp(reading, clock.now)?.let { until ->
            val words = if (until == 0L) say(R.string.tab_used, emptyArray())
                else say(R.string.tab_used_until, arrayOf(ResetWords.at(until, clock.now * 1000, clock.zone, clock.locale, ending = false)))
            if (instead == null) words else "$words → $instead"
        } ?: PlanWords.row(reading, say)?.first
    }

    /** When a plan that has nothing left [now] for a start starts anew, as [PlanReading.usedUp] tells it; none where it could not be read. */
    fun usedUp(reading: PlanReading, now: Long): Long? = if (reading.problem != null) null else reading.usedUp(now)
}

/** Asks for all that the menu says: the profiles, whose file may have been changed by hand, what each plan has left, and what the models
 * are called that a profile names. */
internal suspend fun Computer.readAgents() = coroutineScope {
    launch { readProfiles() }
    launch { readPlans() }
    for (program in agentProfiles.orEmpty().filter { it.model.isNotEmpty() }.map { it.program }.toSet()) launch { readModels(program) }
}
