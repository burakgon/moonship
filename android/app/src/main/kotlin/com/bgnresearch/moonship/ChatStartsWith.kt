package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.ChatOption
import com.bgnresearch.moonship.bridge.Facts

/** Which profile a chat runs in, and its agent. */
internal object ChatStart {
    /** The agent of a chat: by what its Terminal tells of itself, else by the name its hello gives (antigravity is agy). */
    fun agent(facts: Facts?, hello: String?): AgentProgram? =
        facts?.let { AgentProgram.told(it.app, it.program) } ?: AgentProgram.entries.firstOrNull { it.chatName == hello || it.command == hello }

    /** The profile a chat's Terminal runs in: the one the Sidebar names for it, else the agent's own. */
    fun account(named: String?, agent: AgentProgram?): String = named?.ifEmpty { null } ?: agent?.command.orEmpty()

    /** The choices of an option of the chat's own, as it names them. */
    @Composable
    fun choices(option: ChatOption?): List<MenuChoice> = option?.choices.orEmpty().map { MenuChoice(it.id, said(it.name.ifEmpty { it.id })) }
}

/** The chip of a chat's model: the agent's tile, the model, the effort in the second ink, and the ring of the profile the chat
 * runs in. A press opens what it starts with. */
@Composable
internal fun ChatModelChip(room: ChatRoom, model: ChatOption, effort: ChatOption?, mark: Boolean = false, open: () -> Unit) {
    val host = room.host
    val agent = ChatStart.agent(host.facts[room.terminal], room.hello?.agent)
    val account = ChatStart.account(host.sidebar.profiles[room.terminal], agent)
    val profile = host.agentProfiles?.firstOrNull { it.id == account }
    val say = appWords()
    val left = profile?.let { host.planLeft(it, say) } ?: PlanLeft.None
    // The ring of its profile: asked once while it is seen, where none was read.
    LaunchedEffect(profile?.usageOf) {
        val id = profile?.usageOf ?: return@LaunchedEffect
        if (host.plans[id] == null) host.readPlan(id)
    }
    val main = said(model.shown).ifEmpty { t(R.string.new_tab_default) }
    val dim = effort?.shown?.let { said(it) }.orEmpty()
    val name = profile?.title ?: agent?.label ?: main
    val value = listOf(main, dim, profile?.let { PlanWords.row(host.reading(it), say)?.first }.orEmpty()).filter { it.isNotEmpty() }.joinToString(", ")
    Row(Modifier.heightIn(min = 36.dp).clip(RoundedCornerShape(18.dp)).background(ink.text.copy(alpha = .08f))
        .clickable(role = Role.Button, onClick = open)
        .semantics(mergeDescendants = true) {
            contentDescription = name
            stateDescription = value
        }.testTag("chat-model").padding(start = 7.dp, end = if (mark) 8.dp else 11.dp)
        .then(if (mark) Modifier.heightIn(min = 38.dp) else Modifier),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(if (mark) 5.dp else 7.dp)) {
        AgentTile(agent, 22.dp)
        // As its mark only, in a composer of one row: the words are heard, and seen once it opens.
        if (!mark) Row(Modifier.weight(1f, fill = false).clearAndSetSemantics {}, horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Text(main, Modifier.weight(1f, fill = false), color = ink.text, fontSize = 14.5.sp, fontWeight = FontWeight.Medium, maxLines = 1,
                overflow = TextOverflow.Ellipsis)
            if (dim.isNotEmpty()) Text(dim, color = ink.muted, fontSize = 14.5.sp, maxLines = 1, softWrap = false)
        }
        PlanRing(left, 15.dp)
    }
}

/** The third form of the picker, from a chat's chip: the profile as its heading, what it starts with by the chat's own
 * options, and its plan. No list of profiles: a conversation stays with its profile. No arguments. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ChatStartsWith(room: ChatRoom, close: () -> Unit) {
    val host = room.host
    val agent = ChatStart.agent(host.facts[room.terminal], room.hello?.agent)
    val account = ChatStart.account(host.sidebar.profiles[room.terminal], agent)
    val profile = host.agentProfiles?.firstOrNull { it.id == account }
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    LaunchedEffect(profile?.usageOf) { profile?.usageOf?.let { host.readPlan(it) } }
    val chat = room.state
    val model = chat?.option("model")
    val effort = chat?.option("effort")
    val default = t(R.string.new_tab_default)
    val modelShown = model?.shown?.let { said(it) }?.ifEmpty { null } ?: default
    val effortShown = effort?.shown?.let { said(it) }?.ifEmpty { null } ?: default
    ModalBottomSheet(onDismissRequest = close, sheetState = state, containerColor = ink.sheet, contentColor = ink.text, sheetMaxWidth = 560.dp,
        modifier = Modifier.sheetEdge().testTag("chat-start-sheet")) {
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            if (agent != null) ProfileHead(agent, profile?.account.orEmpty(), Modifier.weight(1f))
            else Spacer(Modifier.weight(1f))
            val done = t(R.string.done)
            Box(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button, onClick = close)
                .semantics { contentDescription = done }.testTag("chat-start-done").padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
                Text(done, color = ink.tint, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
            }
        }
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 18.dp)) {
            if (model != null || effort != null) StartsWithRows(
                ChatStart.choices(model), model?.value.orEmpty(), modelShown, { if (model?.locked != true) room.option("model", it) },
                if (effort == null) emptyList() else ChatStart.choices(effort), effort?.value.orEmpty(), effortShown,
                { if (effort?.locked != true) room.option("effort", it) },
                modelLocked = model == null || model.locked, effortLocked = effort?.locked == true,
                tags = "chat-start-model" to "chat-start-effort",
            )
            if (profile != null && agent != null) PlanSection(host.reading(profile), agent, host.clockNow, Modifier.testTag("chat-start-plan"))
        }
    }
}
