package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Switch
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
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Conversation
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/** The Scheduled Tasks page: the tasks of every connected computer of 0.29, each computer under its name, as the window's
 * page lists them. A press opens a task's own page; the switch at a row's end turns it off and on; New Task makes one (0.30). */
internal class TasksPage(val fleet: Fleet) : TaskPanel() {
    /** Why a switch did not change: over the list. */
    var words by mutableStateOf<String?>(null)
    /** The switches asked and not answered yet, by "CONNECTION/ID". */
    val switching = androidx.compose.runtime.mutableStateListOf<String>()

    /** Turns a task of [host] off or on, once; the computer's words where it refused. */
    fun switch(host: Computer, id: String, on: Boolean) {
        val key = "${host.id}/$id"
        if (key in switching) return
        switching += key
        words = null
        host.scope.launch {
            try {
                host.schedule.act(if (on) "resume" else "pause", id)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                words = host.wordsOf(error)
            } finally {
                switching -= key
            }
        }
    }
}

/** A task's own page: what it is, Run Now or Stop Run, Edit (0.30), Duplicate, Delete, and its history. */
internal class TaskPage(val host: Computer, var id: String) : TaskPanel() {
    /** What was done, or why not: under the buttons. */
    var words by mutableStateOf<String?>(null)
    var deleting by mutableStateOf(false)

    fun act(fleet: Fleet, verb: String) = run({ words = host.wordsOf(it) }) {
        words = null
        val after = host.schedule.act(verb, id)
        when (verb) {
            "run" -> words = host.app.getString(R.string.task_starts)
            "duplicate" -> after?.text("id")?.takeIf { it.isNotEmpty() }?.let { copy -> fleet.back(); fleet.open(TaskPage(host, copy)) }
            "remove" -> fleet.back()
        }
    }
}

@Composable
internal fun TasksScreen(fleet: Fleet, page: TasksPage) {
    val hosts = fleet.saved.filter { it.schedule.able }
    val running = hosts.any { host -> host.schedule.tasks.orEmpty().any { it.optBoolean("running") } }
    // Read when the page opens, and again now and then while it is seen: often while a run goes.
    LaunchedEffect(page, hosts.map { it.connectionId }, running) {
        while (true) {
            for (host in hosts) host.schedule.read()
            delay(if (running) 10_000 else 60_000)
        }
    }
    Column(Modifier.fillMaxSize().testTag("tasks-page")) {
        // A new task goes to the computer in front, else the first; its form can choose another.
        val first = hosts.firstOrNull { it === fleet.selected } ?: hosts.firstOrNull()
        Top(t(R.string.tasks_title), null, if (LocalAsTab.current) null else ({ Tool(G.ArrowLeft, t(R.string.back)) { fleet.back() } })) {
            Tool(G.RefreshCw, t(R.string.tasks_refresh), Modifier.testTag("tasks-refresh")) { for (host in hosts) host.schedule.read() }
            if (first != null) androidx.compose.material3.TextButton({ fleet.newTask(first) }, Modifier.testTag("tasks-new")) {
                Glyph(G.Plus, tint = ink.tint, size = 16.dp)
                Text(t(R.string.list_new), Modifier.padding(start = 6.dp), color = ink.tint, fontSize = 15.sp)
            }
        }
        if (hosts.any { it.schedule.asking && it.schedule.tasks == null }) LinearProgressIndicator(Modifier.fillMaxWidth())
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("tasks-list"), contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = 28.dp)) {
            if (hosts.isEmpty()) item("none") { Quiet(t(R.string.tasks_no_computer)) }
            page.words?.let { item("words") { Waits(said(it)) } }
            for (host in hosts) {
                val book = host.schedule
                if (hosts.size > 1) item("h/${host.id}") { Section(visibleText(host.profile.name), Modifier.padding(start = 6.dp, top = 8.dp)) }
                if (book.older) item("o/${host.id}") { Waits(t(R.string.tasks_older)) }
                book.refused?.let { item("r/${host.id}") { Waits(said(it)) } }
                book.warning?.let { item("w/${host.id}") { Waits(saidSentences(it)) } }
                items(book.tasks.orEmpty(), key = { "t/${host.id}/${it.text("id")}" }) { task -> TaskRow(fleet, page, host, task) }
            }
            val read = hosts.isNotEmpty() && hosts.all { it.schedule.tasks != null || it.schedule.older || it.schedule.refused != null }
            if (read && hosts.all { it.schedule.tasks.isNullOrEmpty() }) item("empty") {
                Column(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 24.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(t(R.string.tasks_none), color = ink.text, fontSize = 19.sp, fontWeight = FontWeight.SemiBold)
                    Text(t(R.string.tasks_about), color = ink.muted, fontSize = 15.sp, lineHeight = 21.sp)
                    if (first != null) Action(t(R.string.task_new), Modifier.padding(top = 6.dp).testTag("tasks-new-first"), G.Plus) { fleet.newTask(first) }
                }
            }
        }
    }
}

/** A row of the list: the last run's dot (a turning ring while one runs), the name, when it runs next and how often, the
 * switch. A task a program made waits switched off, in the colour of what waits for the person. */
@Composable
private fun TaskRow(fleet: Fleet, page: TasksPage, host: Computer, task: JSONObject) {
    val id = task.text("id", 64)
    val on = task.optBoolean("on")
    val by = task.text("by", 200)
    val running = task.optBoolean("running")
    val clock = host.schedule.clock
    val next = when {
        running -> t(R.string.task_running_now)
        !on -> t(R.string.task_off)
        task.whole("next") > 0 -> t(R.string.task_next_short, shortMoment(task.whole("next"), clock))
        else -> t(R.string.task_no_more)
    }
    val waiting = by.isNotEmpty() && !on
    val second = if (waiting) t(R.string.task_made_waiting, maker(by))
        else listOfNotNull(next, whenWords(task, clock).ifEmpty { null }, t(R.string.task_in_folder).takeIf { task.optBoolean("notInGit") }).joinToString(" · ")
    Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).clip(RoundedCornerShape(12.dp))
        .clickable(role = Role.Button) { fleet.open(TaskPage(host, id)) }.padding(start = 8.dp, top = 8.dp, bottom = 8.dp).testTag("task-$id"),
        verticalAlignment = Alignment.CenterVertically) {
        // 0.31: how the last run ended in a word, "Last: failed", not a coloured dot; the ring only while one runs.
        if (running) Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) { RunDot("running") }
        Spacer(Modifier.width(if (running) 10.dp else 4.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(visibleText(task.text("name", 200)), color = if (on) ink.text else ink.muted, fontSize = 16.sp, fontWeight = FontWeight.Medium,
                maxLines = 1, overflow = TextOverflow.Ellipsis)
            val end = task.optJSONObject("last")?.text("end").orEmpty()
            val last = lastWords(end).takeIf { !running && !waiting }
            Text(androidx.compose.ui.text.buildAnnotatedString {
                if (last != null) {
                    pushStyle(androidx.compose.ui.text.SpanStyle(color = endTone(end)))
                    append(last)
                    pop()
                    append(" · ")
                }
                append(second)
            }, color = if (waiting) ink.warning else ink.quiet, fontSize = 13.5.sp, lineHeight = 18.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        val label = t(R.string.task_switch)
        Switch(on, { want -> page.switch(host, id, want) }, Modifier.padding(horizontal = 8.dp).semantics { contentDescription = label }
            .testTag("task-switch-$id"), enabled = "${host.id}/$id" !in page.switching)
    }
}

/** How the last run ended, in words: "Last: done", "Last: failed"; none before the first. */
@Composable
private fun lastWords(end: String): String? = when (end) {
    "done", "quiet" -> t(R.string.task_last_done)
    "failed" -> t(R.string.task_last_failed)
    "stopped" -> t(R.string.task_last_stopped)
    "missed" -> t(R.string.task_last_missed)
    "skipped" -> t(R.string.task_last_skipped)
    "asking" -> t(R.string.task_last_asks)
    else -> null
}

/** How a run ended, as a dot in its colour; a turning ring while it runs. */
@Composable
private fun RunDot(end: String) {
    if (end == "running") { WorkSign(size = 14.dp); return }
    Box(Modifier.size(9.dp).clip(CircleShape).background(endTone(end)))
}

@Composable
private fun endTone(end: String): Color = when (end) {
    "done", "quiet" -> ink.good
    "failed" -> ink.danger
    "asking", "stopped", "missed", "paused" -> ink.warning
    "" -> ink.hairline
    else -> ink.quiet
}

@Composable
private fun Waits(words: String) = Text(words, Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 8.dp), color = ink.warning,
    fontSize = 14.5.sp, lineHeight = 20.sp)

@Composable
private fun Quiet(words: String) = Text(words, Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 16.dp), color = ink.muted,
    fontSize = 15.sp, lineHeight = 21.sp)

@Composable
internal fun TaskScreen(fleet: Fleet, page: TaskPage) {
    val host = page.host
    val book = host.schedule
    val task = book.task(page.id)
    val place = task?.optJSONObject("place")
    val talk = place?.takeIf { it.text("kind") == "conversation" }
    LaunchedEffect(page, page.id) {
        book.read()
        book.history(page.id)
        if (talk != null) book.conversation(talk.text("agent", 32), talk.text("id", 128))
    }
    val running = task?.optBoolean("running") == true
    LaunchedEffect(page, running) {
        while (running) {
            delay(10_000)
            book.read()
            book.history(page.id)
        }
    }
    Column(Modifier.fillMaxSize().testTag("task-page")) {
        Top(task?.text("name", 200)?.let(::visibleText) ?: t(R.string.tasks_title), visibleText(host.profile.name),
            { Tool(G.ArrowLeft, t(R.string.back)) { fleet.back() } }) {
            if (task != null) {
                val label = t(R.string.task_switch)
                Switch(task.optBoolean("on"), { want -> page.act(fleet, if (want) "resume" else "pause") },
                    Modifier.padding(end = 10.dp).semantics { contentDescription = label }.testTag("task-switch"), enabled = !page.busy)
            }
        }
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("task-facts"), contentPadding = PaddingValues(start = 18.dp, end = 18.dp, bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (task == null) {
                item("gone") { Quiet(if (book.tasks == null) t(R.string.task_reading) else t(R.string.task_gone)) }
                return@LazyColumn
            }
            book.warning?.let { item("warning") { Waits(saidSentences(it)) } }
            item("facts") { Facts(host, task, book) }
            item("buttons") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (running) Action(t(R.string.task_stop_run), Modifier.testTag("task-stop"), G.CircleStop, busy = page.busy, secondary = true) { page.act(fleet, "stop") }
                    else Action(t(R.string.task_run_now), Modifier.testTag("task-run"), G.Play, busy = page.busy) { page.act(fleet, "run") }
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Action(t(R.string.task_edit), Modifier.weight(1f).testTag("task-edit"), G.Pencil, enabled = !page.busy, secondary = true) {
                            page.words = null
                            fleet.open(TaskForm(fleet, host, task))
                        }
                        Action(t(R.string.task_duplicate), Modifier.weight(1f).testTag("task-duplicate"), G.Copy, enabled = !page.busy, secondary = true) { page.act(fleet, "duplicate") }
                    }
                    Action(t(R.string.task_delete), Modifier.testTag("task-delete"), G.Trash, enabled = !page.busy && !running, danger = true) { page.deleting = true }
                    page.words?.let { Text(saidSentences(it), color = ink.muted, fontSize = 14.5.sp, lineHeight = 20.sp, modifier = Modifier.testTag("task-words")) }
                }
            }
            item("history-title") { Section(t(R.string.task_history)) }
            val runs = book.histories[page.id]
            when {
                runs == null -> item("history-reading") { LinearProgressIndicator(Modifier.fillMaxWidth()) }
                runs.isEmpty() -> item("history-none") { Text(t(R.string.task_no_runs), color = ink.muted, fontSize = 14.5.sp) }
                else -> items(runs.size, key = { "run/$it" }) { at -> RunRow(fleet, host, runs[at], task.optBoolean("notInGit")) }
            }
        }
    }
    if (page.deleting && task != null) Confirm(t(R.string.task_delete_title), t(R.string.task_delete_question, visibleText(task.text("name", 200))),
        t(R.string.task_delete_yes), { page.deleting = false }, danger = true) { page.deleting = false; page.act(fleet, "remove") }
}

/** What a task is, a fact to a line under its caption, as the window's page says them. */
@Composable
private fun Facts(host: Computer, task: JSONObject, book: TaskBook) {
    val clock = book.clock
    val on = task.optBoolean("on")
    val by = task.text("by", 200)
    val place = task.optJSONObject("place") ?: JSONObject()
    val talk = place.text("kind") == "conversation"
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(ink.card).padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (by.isNotEmpty() && !on) Fact(t(R.string.task_label_made_by), t(R.string.task_made_waiting, maker(by)), ink.warning)
        val next = task.whole("next")
        Fact(t(R.string.task_label_next), when {
            next > 0 -> t(R.string.task_next_words, moment(next, clock), fromNow(next, clock.now))
            !on -> t(R.string.task_off)
            else -> t(R.string.task_no_more)
        }, if (on) ink.text else ink.muted)
        Fact(t(R.string.task_label_when), whenWords(task, clock))
        Fact(t(R.string.task_label_says), task.text("words", 20_000).split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" "))
        Fact(t(R.string.task_label_where), placeWords(host, task, place))
        if (task.optBoolean("notInGit")) Fact("", t(R.string.task_not_in_git), ink.warning)
        if (talk) {
            val now = book.conversations["${place.text("agent", 32)} ${place.text("id", 128)}"]
            val (line, tone) = nowLine(now)
            Fact(t(R.string.task_label_runs_with), line, tone)
        } else {
            Fact(t(R.string.task_label_agent), profileWords(host, task))
            val (title, about) = mayWords(task.text("may"))
            Fact(t(R.string.task_label_unattended), "${t(title)}: ${t(about)}")
            task.text("barred", 600).takeIf { it.isNotEmpty() }?.let { Fact("", t(R.string.task_barred_tail, said(it)), ink.warning) }
            val profile = host.agentProfiles?.firstOrNull { it.id == task.text("profile").ifEmpty { "claude" } }
            ownSettings(profile?.ownHome.orEmpty(), profile?.ownProgram.orEmpty())?.let { Fact("", it, ink.warning) }
            Fact("", t(R.string.task_settings_apply), ink.muted)
        }
        task.text("check", 2000).takeIf { it.isNotBlank() }?.let { Fact(t(R.string.task_label_check), t(R.string.task_check, visibleText(it))) }
        val minutes = task.whole("limit")
        val limit = if (minutes == 0L) t(R.string.task_limit_none) else t(R.string.task_limit_after, span(minutes * 60))
        Fact(t(R.string.task_label_limits), t(R.string.task_limits, limit, t(when (task.text("overlap")) {
            "queue" -> R.string.task_overlap_queue
            "stop" -> R.string.task_overlap_stop
            else -> R.string.task_overlap_skip
        })))
        Fact(t(R.string.task_label_sleep), t(if (task.optBoolean("catchUp")) R.string.task_sleep_catch else R.string.task_sleep_note))
        if (by.isNotEmpty() && on) Fact(t(R.string.task_label_made_by), t(R.string.task_made_on, maker(by).replaceFirstChar { it.uppercase() }), ink.muted)
    }
}

@Composable
private fun Fact(caption: String, value: String, tone: Color = ink.text) {
    if (value.isEmpty()) return
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        if (caption.isNotEmpty()) Text(caption, color = ink.quiet, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
        Text(value, color = tone, fontSize = 15.sp, lineHeight = 21.sp)
    }
}

/** One run of the history: when, how it ended, how long it took and why; a press opens its conversation, also once its
 * Terminal is closed. */
@Composable
private fun RunRow(fleet: Fleet, host: Computer, run: JSONObject, notInGit: Boolean) {
    val clock = host.schedule.clock
    val end = run.text("end")
    val terminal = run.whole("terminal").toInt()
    val agent = run.text("agent", 32)
    val session = run.text("session", 128)
    val opens = terminal > 0 || session.isNotEmpty()
    val at = run.whole("began").takeIf { it > 0 } ?: run.whole("slot")
    val count = run.whole("count")
    val first = buildList {
        add(moment(at, clock))
        add(runEnd(end).takeIf { it != 0 }?.let { t(it) + if (count > 1) " ×$count" else "" } ?: end)
        val took = run.whole("ended") - run.whole("began")
        if (run.whole("ended") > 0 && run.whole("began") > 0 && end !in setOf("missed", "skipped", "paused")) add(span(took))
        runHow(run.text("how")).takeIf { it != 0 }?.let { add(t(it)) }
        if (notInGit) add(t(R.string.task_in_folder))
    }.joinToString(" · ")
    var why = run.text("why", 1000).takeIf { it.isNotEmpty() }?.let { runWhy(it) } ?: if (opens) t(R.string.task_press_open) else ""
    if (end == "running" && run.optBoolean("waits")) why = t(R.string.task_words_wait)
    run.text("met", 200).takeIf { it.isNotEmpty() }?.let { met -> why = if (why.isEmpty()) t(R.string.task_ran_with_alone, met) else t(R.string.task_ran_with, met, why) }
    var refused by remember(run.text("run", 64)) { mutableStateOf<String?>(null) }
    val known = AgentProgram.entries.any { it.chatName == agent }
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable(enabled = opens, role = Role.Button) {
        when {
            terminal > 0 && host.sessions[terminal]?.closing == false -> fleet.show(host, terminal)
            session.isNotEmpty() && known -> host.conversations.press(fleet, Conversation(agent, session, "", "", 0, chat = true)) { note ->
                refused = when (note) { is ResumeNote.Said -> note.words; is ResumeNote.Own -> host.app.getString(note.words) }
            }
            terminal > 0 -> fleet.show(host, terminal)
        }
    }.padding(vertical = 6.dp).testTag("run-${run.text("run", 64)}"), verticalAlignment = Alignment.Top) {
        Box(Modifier.padding(top = 5.dp).size(20.dp), contentAlignment = Alignment.Center) { RunDot(end) }
        Spacer(Modifier.width(8.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(first, color = ink.text, fontSize = 14.5.sp, lineHeight = 19.sp)
            if (why.isNotEmpty()) Text(why, color = ink.muted, fontSize = 13.5.sp, lineHeight = 18.sp)
            refused?.let { Text(it, color = ink.warning, fontSize = 13.5.sp, lineHeight = 18.sp) }
        }
    }
}

/** Why a run ended as it did, in the phone's language. One its agent's plan stopped names the limit and the plan's line,
 * each said on its own: "Its agent reached its 5-hour limit, which is no failure: Goes on at 14:00." */
@Composable
private fun runWhy(why: String): String {
    val plan = PLAN_REACHED.matchEntire(why) ?: return saidSentences(why)
    return t(R.string.task_plan_reached, said(plan.groupValues[1]), said(plan.groupValues[2]))
}

private val PLAN_REACHED = Regex("Its agent reached its (.+?), which is no failure: (.+)\\.")

/** What a conversation a task goes on in has now, as the window's page says it, and its colour. */
@Composable
internal fun nowLine(now: JSONObject?): Pair<String, Color> {
    val runs = t(R.string.task_runs_with)
    return when {
        now == null -> runs to ink.muted
        now.length() == 0 -> t(R.string.task_runs_with_unread, runs) to ink.muted
        now.opt("open") != true -> t(R.string.task_runs_with_closed, runs) to ink.muted
        now.optBoolean("follows") -> t(R.string.task_runs_with_follows, runs) to ink.warning
        now.text("access") == "full" -> t(R.string.task_runs_with_full, runs,
            now.text("mode", 100).takeIf { it.isNotEmpty() }?.let(::visibleText) ?: t(R.string.task_full_access)) to ink.warning
        else -> listOf(now.text("mode", 100), now.text("model", 100)).filter { it.isNotEmpty() }.map(::visibleText)
            .let { has -> if (has.isEmpty()) runs to ink.muted else t(R.string.task_runs_with_now, runs, has.joinToString(", ")) to ink.text }
    }
}

/** Where a task's runs work, in words. */
@Composable
private fun placeWords(host: Computer, task: JSONObject, place: JSONObject): String {
    if (place.text("kind") == "conversation") {
        val title = place.text("title", 200).ifEmpty { t(R.string.task_a_conversation) }
        val agent = AgentProgram.entries.firstOrNull { it.chatName == place.text("agent") }?.label ?: t(R.string.task_its_agent)
        return t(R.string.task_place_conversation, visibleText(title), agent)
    }
    val folder = place.text("folder", 4096)
    val name = host.projects.listing.workspaces.firstOrNull { it.root == folder && it.folder == it.root }?.project?.takeIf { it.isNotEmpty() }
        ?: folder.trimEnd('/').substringAfterLast('/')
    val branch = place.text("branch", 300)
    return visibleText(when {
        task.optBoolean("notInGit") -> t(R.string.task_place_folder, name)
        branch.isNotEmpty() -> t(R.string.task_place_branch, name, branch)
        else -> t(R.string.task_place_new, name)
    })
}

/** The profile a task's workspace starts its agent with, and its model and effort. */
@Composable
private fun profileWords(host: Computer, task: JSONObject): String {
    val id = task.text("profile", 256).ifEmpty { "claude" }
    val title = host.agentProfiles?.firstOrNull { it.id == id }?.title ?: AgentProgram.named(id.substringBefore('@'))?.label ?: id
    return visibleText(listOf(title, task.text("model", 100), task.text("effort", 40).takeIf { it.isNotEmpty() }?.let(::effortName).orEmpty())
        .filter { it.isNotEmpty() }.joinToString(" · "))
}

internal fun mayWords(may: String) = when (may) {
    "plan" -> R.string.task_may_plan to R.string.task_may_plan_about
    "edits" -> R.string.task_may_edits to R.string.task_may_edits_about
    "auto" -> R.string.task_may_auto to R.string.task_may_auto_about
    "full" -> R.string.task_may_full to R.string.task_may_full_about
    else -> R.string.task_may_ask to R.string.task_may_ask_about
}

/** What a profile with a home or a program of its own leaves to them, in the caution colour; none for one without. */
@Composable
internal fun ownSettings(home: String, program: String): String? = when {
    home.isNotBlank() && program.isNotBlank() -> t(R.string.task_own_both, visibleText(home), visibleText(program))
    home.isNotBlank() -> t(R.string.task_own_home, visibleText(home))
    program.isNotBlank() -> t(R.string.task_own_program, visibleText(program))
    else -> null
}

/** How often a task runs, in words, from the parts its computer tells (`shape`) on that computer's clock. */
@Composable
internal fun whenWords(task: JSONObject, clock: TaskClock): String {
    val shape = task.optJSONObject("shape") ?: return ""
    val at = shape.text("at", 5)
    return when (shape.text("kind")) {
        "once" -> task.whole("next").takeIf { it > 0 }?.let { t(R.string.task_when_once, moment(it, clock)) }
            ?: t(R.string.task_when_once, "${shape.text("date", 10)} $at")
        "every" -> when (val minutes = everyMinutes(shape.text("every", 8)) ?: 0) {
            0L -> ""
            1L -> t(R.string.task_every_minute)
            60L -> t(R.string.task_every_hour)
            else -> when {
                minutes % 1440 == 0L && minutes > 1440 -> (minutes / 1440).toInt().let { pluralStringResource(R.plurals.task_every_days, it, it) }
                minutes % 60 == 0L -> (minutes / 60).toInt().let { pluralStringResource(R.plurals.task_every_hours, it, it) }
                else -> minutes.toInt().let { pluralStringResource(R.plurals.task_every_minutes, it, it) }
            }
        }
        "daily" -> t(R.string.task_every_day_at, at)
        "weekdays" -> t(R.string.task_weekdays_at, at)
        "weekly" -> when (val mask = shape.whole("days").toInt() and 0x7f) {
            0x7f -> t(R.string.task_every_day_at, at)
            0x3e -> t(R.string.task_weekdays_at, at)
            0x41 -> t(R.string.task_weekends_at, at)
            else -> {
                val names = stringArrayResource(R.array.task_days)
                val chosen = weekDays(mask).map { names.getOrElse((it + 6) % 7) { "" } }
                val joined = if (chosen.size <= 1) chosen.joinToString("") else t(R.string.task_and, chosen.dropLast(1).joinToString(", "), chosen.last())
                t(R.string.task_days_at, joined, at)
            }
        }
        "monthly" -> {
            val day = shape.whole("day").toInt().coerceIn(1, 31)
            t(if (day >= 29) R.string.task_monthly_last else R.string.task_monthly, ordinal(day), at)
        }
        "cron" -> t(R.string.task_cron, visibleText(shape.text("cron", 200)))
        else -> visibleText(task.text("whenWords", 300))
    }
}

/** "1st", "2nd" in English; "1." in Turkish. */
@Composable
private fun ordinal(n: Int): String {
    if (LocalConfiguration.current.locales[0].language == "tr") return "$n."
    val suffix = when {
        n % 100 in 11..13 -> "th"
        n % 10 == 1 -> "st"
        n % 10 == 2 -> "nd"
        n % 10 == 3 -> "rd"
        else -> "th"
    }
    return "$n$suffix"
}

/** When a time is on its computer's clock, read from its now: "Today at 14:30", "Tomorrow at 09:00", "On Monday at 09:00",
 * "On Monday 3 January at 09:00", the year where it is another. */
@Composable
internal fun moment(at: Long, clock: TaskClock): String {
    val locale = LocalConfiguration.current.locales[0]
    val then = clock.wall(at)
    val time = "%02d:%02d".format(then.hour, then.minute)
    return when (val days = clock.days(at)) {
        0L -> t(R.string.task_today_at, time)
        1L -> t(R.string.task_tomorrow_at, time)
        -1L -> t(R.string.task_yesterday_at, time)
        else -> {
            val pattern = when {
                days in 2..6 -> t(R.string.task_pattern_day)
                then.year == clock.wall(clock.now).year -> t(R.string.task_pattern_date)
                else -> t(R.string.task_pattern_year)
            }
            val day = try { then.format(DateTimeFormatter.ofPattern(pattern, locale)) } catch (_: IllegalArgumentException) { then.toLocalDate().toString() }
            t(R.string.task_on_at, day, time)
        }
    }
}

/** A moment as a row's narrow line says it: "Today 09:00", "Mon 09:00", "3 Jan 09:00", "3 Jan 2027". */
@Composable
internal fun shortMoment(at: Long, clock: TaskClock): String {
    val locale = LocalConfiguration.current.locales[0]
    val then = clock.wall(at)
    val time = "%02d:%02d".format(then.hour, then.minute)
    fun format(pattern: String) = try { then.format(DateTimeFormatter.ofPattern(pattern, locale)) } catch (_: IllegalArgumentException) { then.toLocalDate().toString() }
    return when (val days = clock.days(at)) {
        0L -> t(R.string.task_short_today, time)
        1L -> t(R.string.task_short_tomorrow, time)
        else -> when {
            days in 2..6 -> format("EEE") + " " + time
            then.year == clock.wall(clock.now).year -> format(t(R.string.task_pattern_short)) + " " + time
            else -> format(t(R.string.task_pattern_short_year))
        }
    }
}

/** How long from now, or how long ago: "in 12 minutes", "3 hours ago". */
@Composable
internal fun fromNow(at: Long, now: Long): String {
    val span = kotlin.math.abs(at - now)
    val ahead = at >= now
    if (span < 60) return t(if (ahead) R.string.task_in_a_moment else R.string.task_just_now)
    val (plural, n) = when {
        span < 3600 -> (if (ahead) R.plurals.task_in_minutes else R.plurals.task_minutes_ago) to span / 60
        span < 86_400 -> (if (ahead) R.plurals.task_in_hours else R.plurals.task_hours_ago) to span / 3600
        else -> (if (ahead) R.plurals.task_in_days else R.plurals.task_days_ago) to span / 86_400
    }
    val count = n.coerceAtMost(99_999).toInt()
    return pluralStringResource(plural, count, count)
}

/** How long a run took or a limit lasts: "40 seconds", "3 minutes", "1 hour 5 minutes". */
@Composable
internal fun span(seconds: Long): String {
    val s = seconds.coerceIn(0, 99_999L * 3600).toInt()
    if (s < 60) return pluralStringResource(R.plurals.task_seconds, s, s)
    if (s < 3600) return pluralStringResource(R.plurals.task_minutes, s / 60, s / 60)
    val hours = pluralStringResource(R.plurals.task_hours, s / 3600, s / 3600)
    val minutes = s % 3600 / 60
    return if (minutes == 0) hours else hours + " " + pluralStringResource(R.plurals.task_minutes, minutes, minutes)
}

