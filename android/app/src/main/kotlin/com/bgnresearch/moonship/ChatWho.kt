package com.bgnresearch.moonship

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.IntrinsicMeasurable
import androidx.compose.ui.layout.IntrinsicMeasureScope
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.layout.MultiContentMeasurePolicy
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatOption
import com.bgnresearch.moonship.bridge.ChatState
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuGroup
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import java.util.Locale

/** An older chat's own mode in one word: "Asks" for "Ask before edits". None where the mode is the agent's own or short already. */
internal object ChatModeWord {
    fun short(english: String): Int? = when (english) {
        "Ask before edits" -> R.string.who_asks_word
        "Edit automatically", "Edit without asking", "Accept edits" -> R.string.who_edits_word
        "Plan first", "Plan mode" -> R.string.who_plan
        "Auto mode" -> R.string.who_auto
        "Bypass permissions", "Full access" -> R.string.who_full
        else -> null
    }
}

/** The mode in one word, beside its sign: "Plan" while it plans first, else what it does unasked; one of its own by its name. */
internal fun modeWord(chat: ChatState?): Pair<Int?, String> {
    val access = Access.of(chat)
    val own = (if (access == null) chat?.option("mode")?.shown else access.shown).orEmpty()
    return when {
        access?.plan?.on == true -> R.string.who_plan to ""
        access?.current != null -> when (access.current) {
            "ask" -> R.string.who_asks_word
            "edits" -> R.string.who_edits_word
            "auto" -> R.string.who_auto
            else -> R.string.who_full
        } to ""
        else -> ChatModeWord.short(own) to own
    }
}

/** From this share on the conversation is said to be nearly full. */
internal const val FULL = 80

internal fun nearlyFull(chat: ChatState?): Int? {
    val used = chat?.used?.takeIf { it > 0 } ?: return null
    val of = chat.of?.takeIf { it > 0 } ?: return null
    return fullness(used, of, Locale.ROOT).third.takeIf { it >= FULL }?.coerceAtMost(100)
}

/** A choice under the field's words: its [sign], and beside it the first of [words] that is whole there, or none of them. */
@Composable
internal fun FieldChip(words: List<String>, name: String, state: String, tag: String, press: () -> Unit, sign: @Composable () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val ground = ink.text.copy(alpha = .06f)
    Layout(listOf(sign) + words.map { word -> @Composable {
        Text(word, Modifier.clearAndSetSemantics {}, color = ink.muted, style = Type.second.copy(fontWeight = FontWeight.Medium), softWrap = false, maxLines = 1)
    } }, Modifier.clickable(source, null, role = Role.Button, onClick = press).semantics {
        contentDescription = name
        stateDescription = state
    }.testTag(tag).padding(horizontal = 2.dp, vertical = (Measure.target - CHIP) / 2).clip(CircleShape).background(ground).indication(source, LocalIndication.current),
        ChipPolicy)
}

/** What of a chip is seen, and what the finger has over and under that. */
private val CHIP = 34.dp

/** As wide as the first of its words that has room, or as its sign alone. */
private object ChipPolicy : MultiContentMeasurePolicy {
    private fun Density.around(sign: Int) = maxOf(CHIP.roundToPx(), sign + 8.dp.roundToPx())
    private fun Density.with(sign: Int, words: Int) = 7.dp.roundToPx() + sign + 5.dp.roundToPx() + words + 11.dp.roundToPx()

    override fun MeasureScope.measure(measurables: List<List<Measurable>>, constraints: Constraints): MeasureResult {
        val sign = measurables[0].first().measure(Constraints())
        val word = measurables.drop(1).firstOrNull { with(sign.width, it.first().maxIntrinsicWidth(Constraints.Infinity)) <= constraints.maxWidth }?.first()?.measure(Constraints())
        val high = CHIP.roundToPx()
        val wide = if (word == null) around(sign.width) else with(sign.width, word.width)
        return layout(wide, high) {
            sign.placeRelative(if (word == null) (wide - sign.width) / 2 else 7.dp.roundToPx(), (high - sign.height) / 2)
            word?.placeRelative(7.dp.roundToPx() + sign.width + 5.dp.roundToPx(), (high - word.height) / 2)
        }
    }

    override fun IntrinsicMeasureScope.minIntrinsicWidth(measurables: List<List<IntrinsicMeasurable>>, height: Int) = around(measurables[0].first().maxIntrinsicWidth(Constraints.Infinity))
    override fun IntrinsicMeasureScope.maxIntrinsicWidth(measurables: List<List<IntrinsicMeasurable>>, height: Int) = measurables[0].first().maxIntrinsicWidth(Constraints.Infinity).let { sign ->
        measurables.getOrNull(1)?.first()?.let { with(sign, it.maxIntrinsicWidth(Constraints.Infinity)) } ?: around(sign)
    }
}

/** Who answers and how, under the words: the agent's mark, and beside it its model and how hard it thinks, or the model alone, as there is room. An amber dot on the
 * mark says that its plan or the conversation has little left. A press opens the one menu of the account and of what it starts with. */
@Composable
internal fun WhoAnswers(room: ChatRoom, modifier: Modifier = Modifier, opens: (FootPage) -> Unit) {
    val chat = room.state ?: return
    val host = room.host
    val agent = ChatStart.agent(host.facts[room.terminal], room.hello?.agent)
    val account = ChatStart.account(host.sidebar.profiles[room.terminal], agent)
    val profile = host.agentProfiles?.firstOrNull { it.id == account }
    // Its plan is asked for once where it was not read yet.
    LaunchedEffect(profile?.usageOf) {
        val id = profile?.usageOf ?: return@LaunchedEffect
        if (host.plans[id] == null) host.readPlan(id)
    }
    val now = clockOf(host, 15_000) / 1_000
    val gone = profile != null && host.usedUp(profile, chat.option("model"), now) != null
    val full = nearlyFull(chat)
    val say = appWords()
    val answers = host.accountOf(room, say)
    val name = profile?.title ?: agent?.label ?: room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent)
    val (model, effort) = listOf("model", "effort").map { id -> chat.option(id)?.shown?.let { said(it) }?.ifEmpty { null } }
    val state = listOfNotNull(model, effort, if (gone) t(R.string.plan_used) else null, if (full != null) t(R.string.who_little_left) else null).joinToString(", ")
    var open by remember(room) { mutableStateOf(false) }
    Box(modifier) {
        // One that told of no model yet stands there by its name.
        FieldChip(listOfNotNull(if (model != null && effort != null) "$model · $effort" else null, model ?: agent?.label), name, state, "chat-options", { open = true }) {
            Box(Modifier.size(MARK.grown()), contentAlignment = Alignment.Center) {
                MakerMark(agent, MARK.grown(), makerInks(agent).second)
                if (gone || full != null || answers?.low == true) Box(Modifier.align(Alignment.TopEnd).size(7.dp).clip(CircleShape).background(ink.warning))
            }
        }
        val locale = LocalConfiguration.current.locales[0]
        val said = plainly()
        val others = agentHereRows(LocalFleet.current, room)
        MenuPopup(open, { open = false }) {
            if (answers != null) group { accountRow(answers) { opens(FootPage.Agent) } }
            whoRows(room, chat, gone, full, locale, said, opens)
            others?.invoke(this)
        }
    }
}

/** What the agent may do unasked, beside who answers: a sign, and its word where there is room. A press opens its modes. */
@Composable
internal fun WhatItMay(room: ChatRoom, modifier: Modifier = Modifier, opens: (FootPage) -> Unit) {
    val chat = room.state ?: return
    if (chat.option("mode") == null) return
    val access = Access.of(chat)
    val (key, own) = modeWord(chat)
    val word = (key?.let { t(it) } ?: said(own)).ifEmpty { null } ?: return
    val kind = if (access?.plan?.on == true) "plan" else access?.current
    var open by remember(room) { mutableStateOf(false) }
    var gives by remember(room) { mutableStateOf<String?>(null) }
    val name = room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent)
    Box(modifier) {
        FieldChip(listOf(word), t(R.string.who_may), if (access?.plan?.on == true) t(R.string.access_plan) else access?.name()?.ifEmpty { null } ?: word, "chat-mode", { open = true }) {
            Glyph(Access.sign(kind), tint = if (kind == "full") ink.danger else ink.muted, size = 16.dp.grown())
        }
        val said = plainly()
        MenuPopup(open, { open = false }) { mayRows(room, chat, access, said, { gives = it }, opens) }
    }
    gives?.let { id ->
        AskBeside(t(R.string.who_give_full, name), listOf(Answer(t(R.string.access_full_give), "access-full-give") { room.option("mode", id) }), { gives = null },
            "access-full-ask", listOf(t(R.string.access_full_body, name)))
    }
}

/** The engine's words in the phone's language, for a menu, which has no page of its own to say them on. */
@Composable
private fun plainly(): (String) -> String {
    val locale = LocalConfiguration.current.locales[0]
    val context = LocalContext.current
    return { words -> if (locale.language != "tr" || words.isEmpty()) words else EngineWords.of(context, locale.language)?.sentences(words) ?: words }
}

/** The mark in its chip. */
private val MARK = 20.dp

/** Which account answers, and what its plan has left: a press shows when each part of it begins anew. */
internal fun MenuGroup.accountRow(account: ChatAccount, press: () -> Unit) =
    item(account.profile.title, G.Gauge, "chat-account", account.left, mark = if (account.low) ({ AccessDot("edits") }) else null, onClick = press)

/** What the mark's menu holds: the model, how hard it thinks and what else the agent has to choose. What cannot be chosen now says why. */
private fun MenuRows.whoRows(room: ChatRoom, chat: ChatState, gone: Boolean, full: Int?, locale: Locale, said: (String) -> String, opens: (FootPage) -> Unit) {
    if (gone) group { item(t(R.string.plan_used), tag = "who-plan", mark = { AccessDot("edits") }) { opens(FootPage.Starts) } }
    if (full != null) {
        val (held, most, part) = fullness(chat.used ?: 0, chat.of ?: 1, locale)
        val holds = t(R.string.chat_fullness, held, most, part)
        // What helps is offered at once; where the agent has nothing for that, what fills it is seen.
        if ("compact" in chat.can) group(t(R.string.who_little_left)) {
            item(t(R.string.panel_compact), G.Shrink, "who-compact", holds, enabled = room.there && !room.compacting) { room.compact() }
        } else group {
            item(t(R.string.who_little_left), tag = "who-context", note = holds, enabled = tellsRoom(chat.can), mark = { AccessDot("edits") }) { opens(FootPage.Context) }
        }
    }
    awayRow(room)
    group {
        for (option in chat.options) if (option.id != "mode") more(if (option.id == "thinking") t(R.string.panel_thinking) else said(option.name),
            when (option.id) { "model" -> G.Bot; "effort" -> G.Gauge; else -> G.SlidersHorizontal }, "chat-${option.id}",
            option.why?.let(said) ?: listOfNotNull(said(option.shown).ifEmpty { null }, if (option.locked) t(R.string.chat_locked) else null).joinToString(" · ").ifEmpty { null }, !option.locked) {
            group { choices(room, option, said) { t(R.string.who_own, it) } }
        }
    }
}

/** What is chosen while nobody hears it would hold later, for a conversation that has gone on. */
private fun MenuRows.awayRow(room: ChatRoom) {
    if (!room.there) group { item(if (room.host.online) t(R.string.chat_catching_up) else t(R.string.kit_offline, visibleText(room.host.profile.name)), tag = "who-away", enabled = false) {} }
}

/** What the agent may do unasked, and the way to what each of these lets it do. */
private fun MenuRows.mayRows(room: ChatRoom, chat: ChatState, access: Access?, said: (String) -> String, give: (String) -> Unit, opens: (FootPage) -> Unit) {
    val there = room.there
    awayRow(room)
    if (access != null) group {
        val planning = access.plan?.on == true
        fun way(way: Access.Way) = item(t(Access.words(way.kind)), tag = "access-${way.kind}", note = way.why?.let(said), chosen = way.kind == access.current && !planning,
            enabled = there && !access.locked && way.why == null, mark = { AccessDot(way.kind) }) { if (way.kind == "full" && access.current != way.kind) give(way.id) else room.option("mode", way.id) }
        // Plan stands after what still asks and before what decides alone.
        val (asks, alone) = access.choices.partition { it.kind == "ask" || it.kind == "edits" }
        for (one in asks) way(one)
        access.plan?.let { plan ->
            item(t(R.string.access_plan), tag = "access-plan", note = plan.why?.let(said), chosen = planning, enabled = there && !access.locked && plan.why == null, mark = { AccessDot("ask") }) {
                room.option("mode", plan.id)
            }
        }
        for (one in alone) way(one)
        if (access.locked) item(access.why?.let(said) ?: t(R.string.chat_locked), tag = "access-why", enabled = false) {}
    } else chat.option("mode")?.let { mode -> group(said(mode.name)) {
        choices(room, mode, said) { t(R.string.who_own, it) }
        if (mode.locked) item(mode.why?.let(said) ?: t(R.string.chat_locked), tag = "mode-why", enabled = false) {}
    } }
    if (access != null) group {
        access.beginning?.takeIf { !it.holds }?.let { begins ->
            item(t(R.string.access_begins_make, t(Access.words(begins.kind))), G.Check, "access-begins", note = visibleText(begins.of), enabled = there) { room.begins(begins.kind) }
        }
        item(t(R.string.who_may_more), G.Hand, "chat-may") { opens(FootPage.May) }
    }
}

private fun MenuGroup.choices(room: ChatRoom, option: ChatOption, said: (String) -> String, own: (String) -> String) {
    for (choice in option.choices) item(said(choice.name.ifEmpty { choice.id }).let { if (choice.id == option.own) own(it) else it }, tag = "option-${option.id}-${choice.id}",
        note = (choice.why ?: choice.about)?.let(said), chosen = choice.id == option.holds, enabled = room.there && !option.locked && choice.why == null) { room.option(option.id, choice.id) }
}

/** What each mode lets the agent do unasked, each with its line. */
@Composable
internal fun MaySheet(room: ChatRoom, close: () -> Unit) {
    val access = Access.of(room.state) ?: return
    Sheet(t(R.string.who_may), close) { Column { AccessSection(room, access, close) } }
}
