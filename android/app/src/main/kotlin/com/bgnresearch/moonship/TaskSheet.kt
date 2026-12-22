package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.Conversation
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject

/** The form a scheduled task is made or changed in from the phone (0.30), as the window's form (`tasks_page.rs`) in a sheet
 * as tall as what it holds. It lives with the app's panels, so that what is half written outlasts a turn of the phone, a fold
 * of the Duo, a call and the app going away for a while. A new task left with words in it is kept aside for New Task to bring
 * back, as the window does; Cancel lets it go. */
internal class TaskForm(private val fleet: Fleet, host: Computer, task: JSONObject? = null) : TaskPanel(), Overlay {
    var host by mutableStateOf(host)
        private set
    /** The task it changes; none for a new one. */
    val id: String? = task?.text("id", 64)?.takeIf { it.isNotEmpty() }
    override val subject get() = id?.let { listOf("task-form", host, it) }
    /** A task that is changed here and was left with that keeps it for the next time it is edited; a new one has [Fleet.taskDraft]. */
    override val unsent get() = id != null && !done && seen?.let { current().changedSince(it) } == true
    /** What the computer said of the task as the form shows it, sent with each change. */
    private var stamp = task?.text("edited", 64).orEmpty()
    /** The task as the form was opened on it, or taken anew after a change elsewhere. */
    var seen by mutableStateOf(task?.let { TaskFields.of(it, host.today()) })
        private set
    var fields by mutableStateOf(seen ?: TaskFields(profile = defaultProfile(host), project = firstProject(host)))
        private set
    val name = TextFieldState(fields.name)
    val words = TextFieldState(fields.words)
    /** How many files the task has: they go with its words as they are. */
    var files by mutableIntStateOf((task?.opt("filePaths") as? JSONArray)?.length() ?: 0)
        private set
    /** Why the last save did not go, in the computer's words. */
    var refused by mutableStateOf<String?>(null)
    /** It was left with words in it, and New Task brought it back. */
    var back by mutableStateOf(false)
    /** The profiles are open over the form. */
    var picking by mutableStateOf(false)
    var preview by mutableStateOf<TaskPreview?>(null)
    /** The conversation a repeated message's chat holds, by its agent and Terminal, until its computer tells which it is. */
    var held: Pair<String, Int>? = null
    /** Made, or let go with Cancel: nothing of it is kept aside. */
    private var done = false

    /** What the form says now, with the words being typed. */
    fun current() = fields.copy(name = name.text.toString(), words = words.text.toString())

    fun change(next: TaskFields.() -> TaskFields) {
        fields = fields.next()
    }

    /** The form shows [next], the words too. */
    fun put(next: TaskFields) {
        fields = next
        if (name.text.toString() != next.name) name.setTextAndPlaceCursorAtEnd(next.name)
        if (words.text.toString() != next.words) words.setTextAndPlaceCursorAtEnd(next.words)
    }

    /** It can be sent: whole, and for a task that is there, changed. */
    val ready: Boolean get() {
        val typed = current()
        return !busy && typed.complete && seen.let { it == null || typed.changedSince(it) }
    }

    /** The profiles a task can start: those whose agent can be a chat there, a hidden one only where it is chosen. */
    fun profiles(): List<AgentProfile> =
        host.agentProfiles.orEmpty().filter { host.canChat(it.program) && (!it.hidden || it.id == fields.profile) }

    /** Another profile starts at its own model and effort, as in the window. */
    fun choose(profile: AgentProfile) {
        if (profile.id != fields.profile) change { copy(profile = profile.id, model = "", effort = "") }
    }

    /** A new task on another computer: its first project, no conversation, and its own profile where this one is not there. */
    fun move(to: Computer) {
        if (id != null || to === host) return
        host = to
        val there = to.agentProfiles
        change {
            copy(project = firstProject(to), agent = "", conversation = "", title = "", model = "", effort = "",
                profile = profile.takeIf { mine -> there == null || there.any { it.id == mine } } ?: defaultProfile(to))
        }
        preview = null
        refused = null
    }

    /** The conversation a repeated message's chat holds, once its computer listed it, where it can take a task's messages. */
    fun found(rows: List<Conversation>?) {
        val (agent, terminal) = held ?: return
        val row = rows?.firstOrNull { it.terminal == terminal && it.agent == agent } ?: return
        held = null
        if (row.chat) change { copy(talk = true, agent = row.agent, conversation = row.id, title = row.title) }
    }

    /** Sends the form: `tasks add` with all of it, or `tasks edit` with what changed. The computer's refusal stays over the
     * button with what was typed; a task changed elsewhere meanwhile is taken anew under what the person changed. */
    fun save() {
        val typed = current()
        if (!typed.complete) return
        val before = seen
        val editing = id
        val args = if (editing != null && before != null) typed.edit(editing, stamp, before) else typed.add()
        refused = null
        run({ refused = host.wordsOf(it) }) {
            val task = try {
                host.schedule.save(args)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                val why = host.wordsOf(error)
                refused = why
                if (why == CHANGED_ELSEWHERE && editing != null) retake(editing)
                return@run
            }
            done = true
            val here = fleet.close(this@TaskForm)
            if (!here) return@run
            if (editing == null) task?.text("id", 64)?.takeIf { it.isNotEmpty() }?.let { fleet.open(TaskPage(host, it)) }
            else (fleet.panel as? TaskPage)?.takeIf { it.id == editing }?.words = host.app.getString(R.string.task_saved)
        }
    }

    /** The task as it is now, with what the person changed laid over it. */
    private suspend fun retake(id: String) {
        val fresh = try {
            host.schedule.show(id)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            null
        } ?: return
        val before = seen ?: return
        val now = TaskFields.of(fresh, host.today())
        val mine = current().over(before, now)
        seen = now
        stamp = fresh.text("edited", 64)
        files = (fresh.opt("filePaths") as? JSONArray)?.length() ?: files
        put(mine)
    }

    /** Cancel: what was written goes. */
    fun cancel() {
        done = true
        fleet.close(this)
    }

    override fun close() {
        // Left any other way with words in it: kept aside, not lost.
        if (id == null && !done) {
            val typed = current()
            if (typed.name.isNotBlank() || typed.words.isNotBlank()) fleet.taskDraft = host.id to typed
        }
        super.close()
    }

    companion object {
        const val CHANGED_ELSEWHERE = "Changed elsewhere: the form shows the task as it is now."
    }
}

/** What the computer read of a schedule: its next runs as it words them, or why it cannot be read. */
internal class TaskPreview(val line: String, val next: List<String> = emptyList(), val wrong: String? = null, val reading: Boolean = false)

/** Today on a computer's clock, as its tasks' answer told its distance from UTC. */
internal fun Computer.today(): String = schedule.clock.wall(System.currentTimeMillis() / 1000).toLocalDate().toString()

/** The day a time comes next on a computer's clock: today while it is still ahead, else tomorrow. */
private fun Computer.nextDayAt(at: String): String {
    val now = schedule.clock.wall(System.currentTimeMillis() / 1000)
    val time = try { java.time.LocalTime.parse(at) } catch (_: Exception) { null }
    return (if (time != null && !time.isAfter(now.toLocalTime())) now.toLocalDate().plusDays(1) else now.toLocalDate()).toString()
}

/** The first project a computer lists, as the window's form takes one. */
private fun firstProject(host: Computer) = projectsOf(host).firstOrNull()?.root.orEmpty()

private fun projectsOf(host: Computer) = host.projects.listing.workspaces.filter { it.id.isNotEmpty() && it.folder == it.root }.distinctBy { it.root }

/** The window's first choice, Claude Code as it is, where it can be a chat there; else the first that can. */
private fun defaultProfile(host: Computer): String {
    val all = host.agentProfiles ?: return "claude"
    val chats = all.filter { host.canChat(it.program) && !it.hidden }
    return chats.firstOrNull { it.id == "claude" }?.id ?: chats.firstOrNull()?.id ?: "claude"
}

/** New Task: what was written for one before and left comes back first, on its computer where that is still here. */
internal fun Fleet.newTask(host: Computer) {
    val kept = taskDraft?.let { (id, fields) -> saved.firstOrNull { it.id == id }?.let { it to fields } }
    val form = TaskForm(this, kept?.first ?: host)
    if (kept != null) {
        taskDraft = null
        form.put(kept.second)
        form.back = true
    }
    open(form)
}

/** "Repeat This…" of a message the person said in a chat: the form with its words, the profile of the chat's Terminal, and
 * the conversation that Terminal holds once its computer tells which one that is. */
internal fun Fleet.repeatAsTask(room: ChatRoom, words: String) {
    val host = room.host
    val form = TaskForm(this, host)
    val profile = host.profileOf(room)?.takeIf { host.canChat(it.program) }
    form.put(form.fields.copy(words = words, profile = profile?.id ?: form.fields.profile, talk = true))
    form.held = room.hello?.agent?.let { it to room.terminal }
    open(form)
}

/** A message can be repeated as a task: words of the person's own, to an agent whose chats a task can add messages to. */
internal fun ChatRoom.repeats(item: ChatItem) =
    item.text.isNotBlank() && hello?.agent?.let { it in host.projects.listing.chatAgents } == true

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TaskSheet(fleet: Fleet, form: TaskForm) {
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val crowded = crowdedWhileWriting()
    ModalBottomSheet(onDismissRequest = { if (fleet.panel === form) fleet.back() }, sheetState = sheet, containerColor = ink.sheet,
        contentColor = ink.text, sheetMaxWidth = 640.dp, modifier = Modifier.sheetEdge().testTag("task-form"),
        dragHandle = if (crowded) null else ({ BottomSheetDefaults.DragHandle() })) {
        Column(Modifier.fillMaxWidth().imePadding()) {
            // 0.31: Cancel, the form's name and Save in one line over it, always in sight.
            TaskFormHead(form)
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(start = 18.dp, end = 18.dp, top = if (crowded) 4.dp else 0.dp, bottom = 18.dp)) {
                TaskFormBody(fleet, form)
            }
        }
    }
    if (form.picking) TaskAgents(form)
}

/** The same form as a column beside the work on a wide screen: its head, then what it asks, scrolling. */
@Composable
internal fun TaskColumn(fleet: Fleet, form: TaskForm) {
    Column(Modifier.fillMaxSize().imePadding().testTag("task-form")) {
        TaskFormHead(form)
        Column(Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState()).padding(start = 14.dp, end = 14.dp, bottom = 18.dp)) {
            TaskFormBody(fleet, form)
        }
    }
    if (form.picking) TaskAgents(form)
}

@Composable
private fun TaskFormBody(fleet: Fleet, form: TaskForm) {
    val host = form.host
    val book = host.schedule
    val f = form.fields
    val editing = form.id != null
    LaunchedEffect(form, host) {
        book.read()
        host.conversations.read(quiet = true)
        if (host.agentProfiles != null) host.readPlans()
    }
    val rows = host.conversations.rows
    LaunchedEffect(form, rows) { form.found(rows) }
    val profile = host.agentProfiles?.firstOrNull { it.id == f.profile.ifEmpty { "claude" } }
    LaunchedEffect(host, profile?.program) { profile?.program?.let { host.readModels(it) } }
    if (form.back) Line(t(R.string.task_back), ink.quiet)
    book.warning?.let { Line(saidSentences(it), ink.warning) }
    // A computer of before 0.29 keeps no tasks; one away cannot be asked.
    val older = book.older || host.interactive && host.sidebar.list == null
    if (!host.interactive || older) {
        Line(if (older) t(R.string.task_update) else t(R.string.start_offline, visibleText(host.profile.name)), ink.warning, Modifier.testTag("task-form-away"))
        return
    }
    // The computer's refusal where it is seen, under Save.
    form.refused?.let { Line(saidSentences(it), ink.danger, Modifier.padding(bottom = 6.dp).testTag("task-form-refused")) }

    // 0.31, in the drawn order: Name; When with its next runs; What to say; Where and who; the rest under More options.
    Label(t(R.string.name))
    FormGroup { WordsField(form.name, t(R.string.task_name_hint), "task-name", single = true) }
    About(t(R.string.task_name_about))

    WhenGroup(form, host)

    Label(t(R.string.task_words))
    FormGroup { WordsField(form.words, t(R.string.task_words), "task-words", single = false) }
    About(t(R.string.task_words_about))
    if (form.files > 0) About(pluralStringResource(R.plurals.task_files, form.files, form.files), Modifier.testTag("task-files"))

    Label(t(R.string.task_where_who))
    val computers = fleet.saved.filter { it.schedule.able || it === host }
    if (!editing && computers.size > 1) {
        FormGroup {
            ChoiceRow(t(R.string.task_computer), visibleText(host.profile.name), computers.map { MenuChoice(it.id, visibleText(it.profile.name)) },
                host.id, "task-computer") { id -> computers.firstOrNull { it.id == id }?.let(form::move) }
        }
        About(t(R.string.task_computer_about))
        Spacer(Modifier.height(8.dp))
    }
    WhereGroup(form, host, book)
    if (!f.talk) {
        Spacer(Modifier.height(8.dp))
        AgentGroup(form, host, profile)
    }

    var more by remember(form) { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().padding(top = 14.dp).heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button) { more = !more }
        .testTag("task-more").padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Glyph(if (more) G.ChevronDown else G.ChevronRight, tint = ink.muted, size = 16.dp)
        Text(t(R.string.task_more_options), Modifier.weight(1f), color = ink.text, fontSize = 15.sp, lineHeight = 20.sp)
    }
    if (!more) return
    if (!f.talk) MayGroup(form, profile)

    Label(t(R.string.task_check_succeeds))
    FormGroup { FieldLine(f.check, t(R.string.task_check_hint), "task-check") { typed -> form.change { copy(check = typed) } } }
    About(t(R.string.task_check_about))

    Label(t(R.string.task_limit))
    FormGroup {
        val limits = (TaskFields.LIMITS + f.limit).distinct().sorted()
        ChoiceRow(t(R.string.task_limit), limitWords(f.limit), limits.map { MenuChoice(it.toString(), limitWords(it)) }, f.limit.toString(),
            "task-limit") { minutes -> minutes.toIntOrNull()?.let { form.change { copy(limit = it) } } }
    }
    About(t(R.string.task_limit_about))

    Label(t(R.string.task_overlap))
    FormGroup {
        TaskFields.OVERLAPS.forEachIndexed { n, overlap ->
            if (n > 0) Hair()
            val (title, about) = overlapWords(overlap)
            ChoiceLine(t(title), t(about), f.overlap == overlap, "task-overlap-$overlap") { form.change { copy(overlap = overlap) } }
        }
    }
    Spacer(Modifier.height(16.dp))
    FormGroup(inset = false) {
        Toggle(t(R.string.task_catch_up), f.catchUp, Modifier.testTag("task-catch-up"), subtitle = t(R.string.task_catch_up_about)) { on ->
            form.change { copy(catchUp = on) }
        }
    }
}

/** Cancel, the form's name, and Save (Make Task for a new one) at the right, always in sight. */
@Composable
private fun TaskFormHead(form: TaskForm) {
    val editing = form.id != null
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        TextButton(form::cancel, Modifier.testTag("task-cancel")) { Text(t(R.string.cancel), color = ink.tint) }
        Text(t(if (editing) R.string.task_edit_title else R.string.task_new), Modifier.weight(1f).semantics { heading() }, color = ink.text,
            fontSize = 17.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
        val label = when {
            editing && form.busy -> t(R.string.task_saving)
            editing -> t(R.string.save)
            form.busy -> t(R.string.task_making)
            else -> t(R.string.task_make_short)
        }
        TextButton({ form.save() }, Modifier.testTag("task-save"), enabled = form.ready) {
            Text(label, color = if (form.ready) ink.tint else ink.quiet, fontWeight = FontWeight.SemiBold)
        }
    }
}

/** Where each run works: a new workspace of a project from a branch, its folder itself where that is not in Git, or one
 * conversation that each run adds a message to. */
@Composable
private fun WhereGroup(form: TaskForm, host: Computer, book: TaskBook) {
    val f = form.fields
    val projects = projectsOf(host)
    val chosen = projects.firstOrNull { it.root == f.project }
    val plain = !f.talk && chosen != null && !chosen.git
    FormGroup {
        val workspace = t(if (plain) R.string.task_where_folder else R.string.task_where_new)
        val talk = t(R.string.task_where_talk)
        ChoiceRow(t(R.string.task_label_where), if (f.talk) talk else workspace, listOf(MenuChoice("new", workspace), MenuChoice("talk", talk)),
            if (f.talk) "talk" else "new", "task-where") { way -> form.change { copy(talk = way == "talk") } }
        Hair()
        if (!f.talk) {
            val name = chosen?.project?.let(::visibleText)
                ?: if (f.project.isEmpty()) t(R.string.task_choose_project) else visibleText(f.project.trimEnd('/').substringAfterLast('/'))
            ChoiceRow(t(R.string.task_project), name, projects.map { MenuChoice(it.root, visibleText(it.project)) }, f.project, "task-project") { root ->
                form.change { copy(project = root) }
            }
            // A folder not in Git has no branches, and no copy of its own.
            if (!plain) {
                Hair()
                FieldRow(t(R.string.task_branch), f.branch, t(R.string.task_branch_hint), "task-branch") { typed -> form.change { copy(branch = typed) } }
            }
        } else {
            val all = host.conversations.rows?.filter { it.chat }?.take(40)
            val agentName = AgentProgram.entries.firstOrNull { it.chatName == f.agent }?.label.orEmpty()
            val value = if (f.conversation.isEmpty()) t(R.string.task_choose_conversation)
                else listOf(visibleText(f.title.ifEmpty { all?.firstOrNull { it.id == f.conversation }?.title.orEmpty() }).ifEmpty { t(R.string.task_untitled) }, agentName)
                    .filter { it.isNotEmpty() }.joinToString(" · ")
            val untitled = t(R.string.task_untitled)
            ChoiceRow(t(R.string.task_conversation), value,
                all.orEmpty().map { MenuChoice(it.agent + " " + it.id, visibleText(it.title).ifEmpty { untitled } + " · " + it.program.label) },
                f.agent + " " + f.conversation, "task-conversation") { key ->
                all?.firstOrNull { it.agent + " " + it.id == key }?.let { row -> form.change { copy(agent = row.agent, conversation = row.id, title = row.title) } }
            }
        }
    }
    when {
        !f.talk && projects.isEmpty() -> Line(t(R.string.task_open_folder), ink.warning)
        plain -> Line(t(R.string.task_not_in_git), ink.warning)
        f.talk && host.conversations.rows == null -> Line(t(R.string.task_reading), ink.quiet)
        f.talk && host.conversations.rows.orEmpty().none { it.chat } -> Line(t(R.string.task_no_conversations), ink.muted)
        f.talk && f.conversation.isNotEmpty() -> {
            // Its mode, model and effort are the conversation's own, as it has them when the time comes.
            LaunchedEffect(f.agent, f.conversation) { book.conversation(f.agent, f.conversation) }
            val (line, tone) = nowLine(book.conversations["${f.agent} ${f.conversation}"])
            Line(line, tone, Modifier.testTag("task-runs-with"))
        }
    }
    About(t(R.string.task_where_about))
}

/** The profile that starts as a chat, with its model and effort as the start sheet chooses them. */
@Composable
private fun AgentGroup(form: TaskForm, host: Computer, profile: AgentProfile?) {
    val f = form.fields
    FormGroup {
        val title = profile?.title ?: AgentProgram.named(f.profile.substringBefore('@'))?.label ?: f.profile
        PickRow(t(R.string.task_label_agent), visibleText(title), "task-agent", host.agentProfiles != null) { form.picking = true }
    }
    About(t(R.string.task_agent_about))
    if (profile != null) {
        val choices = ProfileChoices(profile, host.modelLists[profile.agent], t(R.string.new_tab_default))
        ProfileStartsWith(choices, ModelPick(f.model, f.effort), "task-model" to "task-effort") { pick ->
            form.change { copy(model = pick.id, effort = pick.effort) }
        }
    }
}

/** How often, with the parts that kind has, and under it what the computer reads of it. */
@Composable
private fun WhenGroup(form: TaskForm, host: Computer) {
    val f = form.fields
    Label(t(R.string.task_label_when))
    FormGroup {
        ChoiceRow(t(R.string.task_how_often), kindWords(f.kind), TaskFields.KINDS.map { MenuChoice(it, kindWords(it)) }, f.kind, "task-kind") { kind ->
            form.change { copy(kind = kind, date = date.ifEmpty { host.nextDayAt(at) }) }
        }
        when (f.kind) {
            "once" -> {
                Hair()
                DateRow(form)
                Hair()
                TimeRow(form)
            }
            "every" -> {
                Hair()
                EveryRow(form)
            }
            "weekly" -> {
                Hair()
                DaysRow(form)
                Hair()
                TimeRow(form)
            }
            "monthly" -> {
                Hair()
                ChoiceRow(t(R.string.task_day_of_month), f.day.toString(), (1..31).map { MenuChoice(it.toString(), it.toString()) }, f.day.toString(),
                    "task-day") { day -> day.toIntOrNull()?.let { form.change { copy(day = it) } } }
                Hair()
                TimeRow(form)
            }
            "cron" -> {
                Hair()
                FieldRow(t(R.string.task_cron_line), f.cron, "0 9 * * 1-5", "task-cron", mono = true) { typed -> form.change { copy(cron = typed) } }
            }
            else -> {
                Hair()
                TimeRow(form)
            }
        }
    }
    Preview(form, host)
    About(t(R.string.task_when_about))
}

/** The next three runs as the computer reads the schedule, asked as it changes; the computer's words where it is wrong. */
@Composable
private fun Preview(form: TaskForm, host: Computer) {
    val line = form.fields.line()
    LaunchedEffect(form, host, line) {
        val had = form.preview
        if (had != null && had.line == line && !had.reading) return@LaunchedEffect
        delay(350)
        form.preview = TaskPreview(line, reading = true)
        form.preview = try {
            val told = host.schedule.preview(line)
            val next = (told.opt("next") as? JSONArray)?.let { all -> (0 until minOf(all.length(), 3)).mapNotNull { all.opt(it) as? String } }.orEmpty()
            TaskPreview(line, next.map { it.take(200) })
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            TaskPreview(line, wrong = host.wordsOf(error))
        }
    }
    val preview = form.preview?.takeIf { it.line == line } ?: return
    Column(Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 9.dp).testTag("task-preview"), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        val wrong = preview.wrong
        when {
            preview.reading -> Text(t(R.string.task_reading), color = ink.quiet, fontSize = 14.5.sp, lineHeight = 20.sp)
            wrong != null -> Text(saidSentences(wrong), color = ink.danger, fontSize = 14.5.sp, lineHeight = 20.sp)
            else -> {
                // In the phone's words, on the computer's clock.
                val clock = TaskClock(System.currentTimeMillis() / 1000, host.schedule.clock.zone)
                val times = preview.next.map { runAt(it, clock.zone, clock.now) }
                val summary = whenWords(shapeOf(form.fields, times.firstOrNull()), clock)
                if (summary.isNotEmpty()) Text(summary, color = ink.text, fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium)
                preview.next.forEachIndexed { n, words ->
                    val at = times.getOrNull(n)
                    val run = if (at != null) t(R.string.task_next_words, moment(at, clock), fromNow(at, clock.now)) else said(words)
                    Text(t(if (n == 0) R.string.task_next_run else R.string.task_then_run, run), color = ink.muted, fontSize = 14.5.sp, lineHeight = 20.sp)
                }
                if (preview.next.isEmpty()) Text(t(R.string.task_runs_no_more), color = ink.warning, fontSize = 14.5.sp, lineHeight = 20.sp)
            }
        }
    }
}

/** A task's shape as the computer tells one, made of the form, for the words the task's page says of it. */
private fun shapeOf(f: TaskFields, next: Long?): JSONObject = JSONObject()
    .put("shape", JSONObject().put("kind", f.kind).put("at", f.at.trim()).put("date", f.date.trim())
        .put("every", "${f.every}${if (f.hours) "h" else "m"}").put("days", f.days).put("day", f.day).put("cron", f.cron.trim()))
    .put("next", next ?: 0L)

/** What the agent may do unattended, from the least to the most; Codex's own lines for a profile of Codex, which runs each
 * choice as its own access says. */
@Composable
private fun MayGroup(form: TaskForm, profile: AgentProfile?) {
    val f = form.fields
    val codex = (profile?.agent ?: f.profile.substringBefore('@')) == AgentProgram.Codex.command
    Label(t(R.string.task_may_title))
    FormGroup {
        TaskFields.MAYS.forEachIndexed { n, may ->
            if (n > 0) Hair()
            val (title, about) = mayWords(may)
            val line = CODEX_ACCESS[may]?.takeIf { codex }?.let { said(it) } ?: t(about)
            ChoiceLine(t(title), line, f.may == may, "task-may-$may", caution = may == "full") { form.change { copy(may = may) } }
        }
    }
    About(t(R.string.task_may_about))
    profile?.let { taskBarred(it, f.may) }?.let { Line(said(it), ink.warning, Modifier.testTag("task-barred")) }
    ownSettings(profile?.ownHome.orEmpty(), profile?.ownProgram.orEmpty())?.let { Line(it, ink.warning) }
    Line(t(R.string.task_settings_apply), ink.muted)
}

/** Codex's own lines for its access, as its chat says them (`chat/drive/codex/joined.rs`). */
private val CODEX_ACCESS = mapOf(
    "ask" to "Reads and runs commands where they can change nothing; asks you before an edit, and when Codex wants a command to go further",
    "edits" to "Edits and runs commands in the workspace and the temporary folders; asks you when Codex wants to go beyond them or use the network",
    "auto" to "Works in the workspace and the temporary folders; Codex’s reviewer allows or refuses the rest, without asking you",
    "full" to "Edits any file, runs anything and uses the network without asking",
)

/** The profiles of the computer that can start as a chat, over the form; a press chooses one. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TaskAgents(form: TaskForm) {
    val host = form.host
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val say = appWords()
    ModalBottomSheet(onDismissRequest = { form.picking = false }, sheetState = state, containerColor = ink.sheet, contentColor = ink.text,
        sheetMaxWidth = 560.dp, modifier = Modifier.sheetEdge().testTag("task-agents")) {
        Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(t(R.string.task_label_agent), Modifier.weight(1f).semantics { heading() }, color = ink.text, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
            TextButton({ form.picking = false }, Modifier.testTag("task-agents-done")) { Text(t(R.string.done), color = ink.tint, fontWeight = FontWeight.SemiBold) }
        }
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 18.dp)) {
            for (row in form.profiles()) PickerRow(host, row, row.id == form.fields.profile, say) {
                form.choose(row)
                form.picking = false
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TimeRow(form: TaskForm) {
    var open by remember { mutableStateOf(false) }
    val at = form.fields.at
    val context = LocalContext.current
    // As the phone says a time, on the computer's clock.
    val time = try { java.time.LocalTime.parse(at) } catch (_: Exception) { null }
    val shown = time?.let {
        android.text.format.DateFormat.getTimeFormat(context).apply { timeZone = java.util.TimeZone.getTimeZone("UTC") }
            .format(java.util.Date(it.toSecondOfDay() * 1000L))
    } ?: at
    PickRow(t(R.string.task_time), shown, "task-time") { open = true }
    if (!open) return
    val state = rememberTimePickerState(time?.hour ?: 9, time?.minute ?: 0, is24Hour = android.text.format.DateFormat.is24HourFormat(context))
    AlertDialog(onDismissRequest = { open = false }, text = { TimePicker(state) }, containerColor = ink.layer,
        confirmButton = {
            TextButton({
                open = false
                form.change { copy(at = String.format(Locale.ROOT, "%02d:%02d", state.hour, state.minute)) }
            }, Modifier.testTag("task-time-done")) { Text(t(R.string.done), color = ink.tint) }
        },
        dismissButton = { TextButton({ open = false }) { Text(t(R.string.cancel), color = ink.tint) } })
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DateRow(form: TaskForm) {
    var open by remember { mutableStateOf(false) }
    val date = form.fields.date
    val day = try { LocalDate.parse(date) } catch (_: Exception) { null }
    val locale = LocalConfiguration.current.locales[0] ?: Locale.ROOT
    val shown = day?.let { DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale).format(it) } ?: date
    PickRow(t(R.string.task_date), shown, "task-date") { open = true }
    if (!open) return
    val state = rememberDatePickerState(initialSelectedDateMillis = day?.atStartOfDay(ZoneOffset.UTC)?.toInstant()?.toEpochMilli())
    DatePickerDialog(onDismissRequest = { open = false },
        confirmButton = {
            TextButton({
                open = false
                state.selectedDateMillis?.let { ms -> form.change { copy(date = Instant.ofEpochMilli(ms).atZone(ZoneOffset.UTC).toLocalDate().toString()) } }
            }, Modifier.testTag("task-date-done")) { Text(t(R.string.done), color = ink.tint) }
        },
        dismissButton = { TextButton({ open = false }) { Text(t(R.string.cancel), color = ink.tint) } }) {
        DatePicker(state)
    }
}

/** Every so many minutes or hours: the number, and which. */
@Composable
private fun EveryRow(form: TaskForm) {
    val f = form.fields
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 40.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(t(R.string.task_every), Modifier.weight(1f), color = ink.text, fontSize = 16.5.sp)
            val label = t(R.string.task_every)
            BasicTextField(if (f.every == 0) "" else f.every.toString(), { typed ->
                form.change { copy(every = typed.filter { it in '0'..'9' }.take(5).toIntOrNull() ?: 0) }
            }, Modifier.width(84.dp).clip(RoundedCornerShape(10.dp)).background(ink.group).padding(horizontal = 10.dp, vertical = 8.dp)
                .semantics { contentDescription = label }.testTag("task-every"),
                singleLine = true, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                textStyle = TextStyle(color = ink.text, fontSize = 16.5.sp, textAlign = TextAlign.End), cursorBrush = SolidColor(ink.tint))
        }
        Row(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(!f.hours, { form.change { copy(hours = false) } }, { Text(t(R.string.task_unit_minutes)) }, Modifier.testTag("task-every-minutes"))
            FilterChip(f.hours, { form.change { copy(hours = true) } }, { Text(t(R.string.task_unit_hours)) }, Modifier.testTag("task-every-hours"))
        }
    }
}

/** The days of the week it runs on, Monday first, in the phone's own names of them. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun DaysRow(form: TaskForm) {
    val locale = LocalConfiguration.current.locales[0] ?: Locale.ROOT
    Column(Modifier.fillMaxWidth().padding(vertical = 10.dp)) {
        Text(t(R.string.task_days_label), color = ink.text, fontSize = 16.5.sp)
        FlowRow(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for (d in listOf(1, 2, 3, 4, 5, 6, 0)) {
                val on = form.fields.days and (1 shl d) != 0
                val name = DayOfWeek.of(if (d == 0) 7 else d).getDisplayName(java.time.format.TextStyle.SHORT, locale)
                FilterChip(on, { form.change { copy(days = days xor (1 shl d)) } }, { Text(name) }, Modifier.testTag("task-day-$d"))
            }
        }
    }
}

@Composable
private fun kindWords(kind: String) = t(when (kind) {
    "once" -> R.string.task_kind_once
    "every" -> R.string.task_kind_every
    "weekdays" -> R.string.task_kind_weekdays
    "weekly" -> R.string.task_kind_weekly
    "monthly" -> R.string.task_kind_monthly
    "cron" -> R.string.task_kind_cron
    else -> R.string.task_kind_daily
})

@Composable
private fun limitWords(minutes: Int) = when {
    minutes == 0 -> t(R.string.task_no_limit)
    minutes == 60 -> t(R.string.task_limit_hour)
    minutes % 60 == 0 -> t(R.string.task_limit_hours, minutes / 60)
    else -> t(R.string.task_limit_minutes, minutes)
}

private fun overlapWords(overlap: String) = when (overlap) {
    "queue" -> R.string.task_overlap_queue_title to R.string.task_overlap_queue_about
    "stop" -> R.string.task_overlap_stop_title to R.string.task_overlap_stop_about
    else -> R.string.task_overlap_skip_title to R.string.task_overlap_skip_about
}

@Composable
private fun Label(words: String) = SheetLabel(words, Modifier.padding(top = 10.dp))

@Composable
private fun About(words: String, modifier: Modifier = Modifier) = Text(words, modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 7.dp),
    color = ink.quiet, fontSize = 13.sp, lineHeight = 18.sp)

@Composable
private fun Line(words: String, tone: Color, modifier: Modifier = Modifier) = Text(words, modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 8.dp),
    color = tone, fontSize = 14.5.sp, lineHeight = 20.sp)

@Composable
private fun FormGroup(inset: Boolean = true, content: @Composable ColumnScope.() -> Unit) =
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(ink.group).padding(horizontal = if (inset) 14.dp else 0.dp), content = content)

@Composable
private fun Hair() {
    val rule = ink.rule
    Box(Modifier.fillMaxWidth().height(1.dp).background(rule))
}

/** A field of the words of a group, with what it is for in it until something is written. */
@Composable
private fun WordsField(state: TextFieldState, hint: String, tag: String, single: Boolean) {
    val crowded = crowdedWhileWriting()
    BasicTextField(state, Modifier.fillMaxWidth().heightIn(min = if (single) 46.dp else 96.dp).padding(vertical = 12.dp).testTag(tag)
        .semantics { contentDescription = hint },
        lineLimits = if (single) TextFieldLineLimits.SingleLine else TextFieldLineLimits.MultiLine(3, if (crowded) 4 else 12),
        textStyle = TextStyle(color = ink.text, fontSize = 16.5.sp, lineHeight = 23.sp), cursorBrush = SolidColor(ink.tint),
        decorator = { field ->
            Box {
                if (state.text.isEmpty()) Text(hint, color = ink.quiet, fontSize = 16.5.sp, lineHeight = 23.sp)
                field()
            }
        })
}

/** A line of a group that is a field the width of the group: a command. */
@Composable
private fun FieldLine(value: String, hint: String, tag: String, change: (String) -> Unit) {
    BasicTextField(value, change, Modifier.fillMaxWidth().heightIn(min = 46.dp).padding(vertical = 12.dp).testTag(tag)
        .semantics { contentDescription = hint }, singleLine = true,
        textStyle = TextStyle(color = ink.text, fontSize = 15.5.sp, fontFamily = FontFamily.Monospace), cursorBrush = SolidColor(ink.tint),
        decorationBox = { field ->
            Box {
                if (value.isEmpty()) Text(hint, color = ink.quiet, fontSize = 15.5.sp)
                field()
            }
        })
}

/** A row of a group with its name, and at its right a field; at the largest text the field goes under its name. */
@Composable
private fun FieldRow(name: String, value: String, hint: String, tag: String, mono: Boolean = false, change: (String) -> Unit) {
    val tall = largeText
    val style = TextStyle(color = ink.text, fontSize = 16.5.sp, fontFamily = if (mono) FontFamily.Monospace else FontFamily.Default,
        textAlign = if (tall) TextAlign.Start else TextAlign.End)
    val field = @Composable { modifier: Modifier ->
        BasicTextField(value, change, modifier.testTag(tag).semantics { contentDescription = name }, singleLine = true, textStyle = style,
            cursorBrush = SolidColor(ink.tint),
            decorationBox = { inner ->
                Box(contentAlignment = if (tall) Alignment.CenterStart else Alignment.CenterEnd) {
                    if (value.isEmpty()) Text(hint, color = ink.quiet, fontSize = 16.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    inner()
                }
            })
    }
    if (tall) Column(Modifier.fillMaxWidth().padding(vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(name, color = ink.text, fontSize = 16.5.sp)
        field(Modifier.fillMaxWidth())
    } else Row(Modifier.fillMaxWidth().heightIn(min = 46.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(name, Modifier.padding(end = 12.dp), color = ink.text, fontSize = 16.5.sp, maxLines = 1)
        field(Modifier.weight(1f))
    }
}

/** A row of a group that opens a choice of its own (a picker of the system, the profiles): its name, its value, a chevron. */
@Composable
private fun PickRow(name: String, value: String, tag: String, enabled: Boolean = true, open: () -> Unit) {
    val focus = LocalFocusManager.current
    val press = Modifier.clickable(enabled = enabled, role = Role.Button) { focus.clearFocus(); open() }
    val sign = @Composable { if (enabled) Glyph(G.ChevronRight, tint = ink.quiet, size = 15.dp) }
    if (largeText) Column(Modifier.fillMaxWidth().heightIn(min = 46.dp).then(press).testTag(tag).semantics(mergeDescendants = true) {}
        .padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(name, color = ink.text, fontSize = 16.5.sp)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(value, Modifier.weight(1f, fill = false), color = ink.muted, fontSize = 16.5.sp)
            sign()
        }
    } else Row(Modifier.fillMaxWidth().heightIn(min = 46.dp).then(press).testTag(tag).semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.CenterVertically) {
        Text(name, Modifier.padding(end = 12.dp), color = ink.text, fontSize = 16.5.sp, maxLines = 1)
        Text(value, Modifier.weight(1f), color = ink.muted, fontSize = 16.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.End)
        Spacer(Modifier.width(6.dp))
        sign()
    }
}

/** A row of a group whose value is a menu: as the start sheet's rows, and open with a single choice too, which may be the one
 * to choose. Each choice has the tag `[tag]-[id]`. */
@Composable
private fun ChoiceRow(name: String, value: String, choices: List<MenuChoice>, chosen: String, tag: String, choose: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val focus = LocalFocusManager.current
    val able = choices.isNotEmpty()
    Box {
        val press = Modifier.clickable(enabled = able, role = Role.DropdownList) { focus.clearFocus(); open = true }
        val sign = @Composable { if (able) Sign(S.UpDown, tint = ink.quiet, size = 14.dp) }
        if (largeText) Column(Modifier.fillMaxWidth().heightIn(min = 46.dp).then(press).testTag(tag).semantics(mergeDescendants = true) {}
            .padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(name, color = ink.text, fontSize = 16.5.sp)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(value, Modifier.weight(1f, fill = false), color = ink.muted, fontSize = 16.5.sp)
                sign()
            }
        } else Row(Modifier.fillMaxWidth().heightIn(min = 46.dp).then(press).testTag(tag).semantics(mergeDescendants = true) {},
            verticalAlignment = Alignment.CenterVertically) {
            Text(name, Modifier.padding(end = 12.dp), color = ink.text, fontSize = 16.5.sp, maxLines = 1)
            Text(value, Modifier.weight(1f), color = ink.muted, fontSize = 16.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.End)
            Spacer(Modifier.width(6.dp))
            sign()
        }
        Box(Modifier.align(Alignment.BottomEnd)) {
            Menu(open, { open = false }) {
                for (choice in choices) DropdownMenuItem(text = { Text(choice.title) }, onClick = { open = false; choose(choice.id) },
                    modifier = Modifier.testTag("$tag-${choice.id.filter { it.isLetterOrDigit() }.take(40).ifEmpty { "none" }}"),
                    trailingIcon = { if (choice.id == chosen) Glyph(G.Check, tint = ink.tint, size = 18.dp) })
            }
        }
    }
}

/** A choice of several in a group, with its line under its name: what the agent may do, what a run does after the last. */
@Composable
private fun ChoiceLine(title: String, about: String, chosen: Boolean, tag: String, caution: Boolean = false, choose: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).selectable(chosen, role = Role.RadioButton, onClick = choose).testTag(tag)
        .padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        RadioButton(chosen, null)
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, color = ink.text, fontSize = 16.sp, lineHeight = 21.sp, fontWeight = FontWeight.Medium)
            Text(about, color = if (caution) ink.warning else ink.muted, fontSize = 13.5.sp, lineHeight = 18.sp)
        }
    }
}
