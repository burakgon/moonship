package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import java.util.Locale

/** The agent's panels on the phone (0.29, talk/panels): Status, Context, To-dos and MCP Servers, each a sheet as high as what
 * it holds. Each is asked when it opens, only where the chat's `can` has its word; an answer may take its time. */
@Composable
internal fun ChatPanel(room: ChatRoom) {
    val at = room.panel ?: return
    val close = { room.panel = null }
    LaunchedEffect(room, at) { if (at != "todos") room.look(at) }
    val name = room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent)
    val title = when (at) {
        "status" -> t(R.string.panel_status, name)
        "context" -> t(R.string.panel_context)
        "mcp" -> t(R.string.panel_mcp)
        else -> room.plan()?.let { planSteps(it) }?.takeIf { it.isNotEmpty() }
            ?.let { steps -> t(R.string.todos_title, steps.count { it.optString("state") == "done" }, steps.size) } ?: t(R.string.panel_todos)
    }
    Sheet(title, close) {
        PanelBody(room, at)
    }
}

/** What one panel says: in its sheet, or in a wide screen's third column under About (0.31). */
@Composable
internal fun PanelBody(room: ChatRoom, at: String) {
    Column(Modifier.fillMaxWidth().testTag("panel-$at"), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        val told = room.panels[at]
        when {
            at == "todos" -> Todos(room)
            told == null && room.reading == at -> Box(Modifier.fillMaxWidth().padding(20.dp), contentAlignment = Alignment.Center) { WorkSign(size = 20.dp) }
            told == null -> Text(room.problem?.let { said(it) } ?: t(R.string.panel_not_told), color = ink.muted, fontSize = 15.sp)
            at == "status" -> Status(room, told)
            at == "context" -> Context(room, told)
            at == "mcp" -> Servers(room, told)
        }
    }
}

@Composable
private fun PanelRow(title: String, value: String = "", note: String = "", dot: Color? = null, code: Boolean = false,
    modifier: Modifier = Modifier, trailing: @Composable () -> Unit = {}) {
    Row(modifier.fillMaxWidth().heightIn(min = 44.dp).padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        if (dot != null) {
            Box(Modifier.size(8.dp).clip(CircleShape).background(dot))
            Spacer(Modifier.width(12.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(title, color = ink.text, fontSize = 15.5.sp, fontFamily = if (code) FontFamily.Monospace else null, maxLines = 2,
                overflow = TextOverflow.Ellipsis)
            if (note.isNotEmpty()) Text(note, color = ink.muted, fontSize = 13.5.sp, lineHeight = 18.sp, maxLines = 3, overflow = TextOverflow.Ellipsis)
        }
        if (value.isNotEmpty()) Text(value, Modifier.padding(start = 12.dp), color = ink.muted, fontSize = 14.5.sp, maxLines = 2)
        trailing()
    }
}

@Composable
private fun Heading(words: String) {
    Text(words, Modifier.padding(top = 12.dp, bottom = 2.dp), color = ink.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
}

@Composable
private fun PanelButton(words: String, tag: String, press: () -> Unit) {
    Box(Modifier.heightIn(min = 40.dp).clip(RoundedCornerShape(10.dp)).background(ink.text.copy(alpha = .08f))
        .clickable(role = Role.Button, onClick = press).padding(horizontal = 12.dp).testTag(tag), contentAlignment = Alignment.Center) {
        Text(words, color = ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1)
    }
}

private fun JSONObject.text(key: String) = (opt(key) as? String)?.takeIf { it.isNotBlank() }
private fun JSONObject.number(key: String) = (opt(key) as? Number)?.toDouble()?.takeIf { it.isFinite() && it >= 0 }

@Composable
private fun locale(): Locale = androidx.compose.ui.platform.LocalConfiguration.current.locales[0]

/** Version, account, folder and branch, the conversation's id; then what holds now: model, mode, thinking, context, what was
 * used, and the plan left. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Status(room: ChatRoom, told: JSONObject) {
    val chat = room.state
    val locale = locale()
    val clipboard = LocalClipboardManager.current
    val agent = room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent)
    PanelRow(agent, told.text("version")?.let { t(R.string.panel_version, it) }.orEmpty())
    val account = listOfNotNull(told.text("email"), told.text("plan")).joinToString(" · ")
    val profile = told.text("profile")
    if (profile != null) PanelRow(profile, account) else if (account.isNotEmpty()) PanelRow(t(R.string.panel_account), account)
    (told.text("place") ?: told.text("folder"))?.let { folder ->
        PanelRow(folder, told.text("branch")?.let { t(R.string.panel_on_branch, it) }.orEmpty(), code = true)
    }
    told.text("session")?.let { session ->
        PanelRow(t(R.string.panel_conversation), note = session) {
            PanelButton(t(R.string.copy), "panel-copy-session") { clipboard.setText(AnnotatedString(session)) }
        }
    }
    Heading(t(R.string.panel_now))
    chat?.option("model")?.let { model ->
        PanelRow(t(R.string.panel_model), said(model.shown) + (chat.option("effort")?.let { " · " + said(it.shown) } ?: ""), dot = ink.quiet)
    }
    chat?.option("mode")?.let { mode ->
        val access = Access.of(chat)
        PanelRow(t(R.string.panel_mode), access?.name() ?: said(mode.shown), dot = ink.quiet)
    }
    chat?.option("thinking")?.let { thinking ->
        PanelRow(t(R.string.panel_thinking), t(if (thinking.value == "off") R.string.panel_off else R.string.panel_on), dot = ink.quiet)
    }
    val used = chat?.used
    val of = chat?.of?.takeIf { it > 0 }
    if (used != null && of != null) PanelRow(t(R.string.panel_context),
        t(R.string.panel_context_value, shortCount(used, locale), shortCount(of, locale), shortCount((of - used).coerceAtLeast(0), locale)),
        dot = if (used * 10 >= of * 8) ink.warning else ink.quiet)
    chat?.usage?.let { usage ->
        val said = listOfNotNull(
            usage.cost?.takeIf { it > 0 }?.let { String.format(Locale.US, "$%.2f", it) },
            usage.input?.let { t(R.string.panel_in, shortCount(it, locale)) },
            usage.output?.let { t(R.string.panel_out, shortCount(it, locale)) },
        )
        if (said.isNotEmpty()) PanelRow(t(R.string.panel_used), said.joinToString(" · "), dot = ink.quiet)
    }
    room.host.profileOf(room)?.let { room.host.reading(it)?.shown }?.let { window ->
        PanelRow(t(R.string.panel_plan_left), "${window.left}%", dot = if (window.left < 20) ink.warning else ink.quiet)
    }
    // The other panels this chat has.
    val others = listOfNotNull("context".takeIf { "context" in chat?.can.orEmpty() }, "mcp".takeIf { "mcp" in chat?.can.orEmpty() },
        "todos".takeIf { room.hello?.agent in setOf("claude", "codex") })
    if (others.isNotEmpty()) FlowRow(Modifier.padding(top = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (other in others) PanelButton(t(when (other) { "context" -> R.string.panel_context; "mcp" -> R.string.panel_mcp; else -> R.string.panel_todos }),
            "panel-go-$other") { room.panel = other }
    }
}

/** What fills the conversation's room, by kind; the memory files in it; Compact. */
@Composable
private fun Context(room: ChatRoom, told: JSONObject) {
    val locale = locale()
    val used = told.number("used")
    val of = told.number("of")?.takeIf { it > 0 }
    if (used == null || of == null) {
        Text(t(R.string.panel_context_none, room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent)), color = ink.text, fontSize = 15.sp)
        return
    }
    PanelRow(t(R.string.panel_context_used, shortCount(used.toLong(), locale), shortCount(of.toLong(), locale), (used / of * 100).toInt()),
        told.number("compacts")?.let { t(R.string.panel_compacts_at, shortCount(it.toLong(), locale)) }.orEmpty())
    // The room as a bar of its kinds.
    val kinds = told.optJSONArray("kinds")?.let { a -> (0 until minOf(a.length(), 32)).mapNotNull { a.optJSONObject(it) } }.orEmpty()
    val inks = listOf(ink.tint, ink.good, ink.warning, Color(0xFFBF5AF2), Color(0xFF4CBEF0), Color(0xFFFF5FA8), ink.danger, ink.muted)
    Row(Modifier.fillMaxWidth().padding(vertical = 6.dp).height(10.dp).clip(RoundedCornerShape(5.dp)).background(ink.text.copy(alpha = .08f))) {
        for ((index, kind) in kinds.withIndex()) {
            val share = ((kind.number("tokens") ?: 0.0) / of).toFloat().coerceIn(0f, 1f)
            if (share > 0f) Box(Modifier.weight(share).height(10.dp).background(inks[index % inks.size]))
        }
        val free = (1f - (used / of).toFloat()).coerceIn(0f, 1f)
        if (free > 0f) Spacer(Modifier.weight(free))
    }
    for ((index, kind) in kinds.withIndex()) {
        val tokens = kind.number("tokens") ?: 0.0
        PanelRow(said(kind.text("name").orEmpty()), "${shortCount(tokens.toLong(), locale)} · ${(tokens / of * 100).toInt()}%",
            note = if (kind.optBoolean("later")) t(R.string.panel_later) else "", dot = inks[index % inks.size])
    }
    val free = (of - used).coerceAtLeast(0.0)
    PanelRow(t(R.string.panel_free), "${shortCount(free.toLong(), locale)} · ${(free / of * 100).toInt()}%", dot = ink.quiet)
    val files = told.optJSONArray("files")?.let { a -> (0 until minOf(a.length(), 64)).mapNotNull { a.optJSONObject(it) } }.orEmpty()
    if (files.isNotEmpty()) {
        Heading(t(R.string.panel_memory_files))
        for (file in files) PanelRow(file.text("shown") ?: file.text("path").orEmpty(), shortCount((file.number("tokens") ?: 0.0).toLong(), locale), code = true)
    }
    if ("compact" in room.state?.can.orEmpty()) Row(Modifier.padding(top = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(t(R.string.panel_compact_line), Modifier.weight(1f), color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
        Spacer(Modifier.width(10.dp))
        PanelButton(t(R.string.panel_compact), "panel-compact") { room.compact(); room.panel = null }
    }
}

/** The plan of the conversation, as its last list of steps has it. */
@Composable
private fun Todos(room: ChatRoom) {
    val steps = room.items.lastOrNull { it.kind == "plan" }?.let(::planSteps).orEmpty()
    if (steps.isEmpty()) Text(t(R.string.panel_todos_none), color = ink.muted, fontSize = 15.sp, lineHeight = 21.sp)
    else PlanList(steps)
}

/** The MCP servers of the conversation: each with its state, where it is set up, its tools; turned on or off, reconnected. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Servers(room: ChatRoom, told: JSONObject) {
    val servers = told.optJSONArray("servers")?.let { a -> (0 until minOf(a.length(), 128)).mapNotNull { a.optJSONObject(it) } }.orEmpty()
    if (servers.isEmpty()) {
        Text(t(R.string.panel_mcp_none), color = ink.text, fontSize = 15.sp)
        Text(t(if (room.hello?.agent == "codex") R.string.panel_mcp_how_codex else R.string.panel_mcp_how), color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
        PanelButton(t(R.string.panel_refresh), "panel-refresh") { room.look("mcp") }
        return
    }
    val on = servers.count { it.text("state") == "on" }
    Heading(t(R.string.panel_mcp_connected, on, servers.size))
    var open by remember { mutableStateOf<String?>(null) }
    for (server in servers) {
        val name = server.text("name") ?: continue
        val state = server.text("state").orEmpty()
        val (words, tone) = when (state) {
            "on" -> R.string.mcp_on to ink.good
            "signin" -> R.string.mcp_signin to ink.warning
            "starting" -> R.string.mcp_starting to ink.tint
            "off" -> R.string.mcp_off to ink.quiet
            "ready" -> R.string.mcp_ready to ink.quiet
            else -> R.string.mcp_failed to ink.danger
        }
        val can = server.optJSONArray("can")?.let { a -> (0 until a.length()).map { a.optString(it) } }.orEmpty().toSet()
        val tools = server.optJSONArray("tools")?.let { a -> (0 until minOf(a.length(), 256)).mapNotNull { a.optJSONObject(it) } }.orEmpty()
        val note = listOfNotNull(t(words), server.text("why")?.let { said(it) }, where(server.text("where"))).joinToString(" · ")
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable(enabled = tools.isNotEmpty(), role = Role.Button) {
            open = if (open == name) null else name
        }.testTag("mcp-$name")) {
            PanelRow(name, if (tools.isEmpty()) "" else pluralStringResource(R.plurals.mcp_tools, tools.size, tools.size), note, dot = tone)
            FlowRow(Modifier.padding(start = 20.dp, bottom = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                if ("toggle" in can) {
                    if (state == "off") PanelButton(t(R.string.mcp_turn_on), "mcp-on-$name") { room.mcp(name, "on") }
                    else PanelButton(t(R.string.mcp_turn_off), "mcp-off-$name") { room.mcp(name, "off") }
                }
                if ("reconnect" in can) PanelButton(t(if (room.hello?.agent == "codex") R.string.mcp_read_again else R.string.mcp_reconnect),
                    "mcp-reconnect-$name") { room.mcp(name, "reconnect") }
            }
            if (open == name) for (tool in tools) PanelRow(tool.text("name").orEmpty(), note = tool.text("about")?.let { said(it) }.orEmpty(),
                code = true, modifier = Modifier.padding(start = 20.dp))
        }
    }
    room.problem?.let { Text(said(it), Modifier.padding(top = 6.dp), color = ink.muted, fontSize = 14.sp) }
}

@Composable
private fun where(word: String?): String? = when (word) {
    "user" -> t(R.string.mcp_where_user)
    "project" -> t(R.string.mcp_where_project)
    "local" -> t(R.string.mcp_where_local)
    "managed", "enterprise" -> t(R.string.mcp_where_managed)
    "claudeai" -> "Claude.ai"
    "dynamic" -> t(R.string.mcp_where_dynamic)
    else -> null
}
