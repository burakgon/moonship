package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatState
import com.bgnresearch.moonship.bridge.ChatUsage
import com.bgnresearch.moonship.bridge.tasks
import com.bgnresearch.moonship.kit.InsidePage
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PageMenu
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.foot
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tagged
import com.bgnresearch.moonship.kit.toEnd
import java.text.NumberFormat
import java.util.Locale
import org.json.JSONObject

/** A part of About that something in the chat leads to. */
internal enum class AboutPart {
    Top,
    /** What the agent tells of itself. It lies over the first page. */
    Agent,
    /** How full the conversation is, and what it used. */
    Context,
    /** What goes on in it by itself. */
    Running,
    Todos,
    /** Its pull requests. */
    Pulls,
    /** Its sub-agents. They lie over the first page. */
    Agents,
    /** The MCP servers it works with. */
    Servers,
}

/** What lies over About's first page: what has more to tell than a row of that. */
internal enum class AboutInside { Agent, Context, Agents, Messages, Servers }

/** Where the About of a conversation stands. It is the chat's own: the same beside the chat and over it, and still there after the device was folded or
 * turned. */
@Stable
internal class AboutPlace {
    var inside by mutableStateOf<AboutInside?>(null)
    /** One more each time it is asked for. */
    var calls by mutableIntStateOf(0)
        private set
    private var part = AboutPart.Top

    fun at(part: AboutPart) {
        this.part = part
        inside = when (part) {
            AboutPart.Agent -> AboutInside.Agent
            AboutPart.Agents -> AboutInside.Agents
            else -> null
        }
        calls++
    }

    /** The part it was asked for at, once: opened again by hand it begins at its top. */
    fun take(): AboutPart = part.also { part = AboutPart.Top }
}

/** About, over the session: what the conversation in a tab is, how full it is and what it used, what runs in it, what is to be done in it, and what it
 * works with. */
internal class AboutPage(val session: Session, private val first: ChatRoom) : Panel {
    val host = session.host
    override val subject = listOf("about", session)
    /** The conversation the tab shows now: another one may have begun in it meanwhile. */
    val room: ChatRoom get() = host.chatShown(session) ?: first
}

/** The conversation [session] shows as a chat, if it shows one: its own, or the one that goes on in its Terminal. */
internal fun Computer.chatShown(session: Session): ChatRoom? =
    chat(session.id)?.takeIf { it.state?.form != "terminal" } ?: session.takeIf { it.talk.chat }?.let { talk(it.id) }

/** Opens the About of [room], which [session] shows, at one of its parts: in the column beside the work where there is one, else over the session. */
internal fun Fleet.about(session: Session, room: ChatRoom, part: AboutPart = AboutPart.Top) {
    room.about.at(part)
    if (!session.active || !beside("about")) open(AboutPage(session, room))
}

/** While something of [room] is drawn it is on its computer's connection, and on the next one once there is one. */
@Composable
internal fun Attached(room: ChatRoom) {
    val host = room.host
    DisposableEffect(room) {
        room.drawn++
        onDispose { room.drawn-- }
    }
    LaunchedEffect(room, host.bridge, host.connectionId, host.interactive) { room.attach() }
}

@Composable
internal fun AboutScreen(fleet: Fleet, page: AboutPage) {
    val gone = page.host.sessions[page.session.id] !== page.session
    LaunchedEffect(gone) { if (gone) fleet.close(page) }
    val room = page.room
    key(room) {
        Attached(room)
        About(fleet, page.session, room) { fleet.close(page) }
    }
}

/** The same in the column beside the work, under the names at its head. */
@Composable
internal fun AboutColumn(fleet: Fleet, session: Session, room: ChatRoom) {
    key(room) {
        Attached(room)
        About(fleet, session, room, leave = null)
    }
}

/** [leave] closes the page it is; none in the column, which is not closed but shows something else. */
@Composable
internal fun About(fleet: Fleet, session: Session, room: ChatRoom, leave: (() -> Unit)?) {
    val place = room.about
    val servers = tellsServers(room.state?.can.orEmpty())
    // How many there are is said on the first page.
    LaunchedEffect(room, servers) { if (servers) room.tells.servers.read() }
    BackHandler(place.inside != null) { place.inside = null }
    val part = remember(place.calls) { place.take() }
    val going = room.going
    val ended by remember(room) { derivedStateOf { room.items.endedBeside() } }
    WholeTurnsOf(room, going.helpers())
    val rows = aboutRows(fleet, session, room, going, ended, part, leave)
    // Where one was on the first page is kept while another lies over it.
    val list = rememberLazyListState(rows.at(part))
    val calls = remember { intArrayOf(place.calls) }
    LaunchedEffect(place.calls) {
        if (calls[0] == place.calls) return@LaunchedEffect
        calls[0] = place.calls
        if (place.inside == null) list.animateScrollToItem(rows.at(part))
    }
    val back = { place.inside = null }
    when (place.inside) {
        AboutInside.Agent -> InsidePage { AboutAgent(fleet, room, leave, back) }
        AboutInside.Context -> InsidePage { AboutContext(fleet, room, leave == null, back) }
        AboutInside.Agents -> InsidePage { AboutAgents(fleet, session, room, going.helpers(), ended, leave, back) }
        AboutInside.Messages -> InsidePage { AboutMessages(room, leave, back) }
        AboutInside.Servers -> InsidePage { AboutServers(fleet, room, leave == null, back) }
        null -> Column(Modifier.fillMaxSize()) {
            if (leave != null) PageHead(t(R.string.panel_about), subtitle = visibleText(session.tabTitle), back = leave, tag = "about") { AboutMenu(room, going.filter(::stops)) }
            if (room.state != null) AboutBody(fleet, room, rows, "about-list", leave == null, state = list)
            else AboutPlaceState(fleet, room, "about-place", read = false, failed = room.refused != null, empty = false, words = room.refused?.let { said(it) }.orEmpty(),
                nothing = PlaceWords(""), retry = room::attach)
        }
    }
}

/** What can be stopped alone, while the conversation goes on. */
internal fun stops(item: ChatItem) = item.json.optBoolean("stop")

/** What else can be done with the conversation from here. */
@Composable
private fun AboutMenu(room: ChatRoom, stoppable: List<ChatItem>) {
    val compact = "compact" in room.state?.can.orEmpty()
    if (!compact && stoppable.isEmpty()) return
    PageMenu("about-more") {
        if (compact) group { item(t(R.string.about_compact), G.Shrink, "about-compact", enabled = room.there && !room.compacting) { room.compact() } }
        if (stoppable.isNotEmpty()) group { item(t(R.string.strip_stop_all), G.CircleStop, "going-stop-all", enabled = room.there, danger = true) { room.stopAll(stoppable) } }
    }
}

/** Whether something asked of the chat reaches it now. */
internal val ChatRoom.there get() = host.online && ready
internal val ChatRoom.compacting get() = state?.phase == "compacting"
internal fun ChatRoom.stopAll(items: List<ChatItem>) { for (item in items) act(item, "stop") }
/** The conversation goes to the step that [item] is, open, with what holds it folded away: of the work a chat [shows] so much. */
internal fun ChatRoom.show(item: ChatItem, shows: Shows) {
    turns.stays()
    // The page of one that is only counted so far comes first.
    if (line.item(item.id) != null && turns.far(item.id)) return turns.reach(item.id) { show(item, shows) }
    fun goes() {
        for (key in toSee(item, items, opened, shows, turns.left)) opened[key] = true
        goTo = Jump("s" + item.id)
    }
    // In a turn that was told folded it may have no row until all of that is here.
    val turn = item.turn
    if (turn != null && turn in turns.left && turn in toSee(item, items, opened, shows, turns.left)) turns.open(turn, ::goes) else goes()
}

/** What the agent is called: "Claude Code". One that has no name begins a sentence as any word does. */
@Composable
internal fun ChatRoom.agentName(): String {
    val locale = LocalConfiguration.current.locales[0]
    return hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent).replaceFirstChar { it.titlecase(locale) }
}

/** A row of one of About's pages. */
internal class AboutRow(val key: String, val content: @Composable () -> Unit)

private fun List<AboutRow>.at(part: AboutPart) = indexOfFirst { it.key == part.name }.coerceAtLeast(0)

/** The first page, row by row; where a [part] begins, its row has the part's name for its key. */
@Composable
private fun aboutRows(fleet: Fleet, session: Session, room: ChatRoom, going: List<ChatItem>, ended: List<ChatItem>, part: AboutPart, leave: (() -> Unit)?): List<AboutRow> {
    val shows = prefs.shows
    val place = room.about
    val chat = room.state
    val can = chat?.can.orEmpty()
    val plan by remember(room) { derivedStateOf { room.items.lastOrNull { it.kind == "plan" } } }
    val steps = remember(plan) { plan?.let(::planSteps).orEmpty() }
    val files by remember(room) { derivedStateOf { filesChanged(room.items) } }
    // What is not on this phone may have changed files, too, or more of them: what lies before its part, and in the turns that were told folded.
    val apart by remember(room) { derivedStateOf { room.more || room.turns.left.isNotEmpty() } }
    val changed by remember(room) { derivedStateOf { files > 0 || room.items.any { it.id in room.turns.left && it.changed.files > 0 } } }
    val waiting by remember(room) { derivedStateOf { thatAsk(room.items) } }
    val told = room.tells.servers.last
    val servers = remember(told) { told?.let { McpServer.all(it).size } ?: 0 }
    val agent = room.host.profileOf(room)?.title ?: room.agentName()
    val model = modelWords(chat)
    val mode = modeName(chat)
    val folder = room.hello?.folder.orEmpty()
    val of = chat?.of?.takeIf { it > 0 }
    val used = chat?.usage?.let { usedWords(it) }.orEmpty()
    val cost = chat?.usage?.cost?.takeIf { it > 0 }
    return buildList {
        fun row(key: String, content: @Composable () -> Unit) { add(AboutRow(key, content)) }
        row(AboutPart.Top.name) { FactRow(t(R.string.about_agent), visibleText(agent), "about-agent") { place.inside = AboutInside.Agent } }
        if (model.isNotEmpty()) row("model") { FactRow(t(R.string.panel_model), model, "about-model") }
        if (mode != null) row("mode") { FactRow(t(R.string.panel_mode), mode, "about-mode") }
        if (folder.isNotEmpty()) row("folder") { FactRow(t(R.string.about_folder), visibleText(abbreviate(folder)), "about-folder") }

        val tells = tellsRoom(can)
        if (of != null || used.isNotEmpty() || cost != null || tells) row(AboutPart.Context.name) { AboutTitle(t(R.string.panel_context)) }
        if (of != null) row("fullness") {
            Fullness(chat.used ?: 0, of, "about-context", if (room.compacting) t(R.string.compacting) else compactsNote(room), open = if (tells) ({ place.inside = AboutInside.Context }) else null)
        } else if (tells) row("fullness") {
            // No total was told yet: one that tells what fills the conversation is asked for it on its page.
            FactRow(if (tellsKinds(can)) t(R.string.context_fills) else t(R.string.panel_context_none, room.agentName()), "", "about-context") { place.inside = AboutInside.Context }
        }
        if (used.isNotEmpty()) row("used") { FactRow(t(R.string.about_used), used, "about-used") }
        if (cost != null) row("cost") { FactRow(t(R.string.about_cost), dollars(cost), "about-cost") }

        if (going.isNotEmpty()) {
            val stoppable = going.filter(::stops)
            row(AboutPart.Running.name) {
                // The column has no menu of its own.
                AboutTitle(t(R.string.about_running, going.size), stop = if (leave == null && stoppable.size > 1) ({ room.stopAll(stoppable) }) else null, enabled = room.there)
            }
            goingRows(room, going, ended, waiting) { item ->
                val leads = fleet.leads(session, room, item)
                leave?.invoke()
                if (leads != null) leads() else room.show(item, shows)
            }
        }

        if (steps.isNotEmpty()) {
            row(AboutPart.Todos.name) { AboutTitle(t(R.string.about_todos, steps.count { it.text("state") == "done" }, steps.size), "panel-todos") }
            steps.forEachIndexed { at, step -> row("todo-$at") { TodoRow(step) } }
        } else if (part == AboutPart.Todos) row(AboutPart.Todos.name) {
            // Asked for, it says why there is nothing.
            Column {
                AboutTitle(t(R.string.panel_todos), "panel-todos")
                NameText(t(R.string.panel_todos_none), Modifier.padding(horizontal = Measure.margin, vertical = 6.dp), color = ink.muted)
            }
        }

        val tasks = chat?.tasks.orEmpty()
        if (tasks.isNotEmpty()) {
            row("tasks") { AboutTitle(t(R.string.tasks_title), "about-tasks") }
            for (task in tasks) row("task ${task.id}") { ChatTaskRow(fleet, room, task) }
        }

        val started = chat?.servers.orEmpty()
        if (started.isNotEmpty()) {
            row("started") { AboutTitle(t(R.string.about_started), "about-started") }
            for (one in started) row("started ${one.port}") { ServerRow(fleet, room, one) }
        }

        if ("repositories" in can) row("repositories") { LaunchedEffect(room, room.there, files) { if (room.there) room.onward.look() } }
        val repositories = room.onward.repositories
        if (repositories.isNotEmpty()) {
            row("changed") { AboutTitle(t(R.string.about_changed), "about-changed") }
            for (one in repositories) row("repository ${one.id}") { ChatRepositoryRow(fleet, session, room, one) }
        }

        val pulls = room.pulls.all
        if (pulls.isNotEmpty()) {
            row(AboutPart.Pulls.name) { AboutTitle(t(R.string.more_pulls), "about-pulls") }
            for (pull in pulls) row("pull ${pull.url}") { RuledRow { PullLine(room, pull, Modifier.weight(1f)) } }
        }

        if ("kin" in can) {
            val kin = room.kin
            row("kin") { LaunchedEffect(room, room.there, room.state?.came) { if (room.there) kin.ask {} } }
            kin.from?.let { from ->
                row("kin from") { AboutTitle(t(R.string.kin_from), "about-from") }
                row("kin ${from.chat}") { KinRow(fleet, room, from, bring = false) }
            }
            if (kin.came.isNotEmpty()) {
                row("kin came") { AboutTitle(t(R.string.kin_came), "about-came") }
                for (one in kin.came) row("kin ${one.chat}") { KinRow(fleet, room, one, bring = "brief" in can && !one.gone) }
            }
        }

        row("apart") { AboutApart() }
        if ("agents" in can) row(AboutPart.Agents.name) { FactRow(t(R.string.helpers_title), "", "about-agents") { place.inside = AboutInside.Agents } }
        if (room.hello?.find == true) row("messages") { FactRow(t(R.string.about_messages), "", "about-messages") { place.inside = AboutInside.Messages } }
        if (tellsServers(can)) row(AboutPart.Servers.name) {
            FactRow(t(R.string.panel_mcp), if (servers > 0) "$servers" else "", "about-mcp") { place.inside = AboutInside.Servers }
        }
        row("shows") { ShowsRow() }
        row("opens") { OpensRow() }
        row("ticks") { TicksRow() }
        if (shows.hides.isNotEmpty()) row("hides") { HiddenKinds() }
        if (changed) row("changes") {
            val review = t(R.string.about_review)
            FactRow(if (apart) review else pluralStringResource(R.plurals.about_files, files, files), if (apart) "" else review, "about-changes") {
                if (session.raw || !session.active || !fleet.beside("changes")) fleet.open(ChangesPage(session))
            }
        }
        for ((name, content) in READING) row("reading $name", content)
    }
}

/** Those of what goes on by itself that wait for the person: an open card is asked by them or stands for them. */
internal fun thatAsk(items: List<ChatItem>): Set<String> = items.filter { it.kind == "ask" && it.state == "open" }
    .flatMapTo(HashSet()) { listOfNotNull(it.within, it.json.text("step").ifEmpty { null }) }

/** The model and how hard it thinks: "Opus 5.6 · High". */
@Composable
internal fun modelWords(chat: ChatState?): String {
    val model = chat?.option("model")?.shown.orEmpty()
    // How hard it thinks says nothing without who does.
    if (model.isEmpty()) return ""
    return listOf(model, chat?.option("effort")?.shown.orEmpty()).filter { it.isNotEmpty() }.map { said(it) }.joinToString(" · ")
}

/** What the agent does unasked, as the field's menu names it: "Plan First" while it plans. A mode of the agent's own by its name. */
@Composable
internal fun modeName(chat: ChatState?): String? {
    val access = Access.of(chat)
    val word = if (access?.plan?.on == true) R.string.access_plan else access?.current?.let(Access::words)
    return if (word != null) t(word) else chat?.option("mode")?.shown?.ifEmpty { null }?.let { said(it) }
}

/** What the conversation used: "1.8M in · 1.6M cached · 92K out". */
@Composable
internal fun usedWords(usage: ChatUsage): String {
    val locale = LocalConfiguration.current.locales[0]
    return listOfNotNull(usage.input?.let { t(R.string.panel_in, shortCount(it, locale)) },
        usage.cached?.takeIf { it > 0 }?.let { t(R.string.about_cached, shortCount(it, locale)) },
        usage.output?.let { t(R.string.panel_out, shortCount(it, locale)) }).joinToString(" · ")
}

/** What the agent says it cost: it counts in dollars. */
internal fun dollars(cost: Double): String = String.format(Locale.US, "$%.2f", cost)

/** A share of a whole as the phone's language writes it: "19%", in Turkish "%19". */
internal fun percent(share: Double, locale: Locale): String = NumberFormat.getPercentInstance(locale).format(share)

/** The rows of one of About's pages, and at its end what keeps it from telling how things stand now. */
@Composable
internal fun AboutBody(fleet: Fleet, room: ChatRoom, rows: List<AboutRow>, tag: String, column: Boolean, told: Told? = null, state: LazyListState = rememberLazyListState(),
    /** Something that [told] is about stands there from before, whoever said it. */
    known: Boolean = told?.last != null) {
    val trouble = aboutTrouble(room, told?.takeIf { known }, column)
    val last = trouble == null
    Column(Modifier.fillMaxSize()) {
        LazyColumn(Modifier.weight(1f).fillMaxWidth().then(if (last) Modifier.toEnd() else Modifier).tagged(tag), state,
            PaddingValues(bottom = Measure.margin + if (last) LocalEnd.current else 0.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            items(rows, key = { it.key }) { row -> Box(Modifier.widthIn(max = Measure.page).fillMaxWidth()) { row.content() } }
        }
        if (trouble != null) AboutLine(fleet, room, told, trouble)
    }
}

/** What About has to say at its end, the first of these that is so. */
private enum class AboutTrouble {
    /** The computer is away. */
    Away,
    /** The chat cannot be opened. */
    Refused,
    /** What stands there was told before: the agent did not answer this time. */
    Old,
    /** The last thing that was asked for was not done. */
    Undone,
}

/** Beside the chat, in the [column], its own foot says most of it. [told]: what is asked for the rows that stand there. */
@Composable
private fun aboutTrouble(room: ChatRoom, told: Told?, column: Boolean): AboutTrouble? {
    val away = lasting(!room.host.online, room.host)
    return when {
        !column && !room.host.online -> AboutTrouble.Away.takeIf { away }
        // One that went on in its Terminal has ended there.
        !column && room.refused != null && !room.follows -> AboutTrouble.Refused
        told?.failed == true -> AboutTrouble.Old
        !column && room.problem != null -> AboutTrouble.Undone
        else -> null
    }
}

@Composable
private fun AboutLine(fleet: Fleet, room: ChatRoom, told: Told?, trouble: AboutTrouble) {
    val beside = Modifier.padding(horizontal = Measure.margin, vertical = Measure.gap).foot()
    when (trouble) {
        AboutTrouble.Away -> ConnectionLine(fleet, room.host, beside, "about-net")
        AboutTrouble.Refused -> NetLine(Net.Failed, said(room.refused.orEmpty()), beside, "about-refused", t(R.string.chat_try_again)) { room.attach() }
        AboutTrouble.Old -> NetLine(Net.Failed, unanswered(room, told), beside, "about-old", t(R.string.kit_try_again)) { told?.read() }
        AboutTrouble.Undone -> NetLine(Net.Failed, said(room.problem.orEmpty()), beside, "about-problem", t(R.string.close)) { room.problem = null }
    }
}

/** Why the agent told nothing: in the chat's own words where it said. */
@Composable
internal fun unanswered(room: ChatRoom, told: Told?): String = told?.why?.let { said(it) } ?: t(R.string.about_unanswered, room.agentName())

/** A page of About with nothing on it yet. */
@Composable
internal fun AboutPlaceState(fleet: Fleet, room: ChatRoom, tag: String, read: Boolean, failed: Boolean, empty: Boolean, words: String, nothing: PlaceWords, retry: () -> Unit) {
    val host = room.host
    val connect = connecting(fleet)
    PlaceState(PlaceState.of(host.interactive, host.connecting, able = true, read, failed, empty), visibleText(host.profile.name), tag = tag, connect = { connect(host) },
        retry = retry, failed = words, empty = nothing)
}

/** The name of a part. With [stop] everything that runs there can be stopped at once. */
@Composable
internal fun AboutTitle(title: String, tag: String = "", stop: (() -> Unit)? = null, enabled: Boolean = true) {
    if (stop == null) return SectionTitle(title, Modifier.padding(top = OVER_PART), tag)
    // The words of a part's name stand low in their room: the button beside them comes down to their line, and they stay where they always are.
    WordsAndEnd(Type.second, Modifier.padding(top = OVER_PART - 7.dp, end = 6.dp), end = {
        Box(Modifier.offset(y = 4.dp).heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.corner)).clickable(enabled, role = Role.Button, onClick = stop)
            .tagged("going-stop-all").padding(horizontal = 10.dp), contentAlignment = Alignment.Center) {
            Text(t(R.string.strip_stop_all), color = if (enabled) ink.danger else ink.muted.copy(alpha = .7f), style = Type.second.copy(fontWeight = FontWeight.Bold))
        }
    }) { SectionTitle(title, tag = tag) }
}

/** What keeps rows without a name apart from the part over them. */
@Composable
internal fun AboutApart() = Spacer(Modifier.height(OVER_PART + 12.dp))

/** A row, as high as a finger at least, with a line under it that begins where its words do, or goes from side to side ([whole]). [sign]: what stands before those. */
@Composable
internal fun RuledRow(modifier: Modifier = Modifier, sign: (@Composable () -> Unit)? = null, whole: Boolean = false, content: @Composable RowScope.() -> Unit) {
    val line = Plane.line
    val from = Measure.margin + if (sign == null || whole) 0.dp else ROW_SIGN.grown() + AFTER_SIGN
    Row(modifier.fillMaxWidth().ruled(line, from).heightIn(min = Measure.target).padding(horizontal = Measure.margin, vertical = ROUND_ROW),
        verticalAlignment = Alignment.CenterVertically) {
        if (sign != null) {
            Box(Modifier.width(ROW_SIGN.grown()), contentAlignment = Alignment.Center) { sign() }
            Spacer(Modifier.width(AFTER_SIGN))
        }
        content()
    }
}

/** A line at the lower edge, from [from] to the page's margin. */
private fun Modifier.ruled(line: Color, from: Dp) = drawWithContent {
    drawContent()
    val thick = .75.dp.toPx()
    drawLine(line, Offset(from.toPx(), size.height - thick / 2), Offset(size.width - Measure.margin.toPx(), size.height - thick / 2), thick)
}

/** What something is called, and what it is: at the line's end, or under it where both have no room side by side. What it is can be selected, unless the row
 * leads on ([open]). */
@Composable
internal fun FactRow(name: String, value: String, tag: String = "", tint: Color = ink.muted, style: TextStyle = Type.body, sign: G = G.ChevronRight, open: (() -> Unit)? = null) {
    RuledRow((if (open == null) Modifier.semantics(mergeDescendants = true) {} else Modifier.clickable(role = Role.Button, onClick = open)).tagged(tag)) {
        WordsAndEnd(Type.body, Modifier.weight(1f), gap = Measure.margin, end = if (value.isEmpty()) null else ({
            // As it is written, with none of the places to break in it, for those would be copied too.
            if (open == null) SelectionContainer { Text(value, color = tint, style = Type.body) } else NameText(value, color = tint, style = Type.body)
        })) { NameText(name, style = style) }
        if (open != null) Glyph(sign, Modifier.padding(start = Measure.gap), tint = ink.muted, size = 18.dp.grown())
    }
}

/** How much a conversation can hold and how much of that is taken, in numbers and as a bar. [parts]: what takes it, each with its colour; else it is one. [note]
 * stands under it. */
@Composable
internal fun Fullness(used: Long, of: Long, tag: String, note: String?, parts: List<Pair<Double, Color>>? = null, open: (() -> Unit)? = null) {
    val locale = LocalConfiguration.current.locales[0]
    val share = (used.toDouble() / of).coerceIn(0.0, 1.0)
    // The figures change while the agent works, and nothing beside them moves for it.
    val figures = Type.body.copy(fontFeatureSettings = "tnum")
    val all = parts ?: listOf(share to ink.text)
    val track = ink.text.copy(alpha = .16f)
    RuledRow((if (open == null) Modifier.semantics(mergeDescendants = true) {} else Modifier.clickable(role = Role.Button, onClick = open)).tagged(tag)) {
        Column(Modifier.weight(1f)) {
            WordsAndEnd(Type.body, gap = Measure.margin, end = {
                Text(percent(share, locale), color = if (share * 100 >= FULL) ink.warning else ink.muted, style = figures)
            }) { Text(t(R.string.about_tokens, shortCount(used, locale), shortCount(of, locale)), color = ink.text, style = figures) }
            Spacer(Modifier.padding(top = Measure.gap, bottom = 4.dp).fillMaxWidth().height(if (parts == null) 4.dp else 8.dp).clip(CircleShape).drawBehind {
                drawRect(track)
                var from = 0f
                for ((part, colour) in all) {
                    if (part <= 0) continue
                    val wide = maxOf(size.width * part.toFloat(), 2.dp.toPx())
                    drawRect(colour, Offset(from, 0f), Size(wide, size.height))
                    from += wide + 1.dp.toPx()
                }
            })
            if (note != null) NameText(note, Modifier.padding(top = 4.dp), color = ink.muted, style = Type.second)
        }
        if (open != null) Glyph(G.ChevronRight, Modifier.padding(start = Measure.gap), tint = ink.muted, size = 18.dp.grown())
    }
}

/** What goes on by itself, one row each, those among it that wait for the person as [asking], and under a line from side to side the sub-agents that [ended] beside
 * those at work. So many of the last rows that a command [printed] stand under it. */
internal fun MutableList<AboutRow>.goingRows(room: ChatRoom, going: List<ChatItem>, ended: List<ChatItem>, asking: Set<String>, printed: Int = 0, show: (ChatItem) -> Unit) {
    for (item in going) add(AboutRow("going-${item.id}") { GoingRow(room, item, item.id in asking, last = ended.isNotEmpty() && item === going.last(), printed) { show(item) } })
    for (item in ended) add(AboutRow("ended-${item.id}") { GoingRow(room, item, asks = false, last = item === ended.last()) { show(item) } })
}

/** What something that goes on by itself is called: by the agent's own words for it, else as its command or as what the sub-agent was given. */
@Composable
internal fun goesBy(item: ChatItem): String {
    val command = item.json.text("verb") != "agent"
    val does = item.about ?: item.json.text(if (command) "short" else "what").ifBlank { item.json.text(if (command) "what" else "short") }
    return does.ifBlank { said(item.title.ifEmpty { item.json.text("verb") }) }
}

/** Something that goes on by itself: what it is and for how long, and its stop. Under a sub-agent what it does now, or that it asks something; of one that ended how
 * long it took, and what came of it (0.48). Under a command the last rows that it [printed], so many of them, and with a press as many as a step has. A press shows it in the
 * conversation. */
@Composable
internal fun GoingRow(room: ChatRoom, item: ChatItem, asks: Boolean, last: Boolean = false, printed: Int = 0, show: () -> Unit) {
    val command = item.json.text("verb") != "agent"
    val works = item.state == "doing"
    val what = goesBy(item)
    val time = (if (works) since(room, item) else item.json.optLong("ms"))?.takeIf { it >= 1_000 }?.let { duration(it) }
    RuledRow(Modifier.clickable(role = Role.Button, onClick = show).tagged("going-${item.id}"), sign = { GoingSign(item.state, asks) }, whole = last) {
        Column(Modifier.weight(1f)) {
            WordsAndEnd(Type.body, first = true, end = time?.let { { Text(it, color = ink.muted, style = Type.second.copy(fontFeatureSettings = "tnum"), softWrap = false) } }) {
                Text(what, color = if (item.state == "stopped" || item.state == "done") ink.muted else ink.text,
                    style = if (item.about == null && !item.worded) Type.code else Type.body, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            when {
                asks -> Text(t(R.string.strip_asks), color = ink.warning, style = Type.second)
                command -> Text(t(R.string.about_command), color = ink.muted, style = Type.second)
                works -> DoesNow(room, item)
                else -> Text(cameWords(item), color = if (item.state == "failed") ink.danger else ink.muted, style = Type.second, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            room.actProblem[item.id]?.let { NameText(saidSentences(it), Modifier.padding(top = 2.dp), color = ink.danger, style = Type.second) }
            if (command && works && printed > 0) {
                var whole by rememberSaveable(item.id) { mutableStateOf(false) }
                LiveLines(item, if (whole) FIT else printed, press = if (printed < FIT) ({ whole = !whole }) else null)
            }
        }
        // The round of it ends where the lines do.
        if (works && stops(item)) StepStop(room, item, what, Modifier.offset(x = 8.dp))
    }
}

/** What fails stands out, and what asks; how the others ended is quiet. */
@Composable
private fun GoingSign(state: String, asks: Boolean) {
    val size = 18.dp.grown()
    when (state) {
        "doing" -> StatusGlyph(if (asks) Status.Question else Status.Working, size = size)
        "failed" -> StatusGlyph(Status.Failed, size = size)
        else -> {
            val words = t(if (state == "stopped") R.string.turn_stopped else R.string.finished)
            Glyph(if (state == "stopped") G.CircleStop else G.CircleCheck, Modifier.semantics { contentDescription = words }, tint = ink.muted, size = size)
        }
    }
}

/** What a sub-agent at work does now, and since when. What is not known of one is not said. */
@Composable
private fun DoesNow(room: ChatRoom, item: ChatItem) {
    val does = item.json.optJSONObject("does")
    val words = does?.text("text")?.ifBlank { null }?.let { visibleText(saidNow(it)) }
    val time = does?.optLong("since")?.takeIf { it > 0 }?.let { clockOf(room) - it }?.takeIf { it >= 1_000 }?.let { duration(it) }
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(words ?: t(R.string.helpers_one), Modifier.weight(1f, fill = false), color = ink.muted, style = Type.second, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (time != null) Text(time, color = ink.quiet, style = Type.second.copy(fontFeatureSettings = "tnum"), softWrap = false)
    }
}

/** One line of what came of a sub-agent that ended, in its own words: why it failed, else how its report begins. Only what the program says of it is said in the
 * phone's language. */
@Composable
internal fun cameWords(item: ChatItem): String {
    val came = item.json.text("came")
    return when {
        came.isNotBlank() -> if (item.state != "failed" && came == item.json.text("why")) saidSentences(came) else visibleText(came)
        item.state == "failed" -> t(R.string.turn_failed)
        item.state == "stopped" -> t(R.string.turn_stopped)
        else -> t(R.string.finished)
    }
}

/** One of the things the agent set out to do. */
@Composable
private fun TodoRow(step: JSONObject) {
    val state = step.text("state")
    RuledRow(Modifier.semantics(mergeDescendants = true) {}, sign = {
        when (state) {
            "done" -> StatusGlyph(Status.Done, size = 18.dp.grown())
            "doing" -> StatusGlyph(Status.Working, size = 18.dp.grown())
            else -> Glyph(G.Circle, tint = ink.quiet, size = 18.dp.grown())
        }
    }) { NameText(step.text("text"), Modifier.weight(1f), color = if (state == "done") ink.muted else ink.text, style = Type.body) }
}

/** How much of the work is shown: one choice for every chat on this phone. */
@Composable
private fun ShowsRow() {
    val settings = prefs
    var open by remember { mutableStateOf(false) }
    Box {
        FactRow(t(R.string.about_shows), SHOWS.firstOrNull { it.first == settings.chatSteps }?.let { t(it.second) }.orEmpty(), "chat-shows", sign = G.ChevronsUpDown) { open = true }
        Box(Modifier.align(Alignment.BottomEnd).padding(end = Measure.margin)) {
            MenuPopup(open, { open = false }) {
                group { for ((value, words) in SHOWS) item(t(words), tag = "shows-$value", chosen = value == settings.chatSteps) { settings.chatSteps(value) } }
            }
        }
    }
}

/** Where a chat opens that nobody read in shortly before: one choice for every chat on this phone, too. */
@Composable
private fun OpensRow() {
    val settings = prefs
    var open by remember { mutableStateOf(false) }
    Box {
        FactRow(t(R.string.about_opens), OPENS.firstOrNull { it.first == settings.chatOpens }?.let { t(it.second) }.orEmpty(), "chat-opens", sign = G.ChevronsUpDown) { open = true }
        Box(Modifier.align(Alignment.BottomEnd).padding(end = Measure.margin)) {
            MenuPopup(open, { open = false }) {
                group { for ((value, words) in OPENS) item(t(words), tag = "opens-$value", chosen = value == settings.chatOpens) { settings.chatOpens(value) } }
            }
        }
    }
}

/** A light tick while an answer is written: one choice for every chat on this phone, off until somebody wants it. */
@Composable
private fun TicksRow() {
    val settings = prefs
    RuledSwitch(t(R.string.about_ticks), settings.writeTick, "chat-ticks") { settings.toggle("writeTick", it) }
}

private val OPENS = listOf("end" to R.string.opens_end, "said" to R.string.opens_said)

private val SHOWS = listOf(Shows.EVERYTHING.steps to R.string.shows_everything, Shows.HIDE.steps to R.string.shows_hide, Shows.MESSAGES.steps to R.string.shows_messages,
    Shows.ANSWERS.steps to R.string.shows_answers)

/** A sign before the words of a row, and from it to them. */
private val ROW_SIGN = 20.dp
private val AFTER_SIGN = 12.dp
/** Over and under the words of a row: with one line of them it is as high as a finger. */
private val ROUND_ROW = 12.dp
/** Over a part's name, besides what that keeps free itself. */
private val OVER_PART = 18.dp
