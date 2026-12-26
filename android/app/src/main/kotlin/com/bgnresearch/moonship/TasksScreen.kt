package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.OnOff
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.SectionTitle
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.toEnd
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/** The list of scheduled tasks: what every computer runs by itself, and when. */
internal class TasksPage(val fleet: Fleet) : TaskPanel() {
    /** The list was drawn. Until then it waits for the computers that are there, so that their tasks come into it together. */
    var shown by mutableStateOf(false)
}

/** A press opens a task's page, also while its computer is away; the switch at a row's end turns the task on and off. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TasksScreen(fleet: Fleet, page: TasksPage) {
    // One that is reached over SSH alone runs no tasks.
    val hosts = fleet.saved.filter { it.profile.isBridge }
    val lone = hosts.singleOrNull()
    val away = buildSet { for (host in hosts) key(host.id) { if (isAway(host)) add(host.id) } }
    val places = hosts.map { it.schedule.place(it.id !in away, it.connecting) }
    val held = isHeld(page, places)
    val listed = !held && hosts.any { !it.schedule.tasks.isNullOrEmpty() }
    val ways = taskWays(fleet, ofList = true)
    TaskReads(hosts)
    // A new task begins on the computer in front where that takes tasks, else on the first that does. Its form offers the others.
    val first = hosts.filter { it.schedule.able }.let { able -> able.firstOrNull { it === fleet.selected } ?: able.firstOrNull() }
    val make = first?.let { host -> { fleet.newTask(host) } }
    Column(Modifier.fillMaxSize().testTag("tasks-page")) {
        val gone = lone?.takeIf { it.id in away }
        PageHead(t(R.string.tasks_title), subtitle = gone?.let { t(it.awayWord) },
            back = if (LocalAsTab.current) null else ({ fleet.back() })) {
            HeadControl(G.Plus, t(R.string.task_new), tag = "tasks-new", enabled = make != null) { make?.invoke() }
        }
        val foot = gone?.takeIf { listed }
        val open = remember { OpenRow() }
        // No row here is swiped, and none sleeps until a time.
        val list = ListPage(fleet, LocalFrame.current.panes, minutes(), open, searching = false, at = { "" }, connect = ways.back)
        val parts = hosts.mapIndexed { at, host -> TaskPart(host, places[at], host.id in away, several = lone == null, listed, behind = host.awaits?.id in away) }
        var pulled by remember { mutableStateOf(false) }
        val scope = rememberCoroutineScope()
        PullToRefreshBox(pulled, {
            scope.launch {
                pulled = true
                try {
                    coroutineScope { for (host in hosts) launch { host.schedule.fetch() } }
                } finally {
                    pulled = false
                }
            }
        }, Modifier.weight(1f).fillMaxWidth()) {
            val none: @Composable () -> Unit = { NoTasks(parts, held, ways, make) }
            if (held || !listed && parts.none { it.says }) none()
            else LazyColumn(Modifier.fillMaxSize().then(if (foot == null) Modifier.toEnd() else Modifier).testTag("tasks-list"),
                contentPadding = PaddingValues(bottom = if (foot != null) FOOT_FADE else 12.dp + LocalEnd.current)) {
                for (part in parts) tasksOf(part, list, ways)
                if (!listed) item("place") { Box(Modifier.fillParentMaxHeight(.75f)) { none() } }
            }
        }
        if (foot != null) WayBackFoot(foot, ways.back)
    }
}

/** Whether the page waits with its first drawing: with several computers, until each that is there has told what it runs, so that no row steps in between others under
 * the finger. One that takes long is not waited for, and later nothing is held back. */
@Composable
private fun isHeld(page: TasksPage, places: List<PlaceState>): Boolean {
    val several = places.size > 1
    val waits = several && (PlaceState.Reading in places || places.all { it == PlaceState.Dialing })
    LaunchedEffect(page, several, waits) {
        if (!several) return@LaunchedEffect
        if (waits) delay(1_500)
        page.shown = true
    }
    return waits && !page.shown
}

/** Asks [hosts] for their tasks again and again while these are seen: a run begins and ends by itself. */
@Composable
internal fun TaskReads(hosts: List<Computer>) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val here = hosts.filter { it.interactive }
    // Where a run begins or ends, the wait until it is asked again is another one.
    val goes = here.map { host -> host.schedule.tasks.orEmpty().any { it.optBoolean("running") } }
    LaunchedEffect(here.map { it.connectionId }, goes) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            // Each in its own time, so that one that does not answer holds up no other.
            for (host in here) launch {
                while (true) {
                    host.schedule.refresh()
                    delay(host.schedule.pause())
                }
            }
        }
    }
}

/** What the rows and the page of a task say and do. */
internal class TaskWays(val told: TaskTold, val asks: TaskAsks, val sentences: (String) -> String, val back: (Computer) -> Unit, val update: (Computer?) -> Unit)

/** What is asked of a task. It goes on also once its page is left, and what became of it is said in the app's one line: over the list for its rows ([ofList]), over a task's
 * page for that. */
internal class TaskAsks(private val own: Words, private val sentences: (String) -> String, private val ofList: Boolean) {
    fun turn(host: Computer, id: String, on: Boolean) {
        host.scope.launch { host.schedule.turn(id, on)?.let { refused(host, it) } }
    }

    /** `run`, `stop`, `duplicate` or `remove`; [done] as soon as the computer has it, with the task as it is then. */
    fun order(host: Computer, verb: String, id: String, done: (JSONObject?) -> Unit = {}) {
        host.scope.launch { host.schedule.order(verb, id, taken = done)?.let { refused(host, it) } }
    }

    fun say(words: String, failed: Boolean = false) = ListFoot.say(words, null, failed, ofList)
    fun say(words: Int) = say(own(words, emptyArray()))
    /** Why a conversation did not go on. */
    fun say(note: ResumeNote) = say(when (note) {
        is ResumeNote.Said -> sentences(note.words)
        is ResumeNote.Own -> own(note.words, emptyArray())
    }, failed = true)

    private fun refused(host: Computer, why: TaskRefusal) =
        say(why.words?.let(sentences) ?: own(R.string.inbox_no_answer, arrayOf(visibleText(host.profile.name))), failed = true)
}

/** The same for the list of tasks and for a task's page. */
@Composable
internal fun taskWays(fleet: Fleet, ofList: Boolean): TaskWays {
    val inSentences = inThisLanguage { sentences(it) }
    return TaskWays(taskTold(), TaskAsks(appWords(), inSentences, ofList), inSentences, waysBack(fleet), fleet::openUpdates)
}

/** What the list has of one computer. [several]: it is one of more; [listed]: some task is in the list, else one sentence in the middle says for all of them that there
 * is none; [behind]: it waits for another one that is away as well and has a line that says so. */
private class TaskPart(val host: Computer, val place: PlaceState, val away: Boolean, val several: Boolean, listed: Boolean, behind: Boolean) {
    val book = host.schedule
    val tasks = book.tasks.orEmpty()
    /** It is away, or did not answer. Where it is the only one, the head and the foot say that it is away. */
    val net = if (away) several && !behind else book.failed && (several || listed)
    /** What it said instead of its tasks, or why it runs none of them. */
    val word = if (away || book.failed || !several && !listed) null else book.refused ?: book.warning
    /** What stands in the place of its tasks. */
    val line = when (place) {
        PlaceState.Old -> R.string.task_update.takeIf { several }
        PlaceState.Empty -> R.string.tasks_empty.takeIf { listed }
        PlaceState.Reading -> R.string.task_reading.takeIf { listed }
        else -> null
    }
    val says = net || word != null || line != null
    /** Its name stands over what does not name it. */
    val named = several && (tasks.isNotEmpty() || word != null || line != null)
}

private fun LazyListScope.tasksOf(part: TaskPart, list: ListPage, ways: TaskWays) {
    val host = part.host
    val book = part.book
    if (part.named) item("name/${host.id}", "name") { SectionTitle(visibleText(host.profile.name)) }
    if (part.net) item("net/${host.id}", "net") { ComputerNet(host, part.away, "tasks", ways.back) { book.tryAgain() } }
    if (part.word != null) item("word/${host.id}", "line") { ListNote(ways.sentences(part.word), if (book.refused != null) ink.danger else ink.warning) }
    if (part.line != null) item("line/${host.id}", "line") {
        if (part.place == PlaceState.Old) UpdateSentence(t(part.line), Modifier.padding(start = Measure.margin)) { ways.update(host) } else ListNote(t(part.line), ink.muted)
    }
    items(part.tasks, key = { "task/${host.id}/${it.text("id")}" }, contentType = { "task" }) { task ->
        Box(if (prefs.reduceMotion) Modifier else Modifier.animateItem()) { ScheduleLine(list, ways, host, task, part.away) }
    }
}

@Composable
private fun ListNote(words: String, tint: Color) = NameText(words, Modifier.fillMaxWidth().padding(horizontal = Measure.margin, vertical = 6.dp), tint, Type.row)

/** The page where no task is listed: each reason in its own words. [make] begins a new task, where a computer is there that takes one. */
@Composable
private fun NoTasks(parts: List<TaskPart>, held: Boolean, ways: TaskWays, make: (() -> Unit)?) {
    val lone = parts.singleOrNull()
    val name = visibleText(lone?.host?.profile?.name.orEmpty())
    val warning = lone?.book?.warning?.let(ways.sentences)
    val none = t(R.string.tasks_empty)
    val place = when {
        held -> PlaceState.Reading
        lone != null -> lone.place
        parts.isEmpty() || parts.any { it.place == PlaceState.Empty } -> PlaceState.Empty
        parts.any { it.place == PlaceState.Reading } -> PlaceState.Reading
        // Each of them has a line that says why.
        else -> return
    }
    val here = place == PlaceState.Empty || place == PlaceState.Full
    PlaceState(if (place == PlaceState.Offline || here) PlaceState.Empty else place, name, tag = "tasks-place", retry = { lone?.book?.tryAgain() },
        failed = lone?.book?.refused?.let(ways.sentences) ?: t(R.string.inbox_no_answer, name), old = PlaceWords(none, t(R.string.task_update), t(R.string.updates_way), G.Clock3) { ways.update(lone?.host) },
        empty = when {
            place == PlaceState.Offline && lone != null -> awayWords(lone.host, ways.back)
            parts.isEmpty() -> PlaceWords(none, t(R.string.tasks_from), icon = G.Clock3)
            // That there are none is not known where they could not be read.
            lone?.book?.unreadable == true -> PlaceWords(t(R.string.tasks_unread), warning, icon = G.Clock3)
            else -> PlaceWords(none, warning ?: t(R.string.tasks_empty_about), if (make == null) null else t(R.string.task_new), G.Clock3) { make?.invoke() }
        })
}

/** A task as a clock lists its alarms: what runs and when, with its switch. At its head stands how its last run ended, or that one goes or waits for the person. */
@Composable
private fun ScheduleLine(list: ListPage, ways: TaskWays, host: Computer, task: JSONObject, gone: Boolean) {
    val book = host.schedule
    val id = task.text("id")
    val name = visibleText(task.text("name", 200))
    val on = book.on(task)
    val stands = ways.told.stands(task, on, book.clockAt(list.now))
    val whose = taskPlace(host, task, t(R.string.task_a_conversation))
    val by = task.text("by", 200)
    val added = if (on || by.isEmpty()) "" else t(if (madeBy(by).startsWith("a program", ignoreCase = true)) R.string.inbox_by_program_waits else R.string.inbox_by_agent_waits)
    val sign = taskSign(task)
    // What one does that goes now is in the words.
    val ended = task.optJSONObject("last")?.takeIf { sign != Status.Working && sign != Status.Question }?.let(ways.told::end).orEmpty()
    val large = largeText
    RowFrame(list, "task/${host.id}/$id", "task-$id", listOf(name, ended, stands, whose, added).filter { it.isNotEmpty() }.joinToString(", "), high = ListSize.tall,
        lit = list.beside && list.fleet.shows(TaskPage.subject(host, id)), faded = if (gone) AWAY else 1f, press = { list.fleet.openRow(TaskPage(host, id)) },
        end = {
            OnOff(on, Modifier.padding(start = ListSize.apart, end = ListSize.inside), name, "task-switch-$id", enabled = !gone) { ways.asks.turn(host, id, it) }
        }, mark = { StatusGlyph(sign, size = 20.dp.grown(), silent = true) }) {
        Column(Modifier.padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            NameText(name, color = if (on) ink.text else ink.muted, style = ListType.name, maxLines = if (large) 3 else 2)
            WhenAndWhose(stands, whose, if (task.asksPerson) ink.warning else ink.muted, if (large) 3 else 2)
            if (added.isNotEmpty()) NameText(added, color = ink.warning, style = ListType.line, maxLines = if (large) 4 else 2)
        }
    }
}

/** How a task stands and whose it is: on one line where both have room there, else whose it is under how it stands, not broken off behind it. */
@Composable
private fun WhenAndWhose(stands: String, whose: String, tint: Color, lines: Int) {
    if (whose.isEmpty()) return Under(stands, tint, lines)
    Layout(contents = listOf<@Composable () -> Unit>({ Under("$stands · $whose", tint, 1) }, { Under(stands, tint, lines) }, { Under(whose, tint, 1) })) { (both, how, who), space ->
        val loose = space.copy(minWidth = 0, minHeight = 0)
        val pieces = (if (both.first().maxIntrinsicWidth(Constraints.Infinity) <= space.maxWidth) both else how + who).map { it.measure(loose) }
        layout(pieces.maxOf { it.width }, pieces.sumOf { it.height }) {
            var y = 0
            for (piece in pieces) {
                piece.placeRelative(0, y)
                y += piece.height
            }
        }
    }
}

@Composable
private fun Under(words: String, tint: Color, lines: Int) = NameText(words, color = tint, style = ListType.line, maxLines = lines)
