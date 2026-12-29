package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.ChatRepository
import com.bgnresearch.moonship.bridge.ChatTask
import com.bgnresearch.moonship.bridge.repositories
import com.bgnresearch.moonship.bridge.task
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.tagged
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONObject

// What About has besides: the scheduled tasks that write into the chat, and what it changed in each of its repositories (0.54).

/** What is asked of these from here, and what the computer said of it. */
@Stable
internal class ChatOnward(private val room: ChatRoom) {
    /** Those tasks that something was asked of: the chat's state says what came of it. */
    var asked by mutableStateOf(emptySet<String>())
        private set
    /** Why the last thing that was asked of one was not done, by the task. */
    var refused by mutableStateOf<Pair<String, String>?>(null)
        private set
    /** What the whole conversation changed; none before that was told. */
    var repositories by mutableStateOf<List<ChatRepository>>(emptyList())
        private set
    private var reads = false

    fun act(task: ChatTask, act: String) {
        if (task.id in asked) return
        refused = null
        if (!room.there) return run { refused = task.id to room.app(R.string.chat_not_yet) }
        asked = asked + task.id
        room.host.scope.launch {
            try { room.line.task(task.id, act) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (no: ChatRefusal) { refused = task.id to no.words }
            catch (_: Exception) { refused = task.id to room.app(R.string.chat_not_sent) }
            finally { asked = asked - task.id }
        }
    }

    /** Asked for each time somebody looks. */
    fun look() {
        if (reads || "repositories" !in room.state?.can.orEmpty()) return
        reads = true
        room.host.scope.launch {
            try { repositories = room.line.repositories() }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (_: Exception) {}
            finally { reads = false }
        }
    }

    /** Another conversation goes on there. */
    fun forget() {
        repositories = emptyList()
        refused = null
    }
}

/** A scheduled task that writes here: how it stands, and what can be done with it. A press opens it. */
@Composable
internal fun ChatTaskRow(fleet: Fleet, room: ChatRoom, task: ChatTask) {
    val name = visibleText(task.name)
    val onward = room.onward
    var open by remember(task.id) { mutableStateOf(false) }
    var removes by remember(task.id) { mutableStateOf(false) }
    val clock = TaskClock(clockOf(room.host, 30_000) / 1_000, TaskClock.phone().zone)
    RuledRow(Modifier.clickable(role = Role.Button) { fleet.open(TaskPage(room.host, task.id)) }.tagged("about-task-${task.id}"), sign = {
        Glyph(G.Clock3, tint = ink.muted, size = 18.dp.grown())
    }) {
        Column(Modifier.weight(1f)) {
            NameText(name, style = Type.body)
            Text(taskSays(task, clock), color = ink.muted, style = Type.second, maxLines = 3, overflow = TextOverflow.Ellipsis)
            val why = task.last?.takeIf { it.end in setOf("failed", "missed", "paused") }?.why.orEmpty()
            if (why.isNotEmpty()) Text(saidSentences(visibleText(why)), color = ink.warning, style = Type.second, maxLines = 4, overflow = TextOverflow.Ellipsis)
            onward.refused?.takeIf { it.first == task.id }?.let { NameText(saidSentences(it.second), Modifier.tagged("about-task-refused"), color = ink.danger, style = Type.second) }
        }
        if (task.id in onward.asked) Box(Modifier.offset(x = 8.dp).size(Measure.target), contentAlignment = Alignment.Center) { TurningRing(size = 18.dp.grown(), tint = ink.muted) }
        else if ("task" in room.state?.can.orEmpty()) Box(Modifier.offset(x = 8.dp)) {
            Tool(G.Ellipsis, t(R.string.task_more_about, name), Modifier.tagged("about-task-more-${task.id}"), color = ink.muted) { open = true }
            MenuPopup(open, { open = false }) {
                group {
                    item(t(R.string.task_run_now), G.Play, "chat-task-run", enabled = !task.runs && room.there) { onward.act(task, "run") }
                    if (task.paused) item(t(R.string.task_goes_on), G.CirclePlay, "chat-task-resume", enabled = room.there) { onward.act(task, "resume") }
                    else item(t(R.string.task_pause), G.CirclePause, "chat-task-pause", enabled = room.there) { onward.act(task, "pause") }
                    item(t(R.string.task_remove), G.Trash, "chat-task-remove", enabled = room.there, danger = true) { removes = true }
                }
            }
        }
    }
    if (removes) AskBeside(t(R.string.task_remove_ask, name), listOf(Answer(t(R.string.task_remove_yes), "chat-task-removes") { onward.act(task, "remove") }), { removes = false },
        "chat-task-ask", listOf(t(R.string.task_remove_about)))
}

/** What stands under its name: how it is now, else when it runs, and when next. */
@Composable
internal fun taskSays(task: ChatTask, clock: TaskClock): String {
    val told = taskTold()
    val whenever = said(visibleText(task.whenever))
    if (task.runs) return t(R.string.task_runs_now)
    val next = task.next?.let { t(R.string.task_next_at, told.moment(it / 1_000, clock).replaceFirstChar { first -> first.lowercase() }) }
    val last = task.last?.takeIf { it.end in setOf("failed", "missed", "stopped", "asking") }?.let { told.end(JSONObject().put("end", it.end)) }
    return (if (task.paused) listOf(t(R.string.task_paused), whenever) else listOfNotNull(whenever, next, last)).filter(String::isNotEmpty).joinToString(" · ")
}

/** What the whole conversation changed in one repository: it opens Changes at that. Its pull request is beside it. */
@Composable
internal fun ChatRepositoryRow(fleet: Fleet, session: Session, room: ChatRoom, one: ChatRepository) {
    val context = LocalContext.current
    val branch = one.branch?.let { visibleText(it) }
    val counts = listOfNotNull(one.files?.let { if (it == 0) t(R.string.repository_unchanged) else pluralStringResource(R.plurals.about_files, it, it) })
    fun opens() {
        val id = session.repositories.firstOrNull { it.folder == one.folder }?.id
        room.host.ships.repositories(session)?.let { all -> if (id != null && (all.chosen != id || !all.isOpen(id))) all.press(id) }
        if (session.raw || !session.active || !fleet.beside("changes")) fleet.open(ChangesPage(session))
    }
    RuledRow(Modifier.clickable(role = Role.Button) { opens() }
        .tagged("about-repository-${one.name}"), sign = { Glyph(G.GitBranch, tint = ink.muted, size = 18.dp.grown()) }) {
        Column(Modifier.weight(1f)) {
            NameText(visibleText(one.name), style = Type.body)
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                val figures = Type.second.merge(FIGURES)
                Text((listOfNotNull(branch) + counts).joinToString(" · "), Modifier.weight(1f, fill = false), color = ink.muted, style = figures, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                one.added?.takeIf { it > 0 }?.let { Text("+$it", color = ink.good, style = figures, maxLines = 1, softWrap = false) }
                one.removed?.takeIf { it > 0 }?.let { Text("−$it", color = ink.danger, style = figures, maxLines = 1, softWrap = false) }
            }
        }
        one.pull?.let { pull ->
            val called = t(R.string.repository_pull, "${pull.number}")
            Row(Modifier.offset(x = 8.dp).heightIn(min = Measure.target).clickable(role = Role.Button) { context.openOut(pull.url) }.semantics { contentDescription = called }
                .tagged("about-repository-pull-${pull.number}").padding(horizontal = 8.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                val tone = if (pull.state.isEmpty()) ink.muted else pullTone(pull.state)
                Glyph(if (pull.state == "merged") G.GitMerge else G.GitPullRequest, tint = tone, size = 16.dp.grown())
                Text("#${pull.number}", color = tone, style = Type.second.merge(FIGURES), maxLines = 1, softWrap = false)
            }
        }
    }
}
