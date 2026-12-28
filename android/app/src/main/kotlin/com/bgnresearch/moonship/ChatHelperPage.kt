package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.foot
import com.bgnresearch.moonship.kit.grown

/** What a sub-agent was given, said and did, read as a conversation of its own, over the chat it works for. Nobody writes to it. */
internal class HelperPage(val session: Session, val chat: ChatRoom, val step: String) : Panel {
    val host = session.host
    override val subject = listOf("helper", session, step)
}

/** Whether what [item], a sub-agent's step, was given, said and did can be read. */
internal val ChatItem.reads: Boolean get() = kind == "step" && json.optString("verb") == "agent" && json.optJSONObject("agent")?.opt("opens") == true

/** What a press on a sub-agent's step leads to: the Terminal it works in, or what it said and did; none where neither is there. */
internal fun Fleet.leads(session: Session, room: ChatRoom, item: ChatItem): (() -> Unit)? {
    if (item.kind != "step" || item.json.optString("verb") != "agent") return null
    val terminal = (item.json.opt("terminal") as? Number)?.toInt()
    // Its tab may have been closed since.
    if (terminal != null && room.host.sessions[terminal] != null) return { show(room.host, terminal) }
    return if (item.reads) ({ helper(session, room, item.id) }) else null
}

/** Opens what a sub-agent said and did: beside the chat where a wide screen has a column, else over it. */
internal fun Fleet.helper(session: Session, room: ChatRoom, step: String) {
    val chat = room.root
    chat.reads = step
    if (!session.active || !beside("helper")) open(HelperPage(session, chat, step))
}

@Composable
internal fun HelperScreen(fleet: Fleet, page: HelperPage) {
    val gone = page.host.sessions[page.session.id] !== page.session
    LaunchedEffect(gone) { if (gone) fleet.close(page) }
    Helper(fleet, page.session, page.chat, page.step, { fleet.close(page) }) { other ->
        fleet.close(page)
        fleet.helper(page.session, page.chat, other)
    }
}

/** The same in the column beside the work. */
@Composable
internal fun HelperColumn(fleet: Fleet, session: Session, chat: ChatRoom) {
    val step = chat.reads ?: return
    Helper(fleet, session, chat, step, null) { chat.reads = it }
}

@Composable
private fun Helper(fleet: Fleet, session: Session, chat: ChatRoom, step: String, leave: (() -> Unit)?, other: (String) -> Unit) = key(chat, step) {
    Attached(chat)
    LaunchedEffect(chat, chat.ready) { if (chat.ready && chat.helpers == null) chat.bringHelpers() }
    val state = remember(chat.host) { WorkspaceState(fleet, chat.host) }
    val room = remember(chat, step) { chat.inside(step) }
    val work = chat.helper(step)
    val others = helpersToRead(chat).take(30)
    val main = t(R.string.inside_main)
    val names = others.map { goesBy(it) to t(helperStands(it.state)) }
    Column(Modifier.fillMaxSize().testTag("chat-helper")) {
        PageHead(work?.let { visibleText(goesBy(it)) } ?: t(R.string.helpers_one), subtitle = work?.let { t(helperStands(it.state)) }, back = leave, tag = "helper", menu = {
            group { item(main, G.MessageSquareText, "helper-main") { if (leave != null) leave() else fleet.panelOf = "about" } }
            helperNames(others, names, step, other)
        })
        ChatScreen(state, session, room, Modifier.weight(1f))
    }
}

private fun MenuRows.helperNames(others: List<ChatItem>, names: List<Pair<String, String>>, step: String, other: (String) -> Unit) {
    if (others.isNotEmpty()) group {
        others.forEachIndexed { at, one ->
            item(visibleText(names[at].first), if (one.id == step) G.Check else G.Bot, "helper-other-${one.id}", note = names[at].second) { if (one.id != step) other(one.id) }
        }
    }
}

/** The sub-agents of [chat] that can be read, those at work first. */
internal fun helpersToRead(chat: ChatRoom): List<ChatItem> = everyHelper(chat).filter(ChatItem::reads).let { all -> all.filter { it.state == "doing" } + all.filter { it.state != "doing" } }

/** Every sub-agent the conversation had, as far as is known, the one that began last first: all of them once its program was asked. */
internal fun everyHelper(chat: ChatRoom): List<ChatItem> {
    val held = chat.items.filter { it.kind == "step" && it.json.optString("verb") == "agent" }.asReversed()
    val told = chat.helpers ?: return held
    val known = told.mapTo(HashSet()) { it.id }
    return held.filter { it.id !in known } + told
}

internal fun helperStands(state: String, asks: Boolean = false) = when (state) {
    "doing" -> if (asks) R.string.strip_asks else R.string.inside_works
    "failed" -> R.string.turn_failed
    "stopped" -> R.string.turn_stopped
    "waits" -> R.string.inside_waits
    "kept" -> R.string.inside_kept
    else -> R.string.finished
}

/** What is known of a sub-agent: its kind and its model, how many tokens it holds and how many tools it used. */
@Composable
internal fun helperFacts(item: ChatItem): List<String> {
    val agent = item.json.optJSONObject("agent") ?: return emptyList()
    val locale = LocalConfiguration.current.locales[0]
    val model = listOf(agent.text("model", 200), agent.text("effort", 100)).filter { it.isNotBlank() }.map { said(it) }.joinToString(" ")
    val uses = agent.optInt("uses")
    return listOfNotNull(agent.text("type", 200).ifBlank { null }?.takeIf { it != "workflow" }?.let(::visibleText), model.ifEmpty { null },
        agent.optLong("tokens").takeIf { it > 0 }?.let { t(R.string.inside_tokens, shortCount(it, locale)) }, if (uses > 0) pluralStringResource(R.plurals.inside_uses, uses, uses) else null)
}

/** In the place of the field: how it is and since when, its stop, and what it is. */
@Composable
internal fun HelperFoot(fleet: Fleet, session: Session, room: ChatRoom) {
    val chat = room.outer ?: return
    val work = chat.helper(room.step)
    val asks = room.state?.phase == "asking"
    Column(Modifier.fillMaxWidth().padding(horizontal = 8.dp).padding(bottom = Measure.gap).testTag("helper-foot"), Arrangement.spacedBy(Measure.gap)) {
        if (!room.host.online) ConnectionLine(fleet, room.host, tag = "helper-net")
        room.aloud?.let { AloudBar(it, Modifier) }
        FetchedLine(room, Modifier)
        room.problem?.let { NameText(saidSentences(it), Modifier.padding(horizontal = 4.dp), color = ink.danger, style = Type.second) }
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(Measure.corner)).background(Plane.field).padding(horizontal = 14.dp, vertical = 8.dp), Arrangement.spacedBy(2.dp)) {
            WordsAndEnd(Type.row, end = when {
                asks -> ({ WaitAction(t(R.string.show), "helper-asks") { if (fleet.panel is HelperPage) fleet.back() } })
                work?.state == "doing" && stops(work) -> ({ StepStop(chat, work, visibleText(goesBy(work))) })
                else -> null
            }) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    HelperSign(work?.state ?: "doing", asks)
                    Text(t(helperStands(work?.state ?: "doing", asks)), color = when { asks -> ink.warning; work?.state == "failed" -> ink.danger; else -> ink.text }, style = Type.row.copy(fontWeight = FontWeight.Medium))
                    if (work?.state == "doing") Since(room, chat.since(work)) else work?.json?.optLong("ms")?.takeIf { it >= 1_000 }?.let { Count(duration(it), ink.muted) }
                }
            }
            NameText((listOf(t(R.string.inside_read_only)) + work?.let { helperFacts(it) }.orEmpty()).joinToString(" · "), Modifier.testTag("helper-facts"), color = ink.muted, style = Type.second)
            work?.let { chat.actProblem[it.id] }?.let { NameText(saidSentences(it), color = ink.danger, style = Type.second) }
        }
    }
}

@Composable
internal fun HelperSign(state: String, asks: Boolean = false) {
    val size = 16.dp.grown()
    when (state) {
        "doing" -> StatusGlyph(if (asks) Status.Question else Status.Working, size = size, silent = true)
        "failed" -> StatusGlyph(Status.Failed, size = size, silent = true)
        "stopped" -> Glyph(G.CircleStop, tint = ink.muted, size = size)
        "waits", "kept" -> Glyph(G.Clock3, tint = ink.muted, size = size)
        else -> Glyph(G.CircleCheck, tint = ink.muted, size = size)
    }
}

/** The way out of a sub-agent that cannot be read: why, and once more. */
@Composable
internal fun HelperUnread(room: ChatRoom, words: String) = Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
    Column(Modifier.padding(32.dp).testTag("helper-problem"), Arrangement.spacedBy(Measure.gap), Alignment.CenterHorizontally) {
        NameText(saidSentences(words), color = ink.muted, style = Type.body)
        WordButton(t(R.string.kit_try_again), "helper-again", press = room::again)
    }
}
