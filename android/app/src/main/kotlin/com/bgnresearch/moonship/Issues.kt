package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.LinearProgressIndicator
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
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.InsidePage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** A project whose issues the page shows: its computer and its own folder's row. */
internal class IssueProject(val host: Computer, val row: WorkspaceInfo) {
    val key get() = host.id + "|" + row.root
    val root get() = row.root
    val name get() = row.project.ifEmpty { row.root.trimEnd('/').substringAfterLast('/') }
}

/** The projects of every connected computer of 0.29 whose own folder is in Git: their computer's `gh` says which are on
 * GitHub, and the page says so of one that is not. */
internal fun Fleet.issueProjects(): List<IssueProject> = saved.filter { it.board.able }.flatMap { host ->
    host.projects.listing.workspaces.filter { it.id.isNotEmpty() && it.folder == it.root && it.git }.distinctBy { it.root }.map { IssueProject(host, it) }
}

/** The issue a workspace works on, as its name or branch tells it: one started from an issue is named `Issue #41: …` and its
 * branch ends in `issue-41-…`, as the computer reads it. */
internal fun issueOf(name: String, branch: String): Long? {
    fun leading(text: String) = text.takeWhile { it.isDigit() }.take(12).toLongOrNull()?.takeIf { it >= 1 }
    val tail = branch.substringAfterLast('/')
    return (if (tail.startsWith("issue-")) leading(tail.removePrefix("issue-")) else null)
        ?: if (name.startsWith("Issue #")) leading(name.removePrefix("Issue #")) else null
}

/** The words a workspace started from an issue begins with, as the window writes them: its title first, which names the
 * workspace and its branch, then its words, its address and the line that closes it once the work is merged. */
internal fun issueWords(issue: JSONObject): String {
    val number = issue.whole("number")
    val body = issue.text("body", 60_000).trim()
    return buildString {
        append("Issue #$number: ${issue.text("title", 300)}\n\n")
        if (body.isNotEmpty()) append(body).append("\n\n")
        append(issue.text("url", 600)).append("\n\nCloses #$number")
    }
}

/** A new issue's form: filled from a program's draft where one was pressed. */
internal class IssueForm(draft: JSONObject? = null) {
    val title = TextFieldState(draft?.text("title", 256).orEmpty())
    val body = TextFieldState(draft?.text("body", 60_000).orEmpty())
    val draft = draft?.text("id", 64)?.takeIf { it.isNotEmpty() }
    val by = draft?.text("by", 200).orEmpty()
    var sending by mutableStateOf(false)
    var refused by mutableStateOf<String?>(null)
    /** Back was pressed once with words in it. */
    var leaving by mutableStateOf(false)
    val empty get() = title.text.isBlank() && body.text.isBlank()
}

/** The Issues page (part `tasks`, 0.29): a project's GitHub issues read through its computer's own `gh`, with the filters a
 * person uses; the issues programs drafted first; a new issue's form. What goes to GitHub is the person's to send: the
 * phone is a person. */
internal class IssuesPage(val fleet: Fleet, host: Computer? = null, root: String? = null) : TaskPanel() {
    private val wanted = host?.let { it.id + "|" + root }
    var chosen by mutableStateOf<IssueProject?>(null)
    var state by mutableStateOf("open")
    var who by mutableStateOf("")
    var label by mutableStateOf<String?>(null)
    /** The words searched for, as last sent. */
    var search by mutableStateOf("")
    val typed = TextFieldState()
    var listing by mutableStateOf<JSONObject?>(null)
        private set
    var drafts by mutableStateOf<List<JSONObject>>(emptyList())
        private set
    var words by mutableStateOf<String?>(null)
        private set
    var notice by mutableStateOf<String?>(null)
    var reading by mutableStateOf(false)
        private set
    var form by mutableStateOf<IssueForm?>(null)
    private var serial = 0
    /** The project was picked here, not taken from what is in front. */
    private var picked = false

    /** The place is gone to again. A form that is open waits as it was left; else the issues are read again behind those that are
     * seen, of the project in front now, unless one was picked here or an issue of the one before is still [open]. */
    fun again(open: Boolean) {
        val all = fleet.issueProjects()
        if (form != null || all.isEmpty()) return
        val before = chosen?.key
        if (!picked && !open) chosen = null
        if (project(all)?.key == before) return read()
        label = null
        listing = null
    }

    /** The project shown: as chosen, else the one asked for, else the one in front, else the first. */
    fun project(all: List<IssueProject>): IssueProject? {
        chosen?.let { now -> all.firstOrNull { it.key == now.key }?.let { return it } }
        val front = fleet.selected?.let { host -> host.projects.active?.let { host.id + "|" + it.root } }
        return (all.firstOrNull { it.key == wanted } ?: all.firstOrNull { it.key == front } ?: all.firstOrNull()).also { chosen = it }
    }

    fun choose(project: IssueProject) {
        picked = true
        if (project.key == chosen?.key) return
        chosen = project
        label = null
        listing = null
        read()
    }

    fun read() {
        val project = chosen ?: return
        val ticket = ++serial
        reading = true
        words = null
        val api = ProjectDirectory(project.host::request)
        val args = buildList {
            addAll(listOf("issues", "list", project.root))
            if (state != "open") addAll(listOf("--state", state))
            if (who == "mine") add("--mine")
            if (who == "assigned") add("--assigned")
            label?.let { addAll(listOf("--label", it)) }
            if (search.isNotBlank()) addAll(listOf("--search", search.trim()))
        }
        project.host.scope.launch {
            try {
                val list = api.answer(*args.toTypedArray())
                val found = try {
                    (api.answer("issues", "drafts").opt("drafts") as? JSONArray).objects(40).filter { it.text("root", 4096) == project.root }
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: Exception) {
                    emptyList()
                }
                if (ticket != serial) return@launch
                listing = list
                drafts = found
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (ticket == serial) words = project.host.wordsOf(error).let { if (it == TaskBook.UNKNOWN) OLDER else it }
            } finally {
                if (ticket == serial) reading = false
            }
        }
    }

    /** Sends the form: an issue made on GitHub by the person's own press, and the draft it came from let go. */
    fun make() {
        val project = chosen ?: return
        val form = form ?: return
        if (form.sending) return
        val title = form.title.text.toString().trim()
        if (title.isEmpty()) { form.refused = project.host.app.getString(R.string.issue_needs_title); return }
        form.sending = true
        form.refused = null
        val api = ProjectDirectory(project.host::request)
        project.host.scope.launch {
            try {
                val made = api.answer("issues", "new", project.root, title, form.body.text.toString())
                form.draft?.let { try { api.answer("issues", "drop-draft", it) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {} }
                if (this@IssuesPage.form === form) this@IssuesPage.form = null
                notice = project.host.app.getString(R.string.issue_made, made.whole("number"))
                read()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                form.refused = project.host.wordsOf(error)
            } finally {
                form.sending = false
            }
        }
    }

    /** Throws a program's draft away: the person's to do. */
    fun discard() {
        val project = chosen ?: return
        val form = form ?: return
        val id = form.draft ?: return
        project.host.scope.launch {
            try {
                ProjectDirectory(project.host::request).answer("issues", "drop-draft", id)
                if (this@IssuesPage.form === form) this@IssuesPage.form = null
                read()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                form.refused = project.host.wordsOf(error)
            }
        }
    }

    companion object {
        const val OLDER = "Update Moonship on that computer to see its issues here."
    }
}

/** One issue of a project, as its computer's `gh` reads it, with what a person does to it. */
internal class IssuePage(val fleet: Fleet, val project: IssueProject, val number: Long) : TaskPanel() {
    var issue by mutableStateOf<JSONObject?>(null)
        private set
    var viewed by mutableStateOf<JSONObject?>(null)
        private set
    var words by mutableStateOf<String?>(null)
    var did by mutableStateOf<String?>(null)
    var labelling by mutableStateOf(false)
    val comment = TextFieldState()
    override val subject get() = subject(project, number)
    override val unsent get() = comment.text.isNotBlank()
    private val api = ProjectDirectory(project.host::request)

    fun load() = run({ words = project.host.wordsOf(it) }) {
        words = null
        take(api.answer("issues", "view", project.root, number.toString()))
    }

    @androidx.annotation.VisibleForTesting
    internal fun take(answer: JSONObject) {
        viewed = answer
        issue = answer.optJSONObject("issue")
    }

    /** One act on the issue, said under the buttons once done; the issue read again after it. */
    fun act(@androidx.annotation.StringRes done: Int, vararg words: String) = run({ this.words = project.host.wordsOf(it) }) {
        this.words = null
        did = null
        api.answer("issues", words.first(), project.root, number.toString(), *words.drop(1).toTypedArray())
        if (words.first() == "comment") comment.clearText()
        did = project.host.app.getString(done)
        take(api.answer("issues", "view", project.root, number.toString()))
    }

    /** The workspace of its project that works on it. */
    val workspace get() = project.host.projects.listing.workspaces.firstOrNull { it.root == project.root && it.id.isNotEmpty() && issueOf(it.name, it.branch) == number }

    /** New workspace filled with the issue's words; what was written there before is kept aside until this one is started or
     * left. Nothing starts until Start is pressed there. */
    fun start() {
        val issue = issue ?: return
        val host = project.host
        val before = fleet.startWords.text.toString()
        val form = StartForm(fleet, host, project.row, here = false)
        if (before.isNotBlank()) form.aside = before
        fleet.startWords.setTextAndPlaceCursorAtEnd(issueWords(issue))
        fleet.open(form)
    }

    companion object {
        fun subject(project: IssueProject, number: Long): Any = listOf("issue", project.host, project.root, number)
    }
}

@Composable
internal fun IssuesScreen(fleet: Fleet, page: IssuesPage) {
    val all = fleet.issueProjects()
    val project = page.project(all)
    val place = LocalAsTab.current
    LaunchedEffect(page, project?.key) { if (project != null && page.listing == null) page.read() }
    val form = page.form
    // The cross asks before the words go, as Back does.
    fun leave() {
        val open = page.form ?: return
        if (!open.empty && !open.leaving) open.leaving = true else page.form = null
    }
    BackHandler(form != null) { leave() }
    Column(Modifier.fillMaxSize().testTag("issues-page")) {
        val listing = page.listing
        val repo = listing?.text("repo", 200).orEmpty()
        InsidePage(form != null) {
            Top(if (form != null) t(R.string.issue_new_in, visibleText(repo.ifEmpty { project?.name.orEmpty() })) else t(R.string.issues_title),
                project?.let { visibleText(listOf(it.name, it.host.profile.name).joinToString(" · ")) },
                if (form == null && place) null else ({ Tool(if (form != null) G.X else G.ArrowLeft, t(R.string.back)) { if (form != null) leave() else fleet.back() } })) {
                if (form == null && project != null) {
                    Tool(G.RefreshCw, t(R.string.issues_refresh), Modifier.testTag("issues-refresh")) { page.read() }
                    Tool(G.SquarePen, t(R.string.issues_new), Modifier.testTag("issues-new")) { page.notice = null; page.form = IssueForm() }
                }
            }
        }
        if (page.reading || form?.sending == true) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (project == null) { Note(t(R.string.issues_no_project), ink.muted); return@Column }
        if (form != null) { NewIssue(page, form); return@Column }
        Filters(page, all, project, listing)
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("issues-list"), contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = 28.dp)) {
            page.notice?.let { item("notice") { Note(it, ink.muted) } }
            page.words?.let { item("words") { Note(saidSentences(it), ink.warning) } }
            items(page.drafts, key = { "d/" + it.text("id", 64) }) { draft ->
                IssueRow(dot = null, title = draft.text("title", 300), second = t(R.string.issue_draft_by, maker(draft.text("by", 200))),
                    labels = emptyList(), tag = "draft-" + draft.text("id", 64)) { page.notice = null; page.form = IssueForm(draft) }
            }
            val issues = (listing?.opt("issues") as? JSONArray).objects(100)
            val now = System.currentTimeMillis() / 1000
            items(issues, key = { "i/" + it.whole("number") }) { issue ->
                val number = issue.whole("number")
                val ws = project.host.projects.listing.workspaces.firstOrNull { it.root == project.root && it.id.isNotEmpty() && issueOf(it.name, it.branch) == number }
                val comments = issue.whole("comments").toInt().coerceAtMost(99_999)
                val second = if (ws != null) t(R.string.issue_row_in, number, visibleText(ws.name))
                    else t(R.string.issue_row, number, visibleText(issue.text("author", 100)), fromNow(issue.whole("created"), now)) +
                        if (comments > 0) " · " + pluralStringResource(R.plurals.issue_comments, comments, comments) else ""
                IssueRow(dot = issue.text("state") == "open", title = issue.text("title", 300), second = second,
                    labels = (issue.opt("labels") as? JSONArray).objects(8), tag = "issue-$number", subject = IssuePage.subject(project, number)) {
                    // In its own place an issue takes the stead of the one that is open beside the list.
                    if (place) fleet.openRow(IssuePage(fleet, project, number)) else fleet.open(IssuePage(fleet, project, number))
                }
            }
            if (listing != null && issues.isEmpty() && page.drafts.isEmpty() && page.words == null) item("none") {
                Note(t(if (page.state == "open" && page.who.isEmpty() && page.label == null && page.search.isBlank()) R.string.issues_none else R.string.issues_none_fit), ink.muted)
            }
        }
    }
}

@Composable
private fun Note(words: String, tone: Color) = Text(words, Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 10.dp), color = tone,
    fontSize = 14.5.sp, lineHeight = 20.sp)

/** The project, the state, whose, a label, and the words searched for. */
@Composable
private fun Filters(page: IssuesPage, all: List<IssueProject>, project: IssueProject, listing: JSONObject?) {
    Column(Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = 6.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        BasicTextField(page.typed, Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(14.dp)).background(ink.group)
            .padding(horizontal = 14.dp, vertical = 12.dp).testTag("issues-search"),
            lineLimits = TextFieldLineLimits.SingleLine, textStyle = TextStyle(color = ink.text, fontSize = 15.sp), cursorBrush = SolidColor(ink.tint),
            onKeyboardAction = { page.search = page.typed.text.toString(); page.read() },
            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Search),
            decorator = { field -> Box { if (page.typed.text.isEmpty()) Text(t(R.string.issues_search), color = ink.quiet, fontSize = 15.sp); field() } })
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (all.size > 1) Choose(project.name, "issues-project", all.map { visibleText(it.name + " · " + it.host.profile.name) to { page.choose(it) } })
            val states = listOf("open" to R.string.issues_open, "closed" to R.string.issues_closed, "all" to R.string.issues_all)
            Choose(t(states.first { it.first == page.state }.second), "issues-state", states.map { (word, name) -> t(name) to { page.state = word; page.read() } })
            val whose = listOf("" to R.string.issues_everyone, "mine" to R.string.issues_mine, "assigned" to R.string.issues_assigned)
            Choose(t(whose.first { it.first == page.who }.second), "issues-who", whose.map { (word, name) -> t(name) to { page.who = word; page.read() } })
            val labels = (listing?.opt("labels") as? JSONArray).objects(100).map { it.text("name", 100) }.filter { it.isNotEmpty() }
            if (labels.isNotEmpty() || page.label != null) Choose(page.label?.let(::visibleText) ?: t(R.string.issues_any_label), "issues-label",
                listOf(t(R.string.issues_any_label) to { page.label = null; page.read() }) + labels.map { name -> visibleText(name) to { page.label = name; page.read() } })
        }
    }
}

@Composable
private fun Choose(label: String, tag: String, choices: List<Pair<String, () -> Unit>>) {
    var open by remember { mutableStateOf(false) }
    Box {
        Row(Modifier.heightIn(min = 36.dp).clip(CircleShape).background(ink.group).clickable(role = Role.Button) { open = true }
            .padding(horizontal = 12.dp).testTag(tag), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(label, color = ink.text, fontSize = 14.sp, maxLines = 1)
            Glyph(G.ChevronDown, tint = ink.quiet, size = 13.dp)
        }
        Menu(open, { open = false }) {
            for ((name, choose) in choices) DropdownMenuItem(text = { Text(name, color = ink.text) }, onClick = { open = false; choose() })
        }
    }
}

/** A row of the list: a green dot for open, a purple one for closed, a hollow one for a program's draft. */
@Composable
private fun IssueRow(dot: Boolean?, title: String, second: String, labels: List<JSONObject>, tag: String, subject: Any? = null, press: () -> Unit) {
    val shape = if (subject == null) Modifier.clip(RoundedCornerShape(12.dp)) else Modifier.openBeside(subject)
    Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).then(shape).clickable(role = Role.Button, onClick = press)
        .padding(horizontal = 8.dp, vertical = 8.dp).testTag(tag), verticalAlignment = Alignment.Top) {
        Box(Modifier.padding(top = 4.dp).size(20.dp), contentAlignment = Alignment.Center) { IssueDot(dot) }
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(visibleText(title), color = ink.text, fontSize = 15.5.sp, lineHeight = 21.sp, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(second, color = ink.quiet, fontSize = 13.sp, lineHeight = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (labels.isNotEmpty()) Labels(labels)
        }
    }
}

private val CLOSED = Color(0xFFA371F7)

@Composable
private fun IssueDot(open: Boolean?) = when (open) {
    null -> Box(Modifier.size(10.dp).border(1.5.dp, ink.quiet, CircleShape))
    true -> Box(Modifier.size(10.dp).clip(CircleShape).background(ink.good))
    false -> Box(Modifier.size(10.dp).clip(CircleShape).background(CLOSED))
}

/** Labels in their own colours. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Labels(labels: List<JSONObject>) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        for (label in labels) {
            val colour = label.text("color", 6).toLongOrNull(16)?.takeIf { label.text("color", 6).length == 6 }?.let { Color(0xFF000000 or it) } ?: ink.quiet
            Row(Modifier.clip(CircleShape).background(colour.copy(alpha = .18f)).padding(horizontal = 8.dp, vertical = 2.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                Box(Modifier.size(7.dp).clip(CircleShape).background(colour))
                Text(visibleText(label.text("name", 100)), color = ink.text, fontSize = 12.sp, maxLines = 1)
            }
        }
    }
}

/** A new issue: Title and Description, then Make Issue. A program's draft says who drafted it, and can be thrown away. */
@Composable
private fun NewIssue(page: IssuesPage, form: IssueForm) {
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).imePadding().padding(horizontal = 18.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (form.draft != null) Text(t(R.string.issue_drafted, maker(form.by)), color = ink.warning, fontSize = 14.5.sp, lineHeight = 20.sp)
        Caption(t(R.string.issue_title_label))
        Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(ink.group).padding(horizontal = 14.dp, vertical = 12.dp)) {
            BasicTextField(form.title, Modifier.fillMaxWidth().testTag("issue-title"), lineLimits = TextFieldLineLimits.SingleLine,
                textStyle = TextStyle(color = ink.text, fontSize = 16.sp), cursorBrush = SolidColor(ink.tint),
                decorator = { field -> Box { if (form.title.text.isEmpty()) Text(t(R.string.issue_title_hint), color = ink.quiet, fontSize = 16.sp); field() } })
        }
        Caption(t(R.string.issue_body_label))
        Box(Modifier.fillMaxWidth().heightIn(min = 160.dp).clip(RoundedCornerShape(14.dp)).background(ink.group).padding(horizontal = 14.dp, vertical = 12.dp)) {
            BasicTextField(form.body, Modifier.fillMaxWidth().testTag("issue-body"), textStyle = TextStyle(color = ink.text, fontSize = 15.sp, lineHeight = 21.sp),
                cursorBrush = SolidColor(ink.tint),
                decorator = { field -> Box { if (form.body.text.isEmpty()) Text(t(R.string.issue_body_hint), color = ink.quiet, fontSize = 15.sp, lineHeight = 21.sp); field() } })
        }
        if (form.leaving) Text(t(R.string.issue_leave), color = ink.warning, fontSize = 14.sp, lineHeight = 19.sp)
        form.refused?.let { Text(saidSentences(it), color = ink.danger, fontSize = 14.sp, lineHeight = 19.sp) }
        Action(t(R.string.issue_make), Modifier.testTag("issue-make"), G.Send, enabled = form.title.text.isNotBlank(), busy = form.sending) { page.make() }
        if (form.draft != null) Action(t(R.string.issue_discard_draft), Modifier.testTag("issue-discard"), G.Trash, danger = true, enabled = !form.sending) { page.discard() }
    }
}

@Composable
private fun Caption(words: String) = Text(words, color = ink.quiet, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)

@Composable
internal fun IssueScreen(fleet: Fleet, page: IssuePage) {
    LaunchedEffect(page) { page.load() }
    val issue = page.issue
    val context = LocalContext.current
    fun open(url: String) = context.openOut(url)
    Column(Modifier.fillMaxSize().testTag("issue-page")) {
        Top("#${page.number}", visibleText(page.project.name), { Tool(G.ArrowLeft, t(R.string.back)) { fleet.back() } }) {
            Tool(G.RefreshCw, t(R.string.issues_refresh)) { page.load() }
            if (issue != null) Tool(G.ExternalLink, t(R.string.issue_github), Modifier.testTag("issue-github")) { open(issue.text("url", 600)) }
        }
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("issue-list"), contentPadding = PaddingValues(start = 18.dp, end = 18.dp, bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            page.words?.let { item("words") { Text(saidSentences(it), color = ink.warning, fontSize = 14.5.sp, lineHeight = 20.sp) } }
            if (issue == null) return@LazyColumn
            item("head") { IssueHead(page, issue) }
            item("acts") { IssueActs(page, issue) }
            item("body") {
                val body = issue.text("body", 60_000)
                if (body.isBlank()) Text(t(R.string.issue_no_description), color = ink.muted, fontSize = 15.sp)
                else ChatMarkdownView(ChatMarkdown.read(body), { open(it) }, Modifier.fillMaxWidth().testTag("issue-words"))
                Pictures((issue.opt("pictures") as? JSONArray), ::open)
            }
            val notes = (issue.opt("comments") as? JSONArray).objects(40)
            val earlier = issue.whole("earlier").toInt().coerceAtMost(99_999)
            if (notes.isNotEmpty() || earlier > 0) item("notes") {
                val total = notes.size + earlier
                Section(pluralStringResource(R.plurals.issue_comments, total, total))
                if (earlier > 0) Text(pluralStringResource(R.plurals.issue_comments_earlier, earlier, earlier), color = ink.quiet, fontSize = 14.sp,
                    lineHeight = 19.sp, modifier = Modifier.padding(horizontal = 6.dp))
            }
            val now = System.currentTimeMillis() / 1000
            items(notes.size, key = { "n/$it" }) { at ->
                val note = notes[at]
                Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(ink.card).padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(visibleText(note.text("author", 100)) + " · " + fromNow(note.whole("created"), now), color = ink.quiet, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                    ChatMarkdownView(ChatMarkdown.read(note.text("body", 60_000)), { open(it) })
                    Pictures(note.opt("pictures") as? JSONArray, ::open)
                }
            }
            item("comment") {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Box(Modifier.fillMaxWidth().heightIn(min = 88.dp).clip(RoundedCornerShape(14.dp)).background(ink.group).padding(horizontal = 14.dp, vertical = 12.dp)) {
                        BasicTextField(page.comment, Modifier.fillMaxWidth().testTag("issue-comment"), textStyle = TextStyle(color = ink.text, fontSize = 15.sp, lineHeight = 21.sp),
                            cursorBrush = SolidColor(ink.tint),
                            decorator = { field -> Box { if (page.comment.text.isEmpty()) Text(t(R.string.issue_write), color = ink.quiet, fontSize = 15.sp); field() } })
                    }
                    Action(t(R.string.issue_comment), Modifier.testTag("issue-send-comment"), G.Send, enabled = page.comment.text.isNotBlank() && !page.busy, secondary = true) {
                        page.act(R.string.issue_commented, "comment", page.comment.text.toString())
                    }
                }
            }
        }
    }
    if (page.labelling && issue != null) LabelSheet(page, issue)
}

/** Its title, "#41 · Open · opened 2 days ago by dana", its labels, who it is assigned to, its milestone, its workspace. */
@Composable
private fun IssueHead(page: IssuePage, issue: JSONObject) {
    val open = issue.text("state") == "open"
    val state = t(when {
        open -> R.string.issue_state_open
        issue.text("reason") == "not_planned" -> R.string.issue_state_not_planned
        else -> R.string.issue_state_closed
    })
    Column(Modifier.fillMaxWidth().padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(visibleText(issue.text("title", 600)), color = ink.text, fontSize = 19.sp, lineHeight = 25.sp, fontWeight = FontWeight.SemiBold)
        Row(verticalAlignment = Alignment.CenterVertically) {
            IssueDot(open)
            Spacer(Modifier.width(8.dp))
            Text(t(R.string.issue_facts, page.number, state, fromNow(issue.whole("created"), System.currentTimeMillis() / 1000), visibleText(issue.text("author", 100))),
                color = ink.muted, fontSize = 13.5.sp, lineHeight = 18.sp)
        }
        val labels = (issue.opt("labels") as? JSONArray).objects(30)
        if (labels.isNotEmpty()) Labels(labels)
        val assignees = (issue.opt("assignees") as? JSONArray)?.let { a -> (0 until minOf(a.length(), 20)).mapNotNull { a.opt(it) as? String } }.orEmpty()
        if (assignees.isNotEmpty()) Text(t(R.string.issue_assigned, visibleText(assignees.joinToString(", "))), color = ink.muted, fontSize = 13.5.sp)
        issue.text("milestone", 200).takeIf { it.isNotEmpty() }?.let { Text(t(R.string.issue_milestone, visibleText(it)), color = ink.muted, fontSize = 13.5.sp) }
        page.workspace?.let { Text(t(R.string.issue_worked_in, visibleText(it.name)), color = ink.muted, fontSize = 13.5.sp) }
    }
}

/** Start a Workspace (or Open Its Workspace and Start Another), Close or Reopen, Assign, Labels; what was done under them. */
@Composable
private fun IssueActs(page: IssuePage, issue: JSONObject) {
    val open = issue.text("state") == "open"
    val viewer = page.viewed?.text("viewer", 100).orEmpty()
    val assignees = (issue.opt("assignees") as? JSONArray)?.let { a -> (0 until minOf(a.length(), 20)).mapNotNull { a.opt(it) as? String } }.orEmpty()
    val ws = page.workspace
    var closing by remember { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (ws != null) {
            Action(t(R.string.issue_open_workspace), Modifier.testTag("issue-open-workspace"), G.FolderOpen) { page.project.host.projects.activate(page.fleet, ws) }
            Action(t(R.string.issue_start_another), Modifier.testTag("issue-start"), G.GitBranch, secondary = true) { page.start() }
        } else Action(t(R.string.issue_start), Modifier.testTag("issue-start"), G.GitBranch) { page.start() }
        @OptIn(ExperimentalLayoutApi::class)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (open) Box {
                Small(t(R.string.issue_close), "issue-close", !page.busy) { closing = true }
                Menu(closing, { closing = false }) {
                    DropdownMenuItem(text = { Text(t(R.string.issue_close_done), color = ink.text) }, modifier = Modifier.testTag("issue-close-done"),
                        onClick = { closing = false; page.act(R.string.issue_did_close, "close") })
                    DropdownMenuItem(text = { Text(t(R.string.issue_close_not_planned), color = ink.text) }, modifier = Modifier.testTag("issue-close-not-planned"),
                        onClick = { closing = false; page.act(R.string.issue_did_close, "close", "not-planned") })
                }
            } else Small(t(R.string.issue_reopen), "issue-reopen", !page.busy) { page.act(R.string.issue_did_reopen, "reopen") }
            if (viewer.isNotEmpty() && viewer in assignees) Small(t(R.string.issue_unassign), "issue-unassign", !page.busy) { page.act(R.string.issue_did_unassign, "unassign") }
            else Small(t(R.string.issue_assign), "issue-assign", !page.busy) { page.act(R.string.issue_did_assign, "assign") }
            Small(t(R.string.issue_labels), "issue-labels", !page.busy) { page.labelling = true }
        }
        page.did?.let { Text(it, color = ink.muted, fontSize = 14.sp, modifier = Modifier.testTag("issue-did")) }
    }
}

@Composable
private fun Small(label: String, tag: String, enabled: Boolean, press: () -> Unit) {
    Text(label, Modifier.heightIn(min = 40.dp).clip(CircleShape).background(ink.text.copy(alpha = .08f))
        .clickable(enabled = enabled, role = Role.Button, onClick = press).padding(horizontal = 14.dp, vertical = 10.dp).testTag(tag),
        color = if (enabled) ink.text else ink.quiet, fontSize = 14.5.sp, fontWeight = FontWeight.Medium)
}

/** The repository's labels, ticked where the issue has them: a tick adds one, another takes it away. */
@Composable
private fun LabelSheet(page: IssuePage, issue: JSONObject) {
    val has = (issue.opt("labels") as? JSONArray).objects(100).map { it.text("name", 100) }.toSet()
    val all = (page.viewed?.opt("labels") as? JSONArray).objects(200).filter { it.text("name", 100).isNotEmpty() }
    Sheet(t(R.string.issue_labels_title), { page.labelling = false }) {
        if (all.isEmpty()) Text(t(R.string.issue_no_labels), color = ink.muted, fontSize = 15.sp)
        for (label in all) {
            val name = label.text("name", 100)
            val on = name in has
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(10.dp))
                .clickable(enabled = !page.busy, role = Role.Checkbox) { page.act(R.string.issue_did_labels, "label", name, if (on) "off" else "on") }
                .semantics { contentDescription = name }.testTag("label-$name"), verticalAlignment = Alignment.CenterVertically) {
                Checkbox(on, null)
                Labels(listOf(label))
            }
        }
    }
}

/** The pictures an issue or a comment shows: each opens on GitHub, where it is kept; the phone fetches none. */
@Composable
private fun Pictures(list: JSONArray?, open: (String) -> Unit) {
    val urls = list?.let { a -> (0 until minOf(a.length(), 12)).mapNotNull { (a.opt(it) as? String)?.takeIf { url -> url.startsWith("https://") } } }.orEmpty()
    if (urls.isEmpty()) return
    @OptIn(ExperimentalLayoutApi::class)
    FlowRow(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (url in urls) Row(Modifier.heightIn(min = 36.dp).clip(RoundedCornerShape(10.dp)).background(ink.layer).clickable(role = Role.Button) { open(url) }
            .padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Glyph(G.Image, tint = ink.muted, size = 16.dp)
            Text(t(R.string.issue_picture), color = ink.text, fontSize = 13.5.sp)
        }
    }
}
