package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetValue
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import com.bgnresearch.moonship.bridge.AgentProfile
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.Answer as Reply
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.BodyAndFoot
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Notice
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.RoundTarget
import com.bgnresearch.moonship.kit.Type
import java.io.Closeable
import java.time.DateTimeException
import java.time.LocalTime
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.launch
import org.json.JSONObject

/** The form a scheduled task is made or changed in. It is only the page round its [draft], which holds what is written and goes on without it: left in any
 * way, by Back, a pull, a press beside it or on another row, that waits for the next time. Only the cross lets go of it, and asks first. */
internal class TaskForm(val fleet: Fleet, val draft: TaskDraft, host: Computer,
    /** What is in it was written before, and left. */
    val back: Boolean = false) : Overlay, Closeable {
    private val drafts = TaskDrafts.of(fleet.app)
    /** Where in the app it was opened. */
    private val place = fleet.tab
    override val subject get() = draft
    var host by mutableStateOf(host)
        private set
    /** The task it changes; null for a new one. */
    val id get() = draft.editing
    /** What is chosen on a page of its own, while that is open in the form's stead. */
    var inside by mutableStateOf<Inside?>(null)
    /** What its computer reads of the schedule; of the one before the last change until it has told of this one. */
    var preview by mutableStateOf<TaskPreview?>(null)
    val foreseen get() = preview?.takeIf { it.line == draft.line }
    /** What was found lacking as it was to go, until the page has gone there. */
    var missing by mutableStateOf<TaskLack?>(null)
    /** Why it did not go, for as long as that is so. */
    val why by derivedStateOf { draft.why.takeUnless { it is TaskWhy.Lacks && it.what != draft.form().lack } }
    /** What is asked over it. It is asked still once the phone was folded or turned. */
    var asked by mutableStateOf<Asked?>(null)

    /** Who works, and which conversation goes on. */
    enum class Inside { Agent, Talk }

    /** Whether what was written goes; which day, and which time of day. */
    enum class Asked { Discard, Day, Time }

    /** The profiles a task can start: those whose agent can be a chat there, and one that is put away only where it is the chosen one. */
    val profiles: List<AgentProfile> get() = host.agentProfiles.orEmpty().filter { host.canChat(it.program) && (!it.hidden || it.id == draft.chosen.profile) }

    /** The day of what runs once was chosen. Until then it is the one its time comes next on. */
    private var dayChosen = draft.chosen.kind == "once" || draft.chosen.date != draft.start.date
    private fun TaskFields.onItsDay() = if (kind == "once" && !dayChosen) copy(date = host.nextDayAt(at)) else this

    fun often(kind: String) = draft.choose { copy(kind = kind).onItsDay() }
    fun at(time: String) = draft.choose { copy(at = time).onItsDay() }
    fun on(day: String) {
        dayChosen = true
        draft.choose { copy(date = day) }
    }

    /** In one conversation, or in a workspace of a project. */
    fun talks(on: Boolean) = draft.choose { copy(talk = on, project = if (on || project.isNotEmpty()) project else firstProject(host)) }

    fun goOn(row: Conversation) = draft.choose { copy(agent = row.agent, conversation = row.id, title = row.title) }

    /** Another profile starts at a model and an effort of its own. */
    fun works(profile: AgentProfile) {
        if (profile.id != draft.chosen.profile) draft.choose { copy(profile = profile.id, model = "", effort = "") }
    }

    /** A new one goes on, on another computer. */
    fun move(to: Computer) {
        if (id != null || to === host || draft.going) return
        host = to
        preview = null
        draft.goTo(to)
    }

    /** Sends it. It goes on its way also where this page is left meanwhile; that it was not taken is said in the app's one line then. */
    fun save(sure: Boolean = false) {
        if (draft.going || !host.schedule.able) return
        // There is nothing to save.
        if (id != null && !draft.changed) return cancel()
        val to = host
        to.scope.launch {
            val task = drafts.send(draft, to.schedule, sure, foreseen)
            if (task != null) return@launch arrived(task)
            val why = draft.why ?: return@launch
            if (why is TaskWhy.Lacks) missing = why.what else if ((fleet.panel as? TaskForm)?.draft !== draft) tell(why)
        }
    }

    /** The task it made is what the person sees next, and one that it changed says so. Who went elsewhere meanwhile is not taken along. */
    private fun arrived(task: String) {
        // This one may have been left since, and another opened on the same form.
        val page = draft.page as? TaskForm ?: return
        val fleet = page.fleet
        if (!fleet.close(page)) return
        if (id != null) (fleet.panel as? TaskPage)?.takeIf { it.host === page.host && it.id == task }?.words = fleet.app.getString(R.string.task_saved)
        else if (task.isNotEmpty()) TaskPage(page.host, task).let { if (fleet.tab == HomeTab.Tasks) fleet.openRow(it) else fleet.open(it) }
    }

    /** Says that it did not go where its page is not seen, with the way back to it. */
    private fun tell(why: TaskWhy) {
        val app = fleet.app
        val language = app.resources.configuration.locales[0].language
        val reason = when (why) {
            is TaskWhy.Said -> if (language == "tr") EngineWords.of(app, language)?.sentences(why.words) ?: why.words else why.words
            TaskWhy.Never -> app.getString(R.string.task_runs_no_more)
            else -> app.getString(R.string.task_form_silent)
        }
        val words = app.getString(if (id == null) R.string.task_not_made else R.string.task_not_saved, visibleText(draft.form().kept), reason)
        fleet.notices.say(Notice(words, app.getString(R.string.open), failed = true, tag = "task-refused") {
            when (val page = draft.page) {
                is TaskForm -> page.fleet.choose(page.place)
                else -> if (page == null && drafts.holds(draft)) fleet.begin(TaskForm(fleet, draft, host))
            }
        })
    }

    /** What was written goes, with its page. */
    fun cancel() {
        drafts.end(draft)
        fleet.close(this)
    }

    /** Its page is no more. */
    override fun close() {
        if (draft.page === this) drafts.left(draft)
    }
}

/** The day [at] comes next on a computer's clock: today while it is still ahead, else tomorrow. */
private fun Computer.nextDayAt(at: String): String {
    val now = schedule.clock.wall(System.currentTimeMillis() / 1000)
    val time = try { LocalTime.parse(at) } catch (_: DateTimeException) { null }
    return (if (time != null && !time.isAfter(now.toLocalTime())) now.toLocalDate().plusDays(1) else now.toLocalDate()).toString()
}

/** The projects a computer lists, each by the row of its own folder. */
internal fun projectsOf(host: Computer): List<WorkspaceInfo> = host.projects.listing.workspaces.filter { it.id.isNotEmpty() && it.folder == it.root }.distinctBy { it.root }

private fun firstProject(host: Computer) = projectsOf(host).firstOrNull()?.root.orEmpty()

/** Who a new task works with: Claude Code as it is, where that can be a chat there, else the first that can. */
private fun firstProfile(host: Computer): String {
    val chats = host.agentProfiles.orEmpty().filter { host.canChat(it.program) && !it.hidden }
    return (chats.firstOrNull { it.id == "claude" } ?: chats.firstOrNull())?.id ?: "claude"
}

/** The same where [profile] is not one of that computer; null where it is, or where the computer has not told its own. */
private fun insteadOf(profile: String, host: Computer): String? = host.agentProfiles?.let { all -> if (all.any { it.id == profile }) null else firstProfile(host) }

private fun TaskDraft.goTo(to: Computer) = move(to.id, firstProject(to), insteadOf(chosen.profile, to))

private fun blank(host: Computer) = TaskFields(project = firstProject(host), profile = firstProfile(host))

/** New Task: what was written for one before and left comes back, where its computer is there; else an empty form for one on [host]. */
internal fun Fleet.newTask(host: Computer) {
    if ((panel as? TaskForm)?.let { it.id == null } == true) return
    val drafts = TaskDrafts.of(app)
    val left = drafts.find({ lookup(it)?.schedule?.tasks }) { draft -> draft.editing == null && lookup(draft.computer).let { it == null || it.schedule.able } }
    if (left == null) return begin(TaskForm(this, drafts.begin(TaskDraft(host.id, start = blank(host))), host))
    val there = lookup(left.computer)
    // Its computer was taken away: what was written goes on here.
    if (there == null) left.goTo(host)
    begin(TaskForm(this, left, there ?: host, back = !left.going))
}

/** Edit: the form of [task] as its computer told it, or as it was left before with something written in it. */
internal fun Fleet.editTask(host: Computer, task: JSONObject) {
    val id = task.text("id", 64)
    if ((panel as? TaskForm)?.let { it.host === host && it.id == id } == true) return
    val drafts = TaskDrafts.of(app)
    val left = drafts.find({ host.schedule.tasks }) { it.editing == id && it.computer == host.id }
    begin(TaskForm(this, left ?: drafts.begin(TaskDraft.of(host.id, task, host.schedule.today())), host, back = left?.going == false))
}

/** "Repeat This…" of a message the person said in a chat: a form of its own with the message's words, the profile of the chat's Terminal, and the conversation that Terminal
 * holds, once its computer tells which one that is. Nothing in it is written here yet: left as it is, the message is still in its chat. */
internal fun Fleet.repeatAsTask(room: ChatRoom, words: String) {
    val host = room.host
    val agent = room.hello?.agent
    val plain = blank(host)
    val profile = host.profileOf(room)?.takeIf { host.canChat(it.program) }?.id ?: plain.profile
    val draft = TaskDrafts.of(app).begin(TaskDraft(host.id, start = plain.copy(words = words, profile = profile, talk = true)))
    if (agent != null) draft.held = agent to room.terminal
    begin(TaskForm(this, draft, host))
}

/** A message can be repeated as a task: words of the person's own, to an agent whose chats a task can add messages to. */
internal fun ChatRoom.repeats(item: ChatItem) = item.text.isNotBlank() && hello?.agent?.let { it in host.projects.listing.chatAgents } == true

private fun Fleet.begin(form: TaskForm) {
    form.draft.page = form
    open(form)
}

/** The form as a sheet, where one thing is seen at a time. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TaskSheet(fleet: Fleet, form: TaskForm) {
    val state = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded))
    val scope = rememberCoroutineScope()
    var going by remember { mutableStateOf(false) }
    // A second press while it goes is not a second way back, and a sheet that was caught on its way down stays.
    fun go(then: () -> Unit) {
        if (going) return
        going = true
        scope.launch { state.hide() }.invokeOnCompletion {
            going = false
            if (!state.isVisible) then()
        }
    }
    FormReads(form)
    ModalBottomSheet({ fleet.close(form) }, Modifier.statusBarsPadding().sheetEdge().testTag("task-form"), state, sheetMaxWidth = Measure.page, containerColor = ink.sheet,
        contentColor = ink.text, dragHandle = null, contentWindowInsets = { WindowInsets(0, 0, 0, 0) },
        properties = ModalBottomSheetProperties(shouldDismissOnBackPress = form.inside == null)) {
        val sides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom)
        Column(Modifier.fillMaxSize().windowInsetsPadding(sides)) { FormPage(fleet, form, ::go) }
    }
}

/** The same form beside the list, in the work's place or in the column at its end. */
@Composable
internal fun TaskColumn(fleet: Fleet, form: TaskForm) {
    FormReads(form)
    Column(Modifier.fillMaxSize().testTag("task-form")) { FormPage(fleet, form) { it() } }
}

/** The form's head and what is under it. [go] takes the page out of sight, and then does what it is given. */
@Composable
private fun ColumnScope.FormPage(fleet: Fleet, form: TaskForm, go: (() -> Unit) -> Unit) {
    val draft = form.draft
    val new = form.id == null
    val inside = form.inside
    val ready = form.host.schedule.able
    val make = t(if (new) R.string.task_make else R.string.save)
    val focus = LocalFocusManager.current
    BackHandler(inside != null) { form.inside = null }
    Row(Modifier.fillMaxWidth().heightIn(min = if (shortWindow()) Measure.target else Measure.head).padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically) {
        if (inside != null) HeadControl(G.ChevronLeft, t(R.string.back), tag = "task-form-back") { form.inside = null }
        else HeadControl(G.X, t(R.string.close), tag = "task-cancel") {
            when {
                // It goes on its way without its page.
                draft.going -> go { fleet.close(form) }
                draft.changed -> form.asked = TaskForm.Asked.Discard
                else -> go(form::cancel)
            }
        }
        val title = when (inside) {
            TaskForm.Inside.Agent -> R.string.task_label_agent
            TaskForm.Inside.Talk -> R.string.task_conversation
            null -> if (new) R.string.task_new else R.string.task_edit_title
        }
        NameText(t(title), Modifier.weight(1f).padding(horizontal = 4.dp).semantics { heading() }, style = Type.title, maxLines = 2)
        if (inside == null) RoundTarget(G.Check, make, if (ready) Brand.blue else Plane.field, if (ready) Brand.onBlue else ink.text, Modifier, "task-save", ready,
            chosen = null, busy = draft.going) {
            // What it lacks is written next.
            if (draft.form().lack == null) focus.clearFocus()
            form.save()
        }
    }
    // Each of its pages is scrolled for itself, and the form is where it was once one of them is left.
    val pages = rememberSaveableStateHolder()
    pages.SaveableStateProvider(inside?.name ?: "form") {
        BodyAndFoot(Modifier.weight(1f).fillMaxWidth(), fill = true, foot = null) {
            Column(Modifier.fillMaxWidth().padding(bottom = FOOT_FADE)) {
                when (inside) {
                    TaskForm.Inside.Agent -> AgentCards(form)
                    TaskForm.Inside.Talk -> TalkCard(form)
                    null -> FormCards(fleet, form)
                }
            }
        }
    }
    if (form.asked == TaskForm.Asked.Discard) {
        val discard = Reply(t(R.string.kit_discard), "task-discard") { go(form::cancel) }
        AskBeside(t(if (new) R.string.task_form_discard else R.string.kit_discard_title), listOf(discard), { form.asked = null }, "task-discard-ask")
    }
    if (draft.why == TaskWhy.Never) {
        val yes = Reply(make, "task-never-yes", danger = false) { form.save(sure = true) }
        AskBeside(t(R.string.task_never), listOf(yes), { if (draft.why == TaskWhy.Never) draft.why = null }, "task-never", listOf(t(R.string.task_never_about)))
    }
}

/** What goes on while the form is seen: what is written is put down on the phone, and what its computer knows of it is asked for. */
@Composable
private fun FormReads(form: TaskForm) {
    val draft = form.draft
    val host = form.host
    val drafts = TaskDrafts.of(form.fleet.app)
    LaunchedEffect(draft) {
        snapshotFlow { draft.form() }.conflate().collect {
            drafts.keep()
            delay(500)
        }
    }
    LifecycleEventEffect(Lifecycle.Event.ON_PAUSE) { drafts.keep() }

    val link = host.connectionId.takeIf { host.interactive }
    val book = host.schedule
    LaunchedEffect(host, link) {
        if (link == null) return@LaunchedEffect
        if (draft.held != null || host.conversations.rows == null) host.conversations.read(quiet = true)
        // Its clock is what the days here are counted by.
        book.refresh()
    }
    val rows = host.conversations.rows
    LaunchedEffect(host, rows) { if (rows != null) draft.listed(rows) }
    val first = firstProject(host)
    val instead = insteadOf(draft.chosen.profile, host)
    LaunchedEffect(host, first, instead) { if (first.isNotEmpty() || instead != null) draft.begin(first, instead) }
    val program = host.agentProfiles?.firstOrNull { it.id == draft.chosen.profile }?.program
    LaunchedEffect(host, link, program) { if (link != null && program != null) host.readModels(program) }
    val talk = draft.chosen.takeIf { it.talk && it.conversation.isNotEmpty() }?.let { it.agent to it.conversation }
    LaunchedEffect(host, link, talk) { if (link != null && talk != null) book.conversation(talk.first, talk.second) }

    val line = draft.line
    val dayless = draft.chosen.kind == "weekly" && draft.chosen.days == 0
    LaunchedEffect(host, link, line) {
        if (link == null || dayless) return@LaunchedEffect
        // Who still types is not asked about each letter.
        delay(350)
        var told = book.foresee(line)
        while (told == null) {
            delay(3_000)
            told = book.foresee(line)
        }
        form.preview = told
    }
}
