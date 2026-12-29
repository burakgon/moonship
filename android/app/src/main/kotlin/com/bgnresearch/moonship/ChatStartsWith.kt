package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.ChatOption
import com.bgnresearch.moonship.bridge.Facts
import com.bgnresearch.moonship.kit.SwitchRow
import com.bgnresearch.moonship.kit.Type

/** Which profile a chat runs in, and its agent. */
internal object ChatStart {
    /** The agent of a chat: by what its Terminal tells of itself, else by the name its hello gives (antigravity is agy). */
    fun agent(facts: Facts?, hello: String?): AgentProgram? =
        facts?.let { AgentProgram.told(it.app, it.program) } ?: AgentProgram.entries.firstOrNull { it.chatName == hello || it.command == hello }

    /** The profile a chat's Terminal runs in: the one the Sidebar names for it, else the agent's own. */
    fun account(named: String?, agent: AgentProgram?): String = named?.ifEmpty { null } ?: agent?.command.orEmpty()

    /** The choices of an option of the chat's own, as it names them. */
    @Composable
    fun choices(option: ChatOption?): List<MenuChoice> = option?.choices.orEmpty().map { MenuChoice(it.id, said(it.name.ifEmpty { it.id }), it.why?.let { why -> saidSentences(why) }) }
}

/** The third form of the picker, for a chat that is there: the profile as its heading, what it starts with by the chat's own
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
                modelLocked = !room.there || model == null || model.locked, effortLocked = !room.there || effort?.locked == true,
                modelWhy = model?.why?.let { saidSentences(it) }, effortWhy = effort?.why?.let { saidSentences(it) },
                tags = "chat-start-model" to "chat-start-effort",
            )
            // What can be on or off, as the program names it.
            for (one in SWITCHES.mapNotNull { chat?.option(it) }) {
                SwitchRow(if (one.id == "thinking") t(R.string.panel_thinking) else said(one.name), one.value == "on", Modifier.padding(top = 4.dp), "chat-start-${one.id}", enabled = room.there && !one.locked) { room.option(one.id, if (it) "on" else "off") }
                (one.why ?: one.choices.firstOrNull { it.id == "on" }?.about)?.let { Text(saidSentences(it), Modifier.padding(horizontal = 16.dp), color = ink.muted, style = Type.small) }
            }
            if (profile != null && agent != null) PlanSection(host.reading(profile), agent, host.clockNow, Modifier.testTag("chat-start-plan"))
        }
    }
}

/** The choices of a chat that are on or off. */
private val SWITCHES = listOf("fast", "ultracode", "thinking")
