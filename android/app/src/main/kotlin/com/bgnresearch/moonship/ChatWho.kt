package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.ui.layout.Layout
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

/** The mode in one word, beside the agent's mark: "Plan" while it plans first, else what it does unasked; one of its own by its name. */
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

/** Who answers, in the field's pill: the agent's mark, and beside it its mode in a word where the pill has the room. An amber dot on
 * it says that its plan or the conversation has little left. A press opens the one menu of what it may do and what it starts with. */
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
    val (key, own) = modeWord(chat)
    val word = key?.let { t(it) } ?: said(own)
    val name = profile?.title ?: agent?.label ?: room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent)
    val state = listOfNotNull(chat.option("model")?.shown?.let { said(it) }, chat.option("effort")?.shown?.let { said(it) }, word,
        if (gone) t(R.string.plan_used) else null, if (full != null) t(R.string.who_little_left) else null).filter { it.isNotEmpty() }.joinToString(", ")
    var open by remember(room) { mutableStateOf(false) }
    var gives by remember(room) { mutableStateOf<String?>(null) }
    Box(modifier) {
        Layout({
            Box(Modifier.size(MARK.grown()), contentAlignment = Alignment.Center) {
                MakerMark(agent, MARK.grown(), makerInks(agent).second)
                if (gone || full != null) Box(Modifier.align(Alignment.TopEnd).size(7.dp).clip(CircleShape).background(ink.warning))
            }
            Text(word, Modifier.clearAndSetSemantics {}, color = ink.muted, style = Type.second.copy(fontWeight = FontWeight.Medium), softWrap = false, maxLines = 1)
        }, Modifier.clip(CircleShape).clickable(role = Role.Button) { open = true }.semantics {
            contentDescription = name
            stateDescription = state
        }.testTag("chat-options")) { (signs, words), constraints ->
            val sign = signs.measure(Constraints())
            val side = (Measure.target.roundToPx() - sign.width) / 2
            val gap = 6.dp.roundToPx()
            val wide = words.maxIntrinsicWidth(Constraints.Infinity)
            val whole = side + sign.width + gap + wide + 10.dp.roundToPx()
            // The word only whole, and only where whoever measures this leaves it the room.
            val said = if (wide > 0 && whole <= constraints.maxWidth) words.measure(Constraints()) else null
            val high = Measure.target.roundToPx()
            layout(if (said == null) side * 2 + sign.width else whole, high) {
                sign.placeRelative(side, (high - sign.height) / 2)
                said?.placeRelative(side + sign.width + gap, (high - said.height) / 2)
            }
        }
        val locale = LocalConfiguration.current.locales[0]
        val context = LocalContext.current
        fun plain(words: String) = if (locale.language != "tr" || words.isEmpty()) words else EngineWords.of(context, locale.language)?.sentences(words) ?: words
        MenuPopup(open, { open = false }) { whoRows(room, chat, gone, full, locale, ::plain, { gives = it }, opens) }
    }
    gives?.let { id ->
        AskBeside(t(R.string.who_give_full, name), listOf(Answer(t(R.string.access_full_give), "access-full-give") { room.option("mode", id) }), { gives = null },
            "access-full-ask", listOf(t(R.string.access_full_body, name)))
    }
}

/** The mark in the pill. */
private val MARK = 20.dp

/** What the mark's menu holds: what it may do unasked, then the model, how hard it thinks and what else the agent has to choose. What cannot
 * be chosen now says why. */
private fun MenuRows.whoRows(room: ChatRoom, chat: ChatState, gone: Boolean, full: Int?, locale: Locale, said: (String) -> String, give: (String) -> Unit, opens: (FootPage) -> Unit) {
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
    val access = Access.of(chat)
    // What is chosen while nobody hears it would hold later, for a conversation that has gone on.
    val there = room.there
    if (!there) group { item(if (room.host.online) t(R.string.chat_catching_up) else t(R.string.kit_offline, visibleText(room.host.profile.name)), tag = "who-away", enabled = false) {} }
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
        choices(room, mode, said)
        if (mode.locked) item(mode.why?.let(said) ?: t(R.string.chat_locked), tag = "mode-why", enabled = false) {}
    } }
    group {
        for (option in chat.options) if (option.id != "mode") more(said(option.name),
            when (option.id) { "model" -> G.Bot; "effort" -> G.Gauge; else -> G.SlidersHorizontal }, "chat-${option.id}",
            option.why?.let(said) ?: listOfNotNull(said(option.shown).ifEmpty { null }, if (option.locked) t(R.string.chat_locked) else null).joinToString(" · ").ifEmpty { null }, !option.locked) {
            group { choices(room, option, said) }
        }
        if (access != null) item(t(R.string.who_may_more), G.Hand, "chat-may") { opens(FootPage.May) }
    }
}

private fun MenuGroup.choices(room: ChatRoom, option: ChatOption, said: (String) -> String) {
    for (choice in option.choices) item(said(choice.name.ifEmpty { choice.id }), tag = "option-${option.id}-${choice.id}", note = (choice.why ?: choice.about)?.let(said),
        chosen = choice.id == option.value, enabled = room.there && !option.locked && choice.why == null) { room.option(option.id, choice.id) }
}

/** What each mode lets the agent do unasked, each with its line. */
@Composable
internal fun MaySheet(room: ChatRoom, close: () -> Unit) {
    val access = Access.of(room.state) ?: return
    Sheet(t(R.string.who_may), close) { Column { AccessSection(room, access, close) } }
}
