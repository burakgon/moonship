package com.bgnresearch.moonship

import android.content.SharedPreferences
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.edit
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.PlanWindow
import com.bgnresearch.moonship.kit.MakeSheet
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuGroup
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tagged
import com.bgnresearch.moonship.kit.tells
import java.io.Closeable
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** "Open with Options…": one new tab with who works in it, on which model and at what effort, as a chat or in a Terminal. What is chosen
 * is this tab's own; the profile stays as it is.
 *
 * It is kept here and not by what draws it, so it lives through a turn, a fold and the app's lock. Each time the sheet is opened it is
 * another one, by which an answer that comes late knows the sheet that asked. */
internal class NewTab(val host: Computer) : Panel, Overlay, Closeable {
    /** A profile's id, or, on a computer of before profiles, the program. None until there is one to show. */
    var agent by mutableStateOf<String?>(null)
    var model by mutableStateOf<ModelPick?>(null)
    var chat by mutableStateOf<Boolean?>(null)
    /** The computer was asked and has not answered. */
    var sending by mutableStateOf(false)
        private set
    /** Why it did not open, in the computer's words. */
    var refusal by mutableStateOf<String?>(null)
    /** It was put away, by the person or because its tab is there. */
    private var gone by mutableStateOf(false)

    override fun close() { gone = true }

    /** Asks for the tab with [open], a chat where [asChat]. The sheet stands while that is on its way and goes with the tab there to be seen:
     * then the tab is in front. Where the person put the sheet away meanwhile the tab opens beside the one they are at, and what a refusal
     * says is said where the app says what has no page of its own. */
    fun begin(fleet: Fleet, asChat: Boolean, instead: StandIn? = null, open: suspend (Session?) -> Int) {
        if (sending) return
        val session = host.selectedSession
        sending = true
        refusal = null
        host.scope.launch {
            try {
                val id = open(session)
                // The project was last started with this from now on.
                host.scope.launch { host.projects.refresh() }
                host.awaitBack { gone || id in host.sessions }
                host.awaitOpened(id, asChat)
                if (fleet.close(this@NewTab)) {
                    host.selectOpened(id)
                    instead?.let { fleet.say(it, host, id) }
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                sending = false
                val answer = error.remoteWords()
                val why = answer ?: host.app.getString(error.projectMessage())
                if (gone) fleet.tellRefused(host, why, answered = answer != null) else refusal = why
            }
        }
    }
}

/** How agents open on this phone, from "+" and in new work, on every computer: a chat to begin with. It is set where something is started
 * with a choice of the person's. */
internal var Fleet.opensChats: Boolean
    get() = settings.file.getBoolean(FORM, true)
    set(value) = settings.file.edit { putBoolean(FORM, value) }

private const val FORM = "new-tab-chat"
private const val EARLIER = "starts-chats."

/** What becomes the one choice where new work kept its own before, for each computer: a Terminal, where one was chosen there and "+" was
 * never asked. None where there is nothing to be set. [kept] is all this phone keeps. */
internal fun oneForm(kept: Map<String, Any?>): Boolean? =
    if (FORM !in kept && kept.any { (name, value) -> name.startsWith(EARLIER) && value == false }) false else null

/** Makes one of the two, and nothing of the old ones stays. */
internal fun SharedPreferences.settleForm() {
    val kept = all
    val old = kept.keys.filter { it.startsWith(EARLIER) }
    if (old.isNotEmpty()) edit {
        oneForm(kept)?.let { putBoolean(FORM, it) }
        old.forEach(::remove)
    }
}

/** Who can work in a new tab: [profile] as it is set up there, or the program alone on a computer of before profiles. */
internal class TabAgent(val id: String, val title: String, val program: AgentProgram, val profile: AgentProfile? = null)

/** The agents a new tab can have. One that is put away stays while it is the [chosen] one. */
internal fun tabAgents(profiles: List<AgentProfile>?, installed: List<AgentProgram>, chosen: String?): List<TabAgent> =
    profiles?.filter { !it.hidden || it.id == chosen }?.map { TabAgent(it.id, it.title, it.program, it) } ?: installed.map { TabAgent(it.command, it.label, it) }

/** The one that is shown: the [chosen] one, else who the project was [last] started with, else the first. */
internal fun List<TabAgent>.shown(chosen: String?, last: String?): TabAgent? =
    listOf(chosen, last).firstNotNullOfOrNull { id -> firstOrNull { it.id == id } } ?: firstOrNull()

@Composable
internal fun NewTabSheet(fleet: Fleet, sheet: NewTab) {
    val host = sheet.host
    val agents = tabAgents(host.agentProfiles, host.installedAgents, sheet.agent)
    val agent = agents.shown(sheet.agent, host.lastStarted(host.projects.active?.folder).profile)
    // What is started elsewhere meanwhile chooses nothing here.
    LaunchedEffect(agent?.id) { if (sheet.agent == null) sheet.agent = agent?.id }
    // Asked while it is seen: a file changed by hand, and what each plan has left.
    LaunchedEffect(host, host.connectionId, host.interactive, host.agentProfiles != null) { if (host.interactive) host.readAgents() }
    LaunchedEffect(agent?.program, host.connectionId, host.interactive) { if (agent?.profile != null && host.interactive) host.readModels(agent.program) }
    val choices = agent?.profile?.let { ProfileChoices(it, host.modelLists[it.agent], t(R.string.new_tab_default)) }
    // A model belongs to the agent it was chosen for.
    val chosen = sheet.model?.takeIf { sheet.agent == choices?.profile?.id }
    val pick = choices?.let { chosen ?: AgentStarts.own(it.profile, it.hasModels) }
    val canChat = agent != null && host.canChat(agent.program)
    val chat = canChat && (sheet.chat ?: fleet.opensChats)
    val forms = listOf(true, false).map { it to t(it.form) }
    val say = appWords()
    val clock = planClock(host.clockNow)
    MakeSheet(t(R.string.session_new_tab), t(R.string.open), {
        if (agent != null && !sheet.sending && host.interactive) {
            if (canChat) sheet.chat?.let { fleet.opensChats = it }
            val instead = agent.profile?.let { host.standIn(it, say, clock) }
            val words = if (choices == null) AgentStarts.earlier(agent.program, chat, canChat)
                else AgentStarts.options(choices.profile, instead?.profile, sheet.chat ?: fleet.opensChats, chosen, host::canChat) {
                    ProfileChoices(it, host.modelLists[it.agent], "").hasModels
                }
            sheet.begin(fleet, words.openChat, instead) { session ->
                if (choices == null && !chat) host.openEarlier(agent.program, session) else host.openWords(words, session)
            }
        }
    }, { fleet.close(sheet) }, "new-tab", ready = agent != null && host.interactive, busy = sheet.sending) {
        sheet.refusal?.let { Refused(said(it)) }
        if (agent != null) Card {
            val free = !sheet.sending
            Line(t(R.string.picker_agent), agent.title, "new-tab-agent", enabled = free, choices = if (agents.size < 2) null else ({
                for (one in agents) item(one.title, tag = "new-tab-agent-" + one.id, chosen = one.id == agent.id,
                    mark = { MakerMark(one.program, 20.dp.grown(), ink.muted) }) { sheet.pick(one.id, agent.id) }
            }))
            if (choices != null && pick != null) Starts(choices, pick, free) {
                sheet.agent = agent.id
                sheet.model = it
                sheet.refusal = null
            }
            if (canChat) Line(t(R.string.tab_form), t(chat.form), "new-tab-open-as", ruled = true, enabled = free) {
                for ((form, words) in forms) item(words, if (form) G.MessagesSquare else G.SquareTerminal, "new-tab-open-as-" + if (form) "chat" else "terminal",
                    chosen = form == chat) { sheet.chat = form }
            }
        }
        if (choices != null) {
            if (choices.profile.arguments.isNotBlank()) Footnote(t(R.string.arguments_note))
            PlanLines(host, choices.profile)
        }
    }
}

private val Boolean.form get() = if (this) R.string.new_tab_chat else R.string.terminal

/** Another agent begins with its own model, and a refusal was of the one before. */
private fun NewTab.pick(id: String, now: String) {
    if (id == now) return
    agent = id
    model = null
    refusal = null
}

/** The model and the effort, where the agent has them to choose, and the profile's own arguments, which go with every start. */
@Composable
private fun Starts(choices: ProfileChoices, now: ModelPick, enabled: Boolean, choose: (ModelPick) -> Unit) {
    if (choices.showsModel) Line(t(R.string.new_tab_model), choices.modelValue(now), "new-tab-model", ruled = true, enabled = enabled) {
        for (one in choices.modelItems(now))
            item(one.title, tag = "new-tab-model-" + one.id.ifEmpty { "default" }, chosen = one.id == now.id) { choose(choices.choosing(one.id, now)) }
    }
    val efforts = choices.effortItems(now)
    if (choices.showsModel && efforts.isNotEmpty()) Line(t(R.string.new_tab_effort), choices.effortValue(now), "new-tab-effort", ruled = true, enabled = enabled) {
        for (one in efforts) item(one.title, tag = "new-tab-effort-" + one.id.ifEmpty { "default" }, chosen = one.id == now.effort) { choose(now.copy(effort = one.id)) }
    }
    val arguments = choices.profile.arguments.trim()
    if (arguments.isNotEmpty()) Line(t(R.string.new_tab_arguments), visibleText(arguments), "new-tab-arguments", ruled = true, style = Type.code)
}

/** What the plan has left, a line for each of its windows, and when one starts anew of which little is left. A plan that tells none says
 * why. */
@Composable
private fun PlanLines(host: Computer, profile: AgentProfile) {
    val say = appWords()
    val clock = planClock(host.clockNow)
    val reading = host.reading(profile) ?: return
    val sentence = PlanProblem.sentence(reading, profile.program, say)
    if (sentence != null) Card(Modifier.padding(top = Measure.margin).testTag("new-tab-plan")) {
        NameText(sentence, Modifier.padding(horizontal = Measure.inset, vertical = 12.dp), color = ink.muted)
    } else if (reading.problem == null && reading.windows.isNotEmpty()) {
        Card(Modifier.padding(top = Measure.margin).testTag("new-tab-plan")) {
            reading.windows.forEachIndexed { at, window ->
                Line(PlanWords.name(window, say), windowLeft(window, say, clock), "", ruled = at > 0, tint = PlanWords.ink(window).color)
            }
        }
        val instead = if (PlanStanding.usedUp(reading, clock.now) != null) host.startsInstead(profile) else null
        if (instead != null) Footnote(t(R.string.tab_instead, instead.title))
    }
}

/** "62% left"; where little is, "10% left · resets 14:30". */
internal fun windowLeft(window: PlanWindow, say: Words, clock: PlanClock): String =
    if (PlanWords.ink(window) == PlanInk.Second) say(R.string.plan_left_alone, arrayOf(window.left))
    else PlanWords.left(window, say) { ResetWords.at(it, clock.now * 1000, clock.zone, clock.locale) }

/** The ground a few lines of the sheet stand on. */
@Composable
private fun Card(modifier: Modifier = Modifier, lines: @Composable ColumnScope.() -> Unit) =
    Column(modifier.padding(horizontal = Measure.margin).fillMaxWidth().clip(RoundedCornerShape(Measure.corner)).background(ink.group), content = lines)

/** What is to be known of the card over it. */
@Composable
private fun Footnote(words: String) =
    NameText(words, Modifier.padding(horizontal = Measure.margin + Measure.inset).padding(top = 6.dp), color = ink.muted, style = Type.second)

/** One line of a card: its name, and at its end the value it has, or under it where both have no room in one line. Where there are
 * [choices] a press opens them at that end. */
@Composable
private fun Line(name: String, value: String, tag: String, ruled: Boolean = false, enabled: Boolean = true, style: TextStyle = Type.row, tint: Color = ink.muted,
    choices: (MenuGroup.() -> Unit)? = null) {
    var open by remember { mutableStateOf(false) }
    val rule = ink.rule
    Box(if (ruled) Modifier.drawBehind { drawLine(rule, Offset(Measure.inset.toPx(), 0f), Offset(size.width, 0f), 1.dp.toPx()) } else Modifier) {
        val pressed = if (choices == null) Modifier else Modifier.clickable(enabled, role = Role.DropdownList) { open = true }
        Row(Modifier.fillMaxWidth().heightIn(min = Measure.target).then(pressed).tagged(tag).semantics(mergeDescendants = true) {}
            .padding(horizontal = Measure.inset, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            WordsAndEnd(Type.row, Modifier.weight(1f), gap = 12.dp, end = {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    NameText(value, Modifier.weight(1f, fill = false), color = tint, style = style)
                    if (choices != null) Glyph(G.ChevronsUpDown, tint = ink.quiet, size = 16.dp.grown())
                }
            }) { NameText(name) }
        }
        if (choices != null) Box(Modifier.matchParentSize(), contentAlignment = Alignment.CenterEnd) {
            Box(Modifier.fillMaxHeight().padding(end = Measure.inset)) { MenuPopup(open, { open = false }) { group(rows = choices) } }
        }
    }
}

/** Why the tab did not open: over everything that can be chosen otherwise, and brought into sight. */
@Composable
private fun Refused(words: String) {
    val sight = remember { BringIntoViewRequester() }
    LaunchedEffect(words) {
        withFrameNanos { }
        sight.bringIntoView()
    }
    Card(Modifier.padding(bottom = Measure.margin).bringIntoViewRequester(sight)) {
        Row(Modifier.fillMaxWidth().tells(words, urgent = true).testTag("new-tab-refusal").padding(horizontal = Measure.inset, vertical = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            StatusGlyph(Status.Failed, silent = true, size = 20.dp.grown())
            NameText(words, Modifier.weight(1f))
        }
    }
}

/** Chat | Terminal: the platform's segmented control, as wide as its words or as the sheet. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun FormControl(label: String, tag: String, chat: Boolean, modifier: Modifier = Modifier, enabled: Boolean = true, wide: Boolean = false,
    choose: (Boolean) -> Unit) {
    val colors = SegmentedButtonDefaults.colors(
        activeContainerColor = ink.text.copy(alpha = .12f), activeContentColor = ink.text, activeBorderColor = ink.hairline,
        inactiveContainerColor = Color.Transparent, inactiveContentColor = ink.muted, inactiveBorderColor = ink.hairline,
    )
    SingleChoiceSegmentedButtonRow(modifier.then(if (wide) Modifier.fillMaxWidth() else Modifier).testTag(tag)
        .semantics { contentDescription = label }) {
        for ((at, value) in listOf(true, false).withIndex()) SegmentedButton(selected = chat == value, onClick = { choose(value) },
            shape = SegmentedButtonDefaults.itemShape(at, 2), colors = colors, enabled = enabled, icon = {},
            modifier = Modifier.heightIn(min = if (wide) 42.dp else 36.dp).then(if (wide) Modifier.weight(1f) else Modifier)
                .testTag(tag + if (value) "-chat" else "-terminal")) {
            Text(t(value.form), fontSize = if (wide) 15.sp else 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
        }
    }
}
