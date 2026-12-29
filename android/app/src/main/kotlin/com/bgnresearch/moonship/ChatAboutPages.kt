package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.compacts
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.QUIET
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tagged
import kotlinx.coroutines.delay

/** The agent: what it tells of itself once it is asked, how it stands now, and where the conversation can go on from here. [leave] closes the whole of
 * About. */
@Composable
internal fun AboutAgent(fleet: Fleet, room: ChatRoom, leave: (() -> Unit)?, back: () -> Unit) {
    val host = room.host
    val told = room.tells.agent
    val asks = "status" in room.state?.can.orEmpty()
    LaunchedEffect(room, asks) { if (asks) told.read() }
    LaunchedEffect(host, host.interactive) { if (host.interactive && host.agentProfiles != null) host.readPlans() }
    var picking by remember { mutableStateOf(false) }
    // The conversation goes on in a tab of its own, and that is what is to be seen then.
    val begun: () -> Unit = { leave?.invoke() }
    Column(Modifier.fillMaxSize().tagged("panel-status")) {
        PageHead(visibleText(room.agentName()), back = back, tag = "about-inside")
        AboutBody(fleet, room, agentRows(room, told, asks, begun) { picking = true }, "about-agent-rows", leave == null, told)
    }
    if (picking) ContinuePicker(room, null, begun = begun) { picking = false }
}

@Composable
private fun agentRows(room: ChatRoom, told: Told, asks: Boolean, begun: () -> Unit, pick: () -> Unit): List<AboutRow> {
    val host = room.host
    val chat = room.state
    val locale = LocalConfiguration.current.locales[0]
    val last = told.last
    // Until the agent has answered, what it is about to tell has its rows already: what comes then moves nothing.
    val waits = asks && last == null
    val silent = waits && told.failed
    val version = last?.text("version", 100).orEmpty()
    val account = listOfNotNull(last?.text("email", 200), last?.text("plan", 200)).filter { it.isNotBlank() }.joinToString(" · ")
    val own = host.profileOf(room)
    // The one that is named as its agent is the account of that.
    val profile = last?.text("profile", 200).orEmpty().ifBlank { own?.name.orEmpty() }.takeIf { it.isNotBlank() && it != room.agentName() }
    val place = last?.text("place").orEmpty().ifBlank { abbreviate(room.hello?.folder.orEmpty()) }
    val branch = last?.text("branch", 500).orEmpty()
    val session = last?.text("session", 200).orEmpty()

    val model = listOfNotNull(last?.text("model", 200), last?.text("effort", 100)).filter { it.isNotBlank() }.map { said(it) }.joinToString(" · ").ifEmpty { modelWords(chat) }
    val mode = modeName(chat)
    val thinks = chat?.option("thinking")?.let { t(if (it.value == "off") R.string.panel_off else R.string.panel_on) }
    val used = chat?.used
    val of = chat?.of?.takeIf { it > 0 }
    val fills = if (used == null || of == null) null
        else t(R.string.panel_context_value, shortCount(used, locale), shortCount(of, locale), shortCount((of - used).coerceAtLeast(0), locale))
    val usage = listOfNotNull(chat?.usage?.cost?.takeIf { it > 0 }?.let(::dollars), chat?.usage?.let { usedWords(it) }?.ifEmpty { null }).joinToString(" · ")
    val left = own?.let { host.reading(it)?.shown?.left }

    val turned by remember(room) { derivedStateOf { room.items.any { it.kind == "turn" && it.json.has("end") } } }
    val ways = if (turned) room.ways else emptyList()
    return buildList {
        fun row(key: String, content: @Composable () -> Unit) { add(AboutRow(key, content)) }
        if (silent) row("silent") {
            RuledRow {
                WordsAndEnd(Type.body, Modifier.weight(1f), end = { WordAction(t(R.string.kit_try_again), "about-agent-again") { told.read() } }) {
                    NameText(unanswered(room, told), Modifier.tagged("about-agent-silent"), color = ink.danger, style = Type.body)
                }
            }
        } else if (asks) {
            if (waits) row("version") { AskedRow(t(R.string.about_version)) }
            else if (version.isNotBlank()) row("version") { FactRow(t(R.string.about_version), visibleText(version), "about-version") }
            if (waits || account.isNotEmpty() || profile != null) row("account") {
                FactRow(if (profile == null) t(R.string.panel_account) else visibleText(profile), visibleText(account), "about-account")
            }
        }
        if (place.isNotBlank()) row("folder") {
            FactRow(visibleText(place), if (branch.isBlank()) "" else t(R.string.panel_on_branch, visibleText(branch)), "about-agent-folder", style = Type.code)
        }
        if (!silent && (waits || session.isNotBlank())) row("conversation") { ConversationRow(visibleText(session)) }

        if (model.isNotEmpty() || mode != null || fills != null || usage.isNotEmpty() || left != null) row("now") { AboutTitle(t(R.string.panel_now)) }
        if (model.isNotEmpty()) row("model") { FactRow(t(R.string.panel_model), visibleText(model)) }
        if (mode != null) row("mode") { FactRow(t(R.string.panel_mode), mode) }
        if (thinks != null) row("thinking") { FactRow(t(R.string.panel_thinking), thinks) }
        if (fills != null) row("fills") { FactRow(t(R.string.panel_context), fills, tint = if (nearlyFull(chat) != null) ink.warning else ink.muted) }
        if (usage.isNotEmpty()) row("used") { FactRow(t(R.string.panel_used), usage) }
        if (left != null) row("plan") { FactRow(t(R.string.panel_plan_left), percent(left / 100.0, locale), "about-plan", tint = if (left < LITTLE) ink.warning else ink.muted) }

        if (ways.isNotEmpty()) row("apart") { AboutApart() }
        if (GoOn.Fork in ways) row("fork") { WordRow(t(R.string.fork_conversation), "chat-fork", room.there) { host.goOnFrom(room, null, GoOn.Fork, begun = begun) } }
        if (GoOn.Continue in ways) row("continue") { WordRow(t(R.string.continue_with), "chat-continue", room.there, onClick = pick) }
    }
}

/** From this much of a plan on, in a hundred, little of it is left. */
private const val LITTLE = 20
/** Within so many milliseconds a chat says that it sums itself up. */
private const val SAYS_SO = 8_000L

/** What the agent has been asked for, and has not told yet. */
@Composable
private fun AskedRow(name: String) {
    var slow by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(QUIET)
        slow = true
    }
    val reads = t(R.string.kit_reading)
    RuledRow(Modifier.semantics(mergeDescendants = true) {}) {
        NameText(name, Modifier.weight(1f), style = Type.body)
        if (slow) TurningRing(Modifier.semantics { contentDescription = reads }, 18.dp.grown(), ink.muted)
    }
}

/** The name the agent keeps the conversation under, to be copied for its own program. Its line is kept free until it is told. */
@Composable
private fun ConversationRow(session: String) = RuledRow {
    Column(Modifier.weight(1f)) {
        NameText(t(R.string.panel_conversation), style = Type.body)
        Text(session, Modifier.tagged("about-conversation"), color = ink.muted, style = Type.code, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
    }
    if (session.isNotEmpty()) ChatCopyButton(session, Modifier.padding(start = Measure.gap).tagged("panel-copy-session"))
}

/** A row that does something at once, in words that can be pressed. [inside] a thing it stands under that one's words, and while it is [busy] a ring says so. */
@Composable
internal fun WordRow(words: String, tag: String, enabled: Boolean, inside: Boolean = false, busy: Boolean = false, onClick: () -> Unit) =
    RuledRow(Modifier.clickable(enabled && !busy, role = Role.Button, onClick = onClick).tagged(tag), sign = if (inside) ({}) else null) {
        NameText(words, Modifier.weight(1f), color = if (enabled) Brand.word else ink.muted.copy(alpha = .7f), style = Type.body)
        if (busy) TurningRing(size = 18.dp.grown(), tint = ink.muted)
    }

/** A word at a line's end that can be pressed. */
@Composable
internal fun WordAction(words: String, tag: String, enabled: Boolean = true, /** What of, for who hears it. */ of: String? = null, onClick: () -> Unit) =
    Box(Modifier.height(Measure.target).clickable(enabled, role = Role.Button, onClick = onClick).tagged(tag)
        .semantics { if (of != null) contentDescription = "$words, $of" }.padding(horizontal = 4.dp), contentAlignment = Alignment.Center) {
        Text(words, if (of == null) Modifier else Modifier.clearAndSetSemantics {}, color = if (enabled) Brand.word else ink.muted.copy(alpha = .7f), style = Type.heading)
    }

/** How full the conversation is, and the way to free its room. An agent that tells what fills it is asked for that each time somebody looks: its kinds, and
 * which files with instructions are in it. One that tells its total alone is asked nothing: that stands in what its chat says all the time. */
@Composable
internal fun AboutContext(fleet: Fleet, room: ChatRoom, column: Boolean, back: () -> Unit) {
    val asks = tellsKinds(room.state?.can.orEmpty())
    val told = room.tells.context
    val compacting = room.compacting
    // Summed up, it holds something else. The word for it may come once the chat is open, and go again.
    LaunchedEffect(room, compacting, asks) { if (asks && !compacting) told.read() }
    val last = told.last.takeIf { asks }
    val context = remember(last) { last?.let { ContextTold.of(it) } }
    // Where what fills it is asked for and does not come, how full it is stands there all the same.
    val total = if (context != null || asks && last == null && !told.failed) null else roomOf(room.state, last)
    val asked = told.takeIf { asks }
    Column(Modifier.fillMaxSize().tagged("panel-context")) {
        PageHead(t(R.string.panel_context), back = back, tag = "about-inside")
        if (context != null) AboutBody(fleet, room, contextRows(room, context), "about-context-rows", column, asked)
        else if (total != null) AboutBody(fleet, room, totalRows(room, total.first, total.second, alone = !asks), "about-context-rows", column, asked, known = true)
        else {
            val read = if (asks) last != null else room.state != null
            AboutPlaceState(fleet, room, "about-context-place", read = read, failed = asked?.failed == true, empty = read, words = unanswered(room, asked),
                nothing = PlaceWords(t(R.string.panel_context_none, room.agentName())), retry = told::read)
        }
    }
}

/** The total, with what the whole conversation used: no row makes up what is in it. [alone]: the agent tells no more than that, which is said. */
@Composable
private fun totalRows(room: ChatRoom, used: Long, of: Long, alone: Boolean): List<AboutRow> {
    val colour = kindInks().first()
    val none = ink.text.copy(alpha = .16f)
    val usage = room.state?.usage
    val tokens = usage?.let { usedWords(it) }.orEmpty()
    val cost = usage?.cost
    // What would have it tell more is said where there is such a thing.
    val without = room.hello?.agent == "claude" && room.follows
    val compacts = "compact" in room.state?.can.orEmpty()
    return buildList {
        fun row(key: String, content: @Composable () -> Unit) { add(AboutRow(key, content)) }
        row("fullness") { Fullness(used, of, "about-fullness", if (room.compacting) t(R.string.compacting) else compactsNote(room), listOf(shareOf(used, of) to colour)) }
        row("used") { KindRow(t(R.string.panel_used), used, of, colour, null) }
        row("free") { KindRow(t(R.string.panel_free), (of - used).coerceAtLeast(0), of, none, null) }
        if (alone) row("unsaid") {
            NameText(if (without) t(R.string.context_without_mod) else t(R.string.context_total_only, room.agentName()),
                Modifier.padding(horizontal = Measure.margin, vertical = 10.dp).tagged("about-context-unsaid"), color = ink.muted, style = Type.second)
        }
        if (tokens.isNotEmpty() || cost != null) row("whole") { AboutTitle(t(R.string.context_whole)) }
        if (tokens.isNotEmpty()) row("tokens") { FactRow(t(R.string.context_tokens), tokens, "about-context-tokens") }
        if (cost != null) row("cost") { FactRow(t(R.string.context_cost), dollars(cost), "about-context-cost") }
        if (compacts) row("compact") { CompactNow(room) }
    }
}

/** The size at which it sums itself up, where one smaller than its room is set. */
@Composable
internal fun compactsNote(room: ChatRoom): String? = room.state?.compacts?.let { t(R.string.panel_compacts_at, shortCount(it, LocalConfiguration.current.locales[0])) }

@Composable
private fun contextRows(room: ChatRoom, context: ContextTold): List<AboutRow> {
    val locale = LocalConfiguration.current.locales[0]
    val inks = kindInks()
    val quiet = ink.quiet
    val none = ink.text.copy(alpha = .16f)
    val compacts = "compact" in room.state?.can.orEmpty()
    val note = when {
        room.compacting -> t(R.string.compacting)
        context.compacts != null -> t(R.string.panel_compacts_at, shortCount(context.compacts, locale))
        else -> compactsNote(room)
    }
    return buildList {
        fun row(key: String, content: @Composable () -> Unit) { add(AboutRow(key, content)) }
        row("fullness") {
            Fullness(context.used, context.of, "about-fullness", note, context.taking.mapIndexed { at, kind -> context.share(kind.tokens) to inks[at % inks.size] })
        }
        var taking = 0
        context.kinds.forEachIndexed { at, kind ->
            // What comes in later has no part of the bar.
            val colour = if (kind.later) quiet else inks[taking++ % inks.size]
            row("kind-$at") { KindRow(said(visibleText(kind.name)), kind.tokens, context.of, colour, if (kind.later) t(R.string.panel_later) else null) }
        }
        row("free") { KindRow(t(R.string.panel_free), context.free, context.of, none, null) }
        if (context.files.isNotEmpty()) row("files") { AboutTitle(t(R.string.panel_memory_files)) }
        context.files.forEachIndexed { at, (path, tokens) -> row("file-$at") { FactRow(visibleText(path), shortCount(tokens, locale), style = Type.code) } }
        if (compacts) row("compact") { CompactNow(room) }
    }
}

/** What takes so much of the conversation, which can hold so many tokens ([of]), with the colour of its part of the bar. */
@Composable
private fun KindRow(name: String, tokens: Long, of: Long, colour: Color, note: String?) {
    val locale = LocalConfiguration.current.locales[0]
    RuledRow(Modifier.semantics(mergeDescendants = true) {}, sign = { Dot(colour) }) {
        WordsAndEnd(Type.body, Modifier.weight(1f), gap = Measure.margin, end = {
            Text(shortCount(tokens, locale) + " · " + percent(shareOf(tokens, of), locale), color = ink.muted, style = Type.body.copy(fontFeatureSettings = "tnum"))
        }) {
            Column {
                NameText(name, style = Type.body)
                if (note != null) NameText(note, color = ink.muted, style = Type.second)
            }
        }
    }
}

@Composable
private fun Dot(colour: Color) = Spacer(Modifier.size(9.dp.grown()).background(colour, CircleShape))

/** One colour for each kind, so that the bar's parts are found again in the rows: they tell them apart and say nothing else. */
@Composable
private fun kindInks(): List<Color> {
    val dark = ink.dark
    return listOf(Brand.blue, if (dark) Color(0xFFBF5AF2) else Color(0xFFAF52DE), if (dark) Color(0xFF40C8E0) else Color(0xFF30B0C7), ink.warning,
        if (dark) Color(0xFFFF6482) else Color(0xFFFF2D55), ink.good)
}

@Composable
private fun CompactNow(room: ChatRoom) {
    // Until the chat says that it does, or that it does not. One that says neither is not waited for any longer.
    var asked by remember(room.compacting) { mutableStateOf(false) }
    val problem = room.problem
    LaunchedEffect(problem) { if (problem != null) asked = false }
    LaunchedEffect(asked) {
        if (!asked) return@LaunchedEffect
        delay(SAYS_SO)
        asked = false
    }
    Column(Modifier.padding(horizontal = Measure.margin).padding(top = 30.dp)) {
        PlainAnswer(t(R.string.panel_compact), tag = "panel-compact", enabled = room.there && !room.compacting && !asked) {
            asked = true
            room.compact()
        }
        NameText(t(R.string.panel_compact_line), Modifier.padding(top = Measure.gap), color = ink.muted, style = Type.second)
    }
}

/** The MCP servers the agent works with: how each stands and why, its tools, and turning it on or off. Of one that tells a chat no state they are shown
 * without it, and where to look. */
@Composable
internal fun AboutServers(fleet: Fleet, room: ChatRoom, column: Boolean, back: () -> Unit) {
    val told = room.tells.servers
    LaunchedEffect(room) { told.read() }
    val last = told.last
    val servers = remember(last) { last?.let(McpTold::of) }
    val notes = servers?.let { serverNotes(room.agentName(), it) }.orEmpty()
    // The one whose tools are seen.
    var open by rememberSaveable { mutableStateOf("") }
    room.tells.signing?.let { SignInSheet(room, it) }
    Column(Modifier.fillMaxSize().tagged("panel-mcp")) {
        PageHead(t(R.string.panel_mcp), back = back, tag = "about-inside")
        if (servers != null && servers.all.isNotEmpty())
            AboutBody(fleet, room, serverRows(room, servers, notes, open) { open = if (it == open) "" else it }, "about-mcp-rows", column, told)
        else AboutPlaceState(fleet, room, "about-mcp-place", read = last != null && !told.reads, failed = told.failed, empty = last != null, words = unanswered(room, told),
            nothing = PlaceWords(t(R.string.panel_mcp_none), (listOfNotNull(if (servers?.listed == true) t(R.string.panel_mcp_how) else null) + notes).ifEmpty { null }
                ?.joinToString("\n"), t(R.string.panel_refresh)) { told.read() }, retry = told::read)
    }
}

/** What is said under the servers of [agent], as why one of the list is not there. */
@Composable
private fun serverNotes(agent: String, told: McpTold): List<String> {
    val name = visibleText(agent)
    return listOfNotNull(
        told.problem.ifEmpty { null }?.let { saidSentences(visibleText(it)) },
        // What is wrong with it is mended there: a phone reads the list only.
        if (told.all.any { it.listed && it.why.isNotEmpty() }) t(R.string.mcp_mend) else null,
        told.none.ifEmpty { null }?.let { t(R.string.mcp_none, name, said(visibleText(it))) },
        if (told.commands) t(R.string.mcp_commands, name) else null,
        if (told.has.isEmpty()) null else when (told.tells) {
            null -> null
            "" -> t(R.string.mcp_untold, name)
            "/mcps" -> t(R.string.mcp_tells_mcps, name)
            else -> t(R.string.mcp_tells, name)
        },
    )
}

@Composable
private fun serverRows(room: ChatRoom, told: McpTold, notes: List<String>, open: String, unfold: (String) -> Unit): List<AboutRow> {
    val tells = room.tells
    val again = t(if (room.hello?.agent == "codex") R.string.mcp_read_again else R.string.mcp_reconnect)
    return buildList {
        fun row(key: String, content: @Composable () -> Unit) { add(AboutRow(key, content)) }
        val count = told.has.size
        if (count > 0) row("count") {
            SectionTitle(if (told.tells != null) pluralStringResource(R.plurals.mcp_servers, count, count)
                else t(R.string.panel_mcp_connected, told.has.count { it.state == McpServer.State.On }, count))
        }
        for (server in told.all) {
            val name = server.name
            val failed = server.state == McpServer.State.Failed
            val reach = "reconnect" in server.can && server.state != McpServer.State.Off
            val more = server.tools.isNotEmpty() || reach && !failed
            val seen = more && open == name
            row("server-$name") { ServerRow(room, server, told.tells == null, seen, if (more) ({ unfold(name) }) else null) }
            // The way on from one that failed is in sight at once.
            if (reach && (failed || seen)) row("reach-$name") {
                WordRow(again, "mcp-reconnect-$name", room.there, inside = true, busy = name in tells.asked) { tells.server(name, "reconnect") }
            }
            if (server.state == McpServer.State.SignIn && "signin" in server.can) row("signs-$name") {
                WordRow(t(R.string.mcp_sign_in), "mcp-signin-$name", room.there, inside = true, busy = name in tells.asked) { tells.signsIn(name) }
            }
            if (seen) server.tools.forEachIndexed { at, (tool, about) -> row("tool-$name-$at") { ToolRow(tool, about) } }
        }
        notes.forEachIndexed { at, note ->
            row("note-$at") {
                NameText(note, Modifier.padding(horizontal = Measure.margin).padding(top = if (at == 0) 14.dp else 6.dp).tagged("mcp-note-$at"), color = ink.muted, style = Type.second)
            }
        }
    }
}

/** [stands]: the agent tells how its servers stand, so that each has a sign; one the chat has not yet is as quiet as one that is off. */
@Composable
private fun ServerRow(room: ChatRoom, server: McpServer, stands: Boolean, open: Boolean, unfold: (() -> Unit)?) {
    val tells = room.tells
    val asked = server.name in tells.asked
    val name = visibleText(server.name)
    val tools = server.tools.size
    val state = server.state?.let { t(it.words) }
    val place = if (server.listed) t(R.string.mcp_where_list) else whereWords(server.where)
    val whenever = server.whenever?.let { t(it.words) }
    val line = (if (state == null) listOf(whenever, place) else listOf(state, place, whenever)) + if (tools == 0) null else pluralStringResource(R.plurals.mcp_tools, tools, tools)
    val unfolded = t(if (open) R.string.desktop_expanded else R.string.desktop_collapsed)
    RuledRow((if (unfold == null) Modifier.semantics(mergeDescendants = true) {} else Modifier.clickable(role = Role.Button, onClick = unfold).semantics { stateDescription = unfolded })
        .tagged("mcp-${server.name}"), sign = if (!stands) null else ({
        when (server.state) {
            McpServer.State.On -> Dot(ink.good)
            McpServer.State.SignIn -> Dot(ink.warning)
            McpServer.State.Starting -> TurningRing(size = 14.dp.grown())
            McpServer.State.Off, McpServer.State.Ready, null -> Dot(ink.quiet)
            McpServer.State.Failed -> Dot(ink.danger)
        }
    })) {
        Column(Modifier.weight(1f)) {
            NameText(name, style = Type.body)
            line.filterNotNull().ifEmpty { null }?.let { NameText(it.joinToString(" · "), color = ink.muted, style = Type.second) }
            // Moonship's own words end with what to do; a server's may go on and on.
            if ((server.state == McpServer.State.Failed || server.state == null) && server.why.isNotEmpty())
                NameText(said(visibleText(server.why)), color = if (server.state == null) ink.muted else ink.danger, style = Type.second,
                    maxLines = if (server.state == null) Int.MAX_VALUE else 3)
            if (server.state == McpServer.State.SignIn && "signin" !in server.can) NameText(t(R.string.about_signin, name), color = ink.muted, style = Type.second)
            tells.refused[server.name]?.let { NameText(said(it), color = ink.danger, style = Type.second) }
        }
        if (unfold != null) Glyph(if (open) G.ChevronUp else G.ChevronDown, Modifier.padding(start = Measure.gap), tint = ink.muted, size = 18.dp.grown())
        if ("toggle" in server.can) UseSwitch(t(R.string.about_use, name), "mcp-toggle-${server.name}", server.state != McpServer.State.Off, asked, room.there) { on ->
            tells.server(server.name, if (on) "on" else "off")
        }
    }
}

@get:StringRes
private val McpServer.State.words: Int
    get() = when (this) {
        McpServer.State.On -> R.string.mcp_on
        McpServer.State.Off -> R.string.mcp_off
        McpServer.State.SignIn -> R.string.mcp_signin
        McpServer.State.Starting -> R.string.mcp_starting
        McpServer.State.Ready -> R.string.mcp_ready
        McpServer.State.Failed -> R.string.mcp_failed
    }

@get:StringRes
private val McpServer.When.words: Int
    get() = when (this) {
        McpServer.When.FromMessage -> R.string.mcp_from_message
        McpServer.When.FromStart -> R.string.mcp_from_start
        McpServer.When.FromChat -> R.string.mcp_from_chat
        McpServer.When.UntilMessage -> R.string.mcp_until_message
        McpServer.When.UntilStart -> R.string.mcp_until_start
        McpServer.When.UntilChat -> R.string.mcp_until_chat
    }

/** Where a server is set up, in words. */
@Composable
private fun whereWords(place: String): String? = when (place) {
    "" -> null
    "user" -> t(R.string.mcp_where_user)
    "project" -> t(R.string.mcp_where_project)
    "local" -> t(R.string.mcp_where_local)
    "plugin" -> t(R.string.about_plugin)
    "managed", "enterprise" -> t(R.string.mcp_where_managed)
    "claudeai" -> "Claude.ai"
    "dynamic" -> t(R.string.mcp_where_dynamic)
    else -> visibleText(place)
}

/** Whether the conversation uses a server, green while it does. A ring has its place until what was asked for is done. */
@Composable
private fun UseSwitch(name: String, tag: String, on: Boolean, asked: Boolean, enabled: Boolean, change: (Boolean) -> Unit) {
    val busy = t(R.string.kit_busy)
    Box(Modifier.padding(start = 12.dp).size(52.dp, Measure.target), contentAlignment = Alignment.Center) {
        if (asked) TurningRing(Modifier.semantics {
            contentDescription = name
            stateDescription = busy
        }, 22.dp)
        else Switch(on, change, Modifier.semantics { contentDescription = name }.tagged(tag), enabled = enabled, colors = SwitchDefaults.colors(
            checkedThumbColor = Color.White, checkedTrackColor = ink.good, checkedBorderColor = Color.Transparent,
            uncheckedThumbColor = Color.White, uncheckedTrackColor = Plane.line, uncheckedBorderColor = Color.Transparent,
            disabledCheckedThumbColor = Color.White.copy(alpha = .8f), disabledCheckedTrackColor = ink.good.copy(alpha = .5f), disabledCheckedBorderColor = Color.Transparent,
            disabledUncheckedThumbColor = Color.White.copy(alpha = .6f), disabledUncheckedTrackColor = Plane.line.copy(alpha = .7f), disabledUncheckedBorderColor = Color.Transparent,
        ))
    }
}

@Composable
private fun ToolRow(name: String, about: String) = RuledRow(Modifier.semantics(mergeDescendants = true) {}, sign = {}) {
    Column(Modifier.weight(1f)) {
        NameText(visibleText(name), style = Type.code)
        if (about.isNotEmpty()) NameText(said(visibleText(about)), color = ink.muted, style = Type.second, maxLines = 3)
    }
}
