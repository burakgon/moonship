package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.Answer as Reply
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.AtFirstLine
import com.bgnresearch.moonship.kit.CardNote
import com.bgnresearch.moonship.kit.CardPress
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Net
import com.bgnresearch.moonship.kit.NetLine
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PageMenu
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.QUIET
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.SwitchRow
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.WordsAndEnd
import com.bgnresearch.moonship.kit.card
import com.bgnresearch.moonship.kit.grown
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/** One scheduled task: whether it is on and when it runs, its runs, what it says, and where and with what it works; at its foot what can be done with it now. */
internal class TaskPage(val host: Computer, val id: String) : TaskPanel() {
    override val subject get() = subject(host, id)
    /** What a form that changed it has to say here, once. */
    var words by mutableStateOf<String?>(null)
    /** It was deleted here, and its page is on its way out. */
    var over = false

    companion object {
        fun subject(host: Computer, id: String): Any = listOf("task", host, id)
    }
}

/** As many runs show at first. */
private const val RUNS = 5
/** So many letters of an answer are in its line at most. */
private const val SUMMARY = 384

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TaskScreen(fleet: Fleet, page: TaskPage) {
    val host = page.host
    val id = page.id
    val book = host.schedule
    // On its way out it stays as it was.
    val seen = remember { arrayOfNulls<JSONObject>(1) }
    val task = book.task(id) ?: seen[0].takeIf { page.over }
    SideEffect { seen[0] = task }
    val away = isAway(host)
    val ways = taskWays(fleet, ofList = false)
    TaskReads(listOf(host))
    PageReads(host, id, task)
    LaunchedEffect(page.words) {
        page.words?.let { ways.asks.say(it) }
        page.words = null
    }
    var deleting by rememberSaveable { mutableStateOf(false) }
    // Taken away elsewhere, there is nothing left to ask about.
    LaunchedEffect(task == null) { if (task == null) deleting = false }
    var pulled by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    Column(Modifier.fillMaxSize().testTag("task-page")) {
        PageHead(if (task != null) visibleText(task.text("name", 200)) else t(R.string.tab_tasks),
            subtitle = if (away) t(host.awayWord) else null, back = { fleet.back() }) {
            if (task != null) TaskMenu(fleet, page, task, ways.asks, away) { deleting = true }
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            if (task == null) NoTask(host, book.place(!away, host.connecting), ways)
            else PullToRefreshBox(pulled, {
                scope.launch {
                    pulled = true
                    try {
                        coroutineScope {
                            launch { book.fetch() }
                            launch { book.fetchRuns(id) }
                            talkOf(task)?.let { (agent, talk) -> book.conversation(agent, talk) }
                        }
                    } finally {
                        pulled = false
                    }
                }
            }, Modifier.fillMaxSize()) { TaskCards(fleet, host, task, ways, book.clockAt(minutes()), away) }
        }
        if (task != null) {
            if (away) WayBackFoot(host, ways.back) else TaskFoot(fleet, host, task, ways.asks)
        }
    }
    if (deleting && task != null) AskBeside(t(R.string.task_delete_ask, visibleText(task.text("name", 200))),
        listOf(Reply(t(R.string.task_delete_yes), "task-delete-yes", enabled = !away) {
            ways.asks.order(host, "remove", id) {
                // What was written to change it has nothing left to change.
                (fleet.panel as? TaskForm)?.takeIf { it.host === host && it.id == id }?.cancel()
                TaskDrafts.of(fleet.app).forget(host.id, id)
                page.over = true
                fleet.close(page)
            }
        }), { deleting = false }, "task-delete-ask", listOf(t(R.string.task_delete_about)))
}

/** What only this page shows of a task: its runs, read as it opens and whenever the list tells of something newer; what they lead to; and what its conversation has. */
@Composable
private fun PageReads(host: Computer, id: String, task: JSONObject?) {
    val book = host.schedule
    val link = host.connectionId.takeIf { host.interactive }
    val last = task?.optJSONObject("last")
    LaunchedEffect(link, id, last?.text("run"), last?.text("end"), task?.optBoolean("running")) { if (link != null) book.fetchRuns(id) }
    val talk = task?.let(::talkOf)
    LaunchedEffect(link, talk) { if (link != null && talk != null) book.conversation(talk.first, talk.second) }
    val able = host.conversations.able
    LaunchedEffect(link, able) { if (able) host.conversations.freshen() }
}

/** The agent and the id of the conversation a task goes on in, for one that does. */
private fun talkOf(task: JSONObject): Pair<String, String>? =
    task.optJSONObject("place")?.takeIf { it.text("kind") == "conversation" }?.let { it.text("agent", 32) to it.text("id", 512) }

/** The page where the task is not to be seen: each reason in its own words. */
@Composable
private fun NoTask(host: Computer, place: PlaceState, ways: TaskWays) {
    val book = host.schedule
    val name = visibleText(host.profile.name)
    val told = place == PlaceState.Full || place == PlaceState.Empty
    PlaceState(if (told || place == PlaceState.Offline) PlaceState.Empty else place, name, tag = "task-place", retry = { book.tryAgain() },
        failed = book.refused?.let(ways.sentences) ?: t(R.string.inbox_no_answer, name),
        old = PlaceWords(t(R.string.tasks_empty), t(R.string.task_update), t(R.string.updates_way), G.Clock3) { ways.update(host) },
        empty = when {
            place == PlaceState.Offline -> awayWords(host, ways.back)
            book.unreadable -> PlaceWords(t(R.string.tasks_unread), book.warning?.let(ways.sentences), icon = G.Clock3)
            else -> PlaceWords(t(R.string.task_missing), icon = G.Clock3)
        })
}

/** What can be done with a task besides its main action. */
@Composable
private fun TaskMenu(fleet: Fleet, page: TaskPage, task: JSONObject, asks: TaskAsks, away: Boolean, delete: () -> Unit) {
    val host = page.host
    val free = !away && host.schedule.order(page.id) == null
    val goes = task.optBoolean("running") || task.asksPerson
    val answers = asking(host, task) != null
    PageMenu("task-menu") {
        group {
            item(t(R.string.task_edit), G.Pencil, "task-edit", enabled = free) { fleet.editTask(host, task) }
            item(t(R.string.task_duplicate), G.Copy, "task-duplicate", enabled = free) {
                asks.order(host, "duplicate", page.id) { copy ->
                    // The copy is the one to go on with, where the person still looks at this one.
                    if (copy != null && fleet.panel === page) {
                        fleet.close(page)
                        fleet.open(TaskPage(host, copy.text("id")))
                    }
                }
            }
            // The main action is to answer then.
            if (answers) item(t(R.string.task_stop_run), G.CircleStop, "task-stop", enabled = free) { asks.order(host, "stop", page.id) }
        }
        group {
            item(t(R.string.task_delete), G.Trash, "task-delete", note = if (goes) t(R.string.task_delete_running) else null, enabled = free && !goes, danger = true,
                onClick = delete)
        }
    }
}

/** The page's one main action: to answer where a run asks, to stop the one that goes, else to run it now. */
@Composable
private fun TaskFoot(fleet: Fleet, host: Computer, task: JSONObject, asks: TaskAsks) {
    val id = task.text("id")
    val order = host.schedule.order(id)
    val way = asking(host, task)
    val does = when {
        // Told to stop in the menu, it says here that it is on its way.
        order == "stop" -> "stop"
        way != null -> "answer"
        task.optBoolean("running") || task.asksPerson -> "stop"
        else -> "run"
    }
    // A run ends and begins by itself, and the page can have come just now, under the second tap on its row: a press on what was not there yet is not meant.
    val since = remember(does) { SystemClock.elapsedRealtime() }
    PageFoot {
        MainAction(t(when (does) {
            "answer" -> R.string.task_open_talk
            "stop" -> R.string.task_stop_run
            else -> R.string.task_run_now
        }), tag = "task-$does", busy = order == does || does == "answer" && opens(host, way)) {
            if (SystemClock.elapsedRealtime() - since < 350) return@MainAction
            if (does == "answer" && way != null) go(fleet, host, way, asks)
            else asks.order(host, does, id) { if (does == "run") asks.say(R.string.task_starts) }
        }
    }
}

/** Its groups, each on a plane of its own. */
@Composable
private fun TaskCards(fleet: Fleet, host: Computer, task: JSONObject, ways: TaskWays, clock: TaskClock, away: Boolean) {
    val book = host.schedule
    val told = ways.told
    val id = task.text("id")
    val on = book.on(task)
    val by = task.text("by", 200)
    val computer = visibleText(host.profile.name)

    val next = when {
        !on -> t(R.string.task_off)
        // Switched on a moment ago, its computer has not said yet when it runs.
        !task.optBoolean("on") && task.whole("next") <= 0 -> ""
        else -> told.next(task, clock)
    }
    val warnings = listOfNotNull(book.warning?.let(ways.sentences), if (on || by.isEmpty()) null else t(R.string.task_made_waiting, maker(by)),
        task.text("barred", 600).takeIf { it.isNotEmpty() }?.let { t(R.string.task_barred_tail, ways.sentences(it)) })
    val apart = told.apart(clock, computer)

    val runs = book.runs(task)
    val last = task.optJSONObject("last")
    val known = last == null || id in book.histories
    val failed = !away && book.runsFailed(id)
    var late by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(QUIET)
        late = true
    }
    var every by rememberSaveable { mutableStateOf(false) }
    var unfolded by rememberSaveable { mutableStateOf("") }
    val hang = Measure.inset + 20.dp.grown() + 10.dp

    val request = visible(task.text("words", 20_000).trim().replace("\r\n", "\n").replace("\t", "    "), breaks = false)
    val long = request.length > 700 || request.count { it == '\n' } > 11
    var whole by rememberSaveable { mutableStateOf(false) }
    val files = (task.optJSONArray("filePaths")?.length() ?: 0).let { if (it == 0) "" else pluralStringResource(R.plurals.task_file_count, it, it) }

    val place = task.optJSONObject("place") ?: JSONObject()
    val talk = talkOf(task)
    val (may, about) = mayWords(task.text("may"))
    val profile = host.agentProfiles?.firstOrNull { it.id == task.text("profile", 256).ifEmpty { "claude" } }
    val (now, caution) = nowLine(book.conversations["${talk?.first} ${talk?.second}"])
    val locale = LocalConfiguration.current.locales[0]
    val notes = listOfNotNull(
        if (talk != null) now to (if (caution == ink.warning) caution else ink.muted) else t(about) to (if (task.text("may") == "full") ink.warning else ink.muted),
        if (talk == null && task.optBoolean("notInGit")) t(R.string.task_not_in_git) to ink.warning else null,
        if (talk == null) ownSettings(profile?.ownHome.orEmpty(), profile?.ownProgram.orEmpty())?.let { it to ink.warning } else null,
        if (by.isNotEmpty() && on) t(R.string.task_made_on, maker(by).replaceFirstChar { it.titlecase(locale) }) to ink.muted else null)
    val several = fleet.saved.count { it.profile.isBridge } > 1

    LazyColumn(Modifier.fillMaxSize().testTag("task-facts"), contentPadding = PaddingValues(bottom = FOOT_FADE)) {
        card("plan", apart = 8.dp, under = if (warnings.isEmpty() && apart == null) null else ({
            for (warning in warnings) CardNote(warning, tint = ink.warning)
            if (apart != null) CardNote(apart)
        })) {
            row("on") { SwitchRow(t(R.string.task_on), on, tag = "task-switch", enabled = !away) { ways.asks.turn(host, id, it) } }
            fact("when", R.string.task_label_when, told.often(task, clock))
            fact("next", R.string.task_label_next, next)
        }
        card("history", R.string.task_history) {
            if (runs.isEmpty()) row("none") { Quiet(t(R.string.task_no_runs)) }
            for (run in if (every) runs else runs.take(RUNS)) {
                val at = run.text("run")
                row("run/$at", hang) {
                    val way = if (away) null else way(host, run)
                    RunLine(host, run, told, clock, hang, if (way == null) null else ({ go(fleet, host, way, ways.asks) }), opens(host, way), open = unfolded == at) {
                        unfolded = if (unfolded == at) "" else at
                    }
                }
            }
            if (!every && runs.size > RUNS) row("all") { CardPress(t(R.string.home_show_all), "task-runs-all") { every = true } }
            if (failed) row("unread") { NetLine(Net.Failed, t(R.string.task_runs_unread), tag = "task-runs-unread", action = t(R.string.kit_try_again)) { book.tryRuns(id) } }
            else if (!known && late && !away) row("reading") { Quiet(t(R.string.task_reading)) }
        }
        // What stands under the runs comes with them, or once they take long: it would be pushed down under the finger else.
        if (!known && !failed && !late && !away) return@LazyColumn
        card("says", R.string.task_request) {
            if (request.isNotEmpty()) row("words") {
                SelectionContainer(Modifier.fillMaxWidth().padding(horizontal = Measure.inset, vertical = 12.dp)) {
                    Text(request, Modifier.testTag("task-says"), color = ink.text, style = Type.body, maxLines = if (long && !whole) 12 else Int.MAX_VALUE,
                        overflow = TextOverflow.Ellipsis)
                }
            }
            if (long && !whole) row("all") { CardPress(t(R.string.home_show_all), "task-words-all") { whole = true } }
            if (files.isNotEmpty()) row("files") {
                Row(Modifier.padding(horizontal = Measure.inset, vertical = 12.dp), Arrangement.spacedBy(10.dp)) {
                    AtFirstLine(Type.body) { Glyph(G.Paperclip, tint = ink.muted, size = 18.dp.grown()) }
                    NameText(files, color = ink.muted, style = Type.body)
                }
            }
        }
        card("place", under = { for ((words, tint) in notes) CardNote(words, tint = tint) }) {
            if (several) fact("computer", R.string.task_computer, computer)
            if (talk == null) {
                fact("where", R.string.task_label_where, if (task.optBoolean("notInGit")) R.string.task_folder_itself else R.string.task_new_workspace)
                fact("project", R.string.task_project, taskPlace(host, task, ""))
                visibleText(place.text("branch", 200)).takeIf { it.isNotEmpty() }?.let { fact("branch", R.string.task_branch, it) }
                fact("agent", R.string.task_label_agent, profileWords(host, task))
                fact("may", R.string.task_permission, may)
            } else {
                fact("where", R.string.task_label_where, R.string.task_one_conversation)
                val title = visibleText(place.text("title", 200))
                if (title.isEmpty()) fact("talk", R.string.task_conversation, R.string.task_untitled) else fact("talk", R.string.task_conversation, title)
                fact("agent", R.string.task_label_agent, AgentProgram.told(talk.first, "")?.label ?: visibleText(talk.first))
            }
        }
        card("runs", R.string.task_while) {
            fact("limit", R.string.task_limit, told.limit(task.whole("limit")))
            fact("overlap", R.string.task_if_still, told.overlap(task.text("overlap")))
            visible(task.text("check", 2_000).trim(), breaks = false).takeIf { it.isNotEmpty() }?.let { check ->
                row("check") {
                    Column(Modifier.fillMaxWidth().padding(horizontal = Measure.inset, vertical = 12.dp), Arrangement.spacedBy(4.dp)) {
                        NameText(t(R.string.task_label_check), style = Type.body)
                        SelectionContainer { Text(check, color = ink.muted, style = Type.code) }
                    }
                }
            }
            fact("sleep", R.string.task_after_sleep, if (task.optBoolean("catchUp")) R.string.task_on else R.string.task_off)
        }
    }
}

/** What a card says in the place of its rows. */
@Composable
private fun Quiet(words: String) = NameText(words, Modifier.padding(horizontal = Measure.inset, vertical = 12.dp), ink.muted, Type.body)

/** One run: how it ended, when it was and how long it took; and under that its agent's last words, and what else there is to say of it. What did not end well says that
 * first. A press goes to what it left, and while that [opens] a ring turns at its end. Where nothing is left it unfolds all that was said, and folds it again. */
@Composable
private fun RunLine(host: Computer, run: JSONObject, told: TaskTold, clock: TaskClock, hang: Dp, go: (() -> Unit)?, opens: Boolean, open: Boolean, unfold: () -> Unit) {
    val ended = run.text("end")
    val end = told.end(run)
    val began = told.began(run, clock)
    val took = told.took(run)
    val all = remember(run) { VisualLines.without(run.text("answer")).trim() }
    val answer = told.answer(run)
    val about = told.about(run)
    var cut by remember(answer, about) { mutableStateOf(false) }
    // Where it leads somewhere, its words are there too. Else more was said than its line shows, or than has room there.
    val unfolds = go == null && (open || cut || all.length > SUMMARY || all.lines().count { it.isNotBlank() } > 1)
    val whole = open && unfolds
    val press = go ?: unfold.takeIf { unfolds }
    val state = if (unfolds) t(if (open) R.string.home_unfolded else R.string.home_folded) else null
    val more = if (largeText) 2 else 1
    val said = Triple(if (whole) "" else answer, ink.muted, 2 * more)
    val why = Triple(about, if (planStopped(run)) ink.warning else ink.muted, 3 * more)
    val lines = (if (ended == "done" || ended == "quiet") listOf(said, why) else listOf(why, said)).filter { it.first.isNotEmpty() }
    val spoken = (listOf(end, began, if (took == end) "" else took).filter { it.isNotEmpty() } + lines.map { it.first }).joinToString(", ")
    Column {
        Row(Modifier.fillMaxWidth().testTag("run-" + run.text("run")).then(if (press == null) Modifier else Modifier.clickable(role = Role.Button, onClick = press))
            .clearAndSetSemantics {
                contentDescription = spoken
                if (press != null) role = Role.Button
                if (state != null) stateDescription = state
            }.padding(start = Measure.inset, end = Measure.gap, top = 10.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            AtFirstLine(Type.body, Modifier.align(Alignment.Top)) { StatusGlyph(endSign(ended), size = 18.dp.grown(), silent = true) }
            Column(Modifier.weight(1f).padding(start = 10.dp), Arrangement.spacedBy(1.dp)) {
                WordsAndEnd(Type.body, gap = 10.dp, below = 0.dp, first = true, end = { Text(took, color = ink.muted, style = Type.body.copy(fontFeatureSettings = "tnum")) }) {
                    NameText(began, style = Type.body)
                }
                for ((words, tint, most) in lines) Text(words, color = tint, style = Type.second, maxLines = if (whole) Int.MAX_VALUE else most,
                    overflow = TextOverflow.Ellipsis, onTextLayout = { if (it.hasVisualOverflow) cut = true })
            }
            // Its room is there in each run, so that the times stand under each other.
            Box(Modifier.padding(start = 6.dp).size(18.dp.grown()), contentAlignment = Alignment.Center) {
                if (opens) TurningRing(size = 18.dp.grown(), tint = ink.muted)
                else if (press != null) Glyph(if (go != null) G.ChevronRight else if (open) G.ChevronUp else G.ChevronDown, tint = ink.quiet, size = 18.dp.grown())
            }
        }
        if (whole && all.isNotEmpty()) Box(Modifier.padding(start = hang, end = Measure.inset, bottom = 14.dp)) { Answer(host, all) }
    }
}

/** What a run left that can be opened. */
private sealed interface RunWay {
    class Tab(val terminal: Int) : RunWay
    class Talk(val conversation: Conversation) : RunWay
    class Place(val workspace: WorkspaceInfo) : RunWay
}

/** Where [run] leads, to the nearest that is still there: its tab, its conversation, its workspace. */
private fun way(host: Computer, run: JSONObject): RunWay? {
    val terminal = run.whole("terminal").coerceIn(0, Int.MAX_VALUE.toLong()).toInt()
    if (terminal > 0 && host.sessions[terminal]?.closing == false) return RunWay.Tab(terminal)
    val agent = run.text("agent", 32)
    val session = run.text("session", 512)
    val rows = host.conversations.rows
    val talk = rows?.firstOrNull { it.agent == agent && it.id == session }
        // Which there are has not been told yet: its computer says then whether this one is.
        ?: if (rows != null || !host.conversations.able || session.isEmpty() || AgentProgram.entries.none { it.chatName == agent }) null
        else Conversation(agent, session, "", "", 0, chat = true)
    if (talk != null) return RunWay.Talk(talk)
    val workspace = run.text("workspace", 64)
    return host.projects.listing.workspaces.firstOrNull { it.id.isNotEmpty() && it.id == workspace }?.let { RunWay.Place(it) }
}

/** The conversation that [way] leads to is on its way. */
private fun opens(host: Computer, way: RunWay?): Boolean {
    val talk = (way as? RunWay.Talk)?.conversation ?: return false
    return host.conversations.opening?.let { it.agent == talk.agent && it.id == talk.id } == true
}

/** Where a run that waits for the person can be answered. */
private fun asking(host: Computer, task: JSONObject): RunWay? = if (task.asksPerson) task.optJSONObject("last")?.let { way(host, it) } else null

private fun go(fleet: Fleet, host: Computer, way: RunWay, asks: TaskAsks) {
    when (way) {
        is RunWay.Tab -> fleet.show(host, way.terminal)
        is RunWay.Talk -> host.conversations.press(fleet, way.conversation) { asks.say(it) }
        is RunWay.Place -> host.projects.activate(fleet, way.workspace)
    }
}
