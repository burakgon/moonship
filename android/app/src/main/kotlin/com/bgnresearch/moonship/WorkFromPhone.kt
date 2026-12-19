package com.bgnresearch.moonship

import android.content.ClipData
import android.content.ClipboardManager
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** The computer's words where it refused, else this phone's for what went wrong. */
internal fun Computer.wordsOf(error: Exception): String =
    (error as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail ?: app.getString(error.failure().message())

/** What a press hands an agent goes into the field of the workspace's agent, to be read before it is sent: a chat's field
 * (after what is written there), or its prompt in a Terminal without Return. Where no agent is, it is copied. */
internal fun handToAgent(fleet: Fleet, host: Computer, ws: WorkspaceInfo, text: String) {
    if (text.isBlank()) return
    val ids = ws.terminals.filter { id -> host.sessions[id]?.let { !it.closing && !it.ended } == true }
    val chat = ids.firstOrNull { it in host.sidebar.chats }?.let { id -> host.chat(id)?.let { id to it } }
    val talk = ids.firstOrNull { it in host.sidebar.talks }
    val agent = talk ?: ids.firstOrNull { id -> host.sessions[id]?.facts?.let { AgentProgram.told(it.app, it.program) } != null }
    fun into(room: ChatRoom) = room.write(if (room.draft.isBlank()) text else room.draft.trimEnd() + "\n\n" + text)
    when {
        chat != null -> { into(chat.second); fleet.show(host, chat.first) }
        agent != null -> {
            val session = host.sessions[agent] ?: return
            val room = if (session.talk.chat) host.talk(agent) else null
            fleet.show(host, agent)
            if (room != null) into(room) else session.paste(text)
        }
        else -> {
            host.app.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText("Moonship", text))
            fleet.notice = R.string.hand_copied
        }
    }
}

/** A project's actions from a phone (part `actions`, 0.29): each with how it stands in this workspace, Run, Stop and its
 * Terminal; one of the repository's that runs by itself waits for Allow, asked in its own words. */
@Composable
internal fun ActionsSheet(fleet: Fleet, host: Computer, ws: WorkspaceInfo, dismiss: () -> Unit) {
    var list by remember { mutableStateOf<List<JSONObject>?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    var allowing by remember { mutableStateOf<JSONObject?>(null) }
    var changed by remember { mutableStateOf(false) }
    var reading by remember { mutableStateOf(0) }
    val folder = ws.folder
    LaunchedEffect(reading) {
        try {
            val answer = ProjectDirectory(host::request).answer("actions", folder)
            list = (answer.opt("actions") as? JSONArray).objects(60).filter { it.text("id").isNotEmpty() && it.text("name").isNotEmpty() }
            problem = if (answer.optBoolean("broken")) host.app.getString(R.string.actions_broken) else null
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            problem = host.wordsOf(error)
        }
    }
    fun run(action: JSONObject) {
        host.scope.launch {
            try {
                val answer = ProjectDirectory(host::request).answer("actions", folder, "run", action.text("id"))
                val terminal = answer.whole("terminal").coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
                // It runs: the sheet goes, and the phone goes to its tab as soon as the computer lists it, or says where it runs.
                dismiss()
                fleet.show(host)
                if (terminal > 0) host.selectOpened(terminal, unseen = R.string.action_runs_elsewhere)
                else host.notice = R.string.action_runs_elsewhere
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                problem = host.wordsOf(error)
            }
        }
    }
    Sheet(t(R.string.actions_title), dismiss) {
        problem?.let { Text(said(it), color = ink.warning, fontSize = 14.5.sp, lineHeight = 19.sp) }
        val actions = list
        if (actions == null && problem == null) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (actions != null && actions.isEmpty()) Text(t(R.string.actions_none), color = ink.muted, fontSize = 15.sp, lineHeight = 20.sp)
        for (action in actions.orEmpty()) {
            val id = action.text("id")
            // Its newest tab in this workspace tells how it stands.
            val tab = ws.terminals.mapNotNull(host.sessions::get).filter { it.facts.program == "action:$id" && !it.closing }.maxByOrNull { it.id }
            val running = tab != null && tab.facts.exitStatus == null
            val code = tab?.facts?.exitCode
            val waits = action.text("source") == "repository" && action.text("when").isNotEmpty() && !action.optBoolean("on")
            Column(Modifier.fillMaxWidth().padding(vertical = 4.dp).testTag("action-$id")) {
                Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) {
                        if (running) WorkSign(size = 17.dp) else Glyph(actionGlyph(action.text("icon")),
                            tint = if (code != null && code != 0) ink.danger else ink.muted, size = 18.dp)
                    }
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(visibleText(action.text("name")), color = ink.text, fontSize = 16.sp, fontWeight = FontWeight.Medium, maxLines = 1,
                            overflow = TextOverflow.Ellipsis)
                        val state = when {
                            running -> t(R.string.action_running)
                            code != null && code != 0 -> t(R.string.action_ended, code)
                            else -> visibleText(action.text("command", 200))
                        }
                        Text(state, color = if (code != null && code != 0 && !running) ink.danger else ink.muted, fontSize = 13.5.sp,
                            fontFamily = if (running || code != null && code != 0) null else FontFamily.Monospace, maxLines = 1,
                            overflow = TextOverflow.Ellipsis)
                    }
                    if (tab != null) Tool(G.SquareTerminal, t(R.string.action_terminal), Modifier.testTag("action-terminal-$id")) {
                        dismiss(); fleet.show(host, tab.id)
                    }
                    if (running) Tool(G.CircleStop, t(R.string.action_stop), Modifier.testTag("action-stop-$id")) {
                        tab?.write(byteArrayOf(3))
                    } else Tool(G.Play, t(R.string.action_run), Modifier.testTag("action-run-$id")) { run(action) }
                }
                if (waits) Row(Modifier.fillMaxWidth().padding(start = 36.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(t(R.string.action_waits), Modifier.weight(1f), color = ink.warning, fontSize = 13.5.sp, lineHeight = 18.sp)
                    TextButton({ changed = false; allowing = action }, Modifier.testTag("action-allow-$id")) { Text(t(R.string.action_allow)) }
                }
            }
        }
    }
    allowing?.let { action ->
        val name = visibleText(action.text("name"))
        val moment = t(if (action.text("when") == "deleting") R.string.action_when_deleting else R.string.action_when_made)
        AlertDialog(onDismissRequest = { allowing = null },
            title = { Text(t(R.string.action_allow_title, name)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (changed) Text(t(R.string.action_changed, name), color = ink.warning)
                    Text(t(R.string.action_allow_line, moment))
                    Text(visibleText(action.text("command", 16_384)), Modifier.clip(RoundedCornerShape(8.dp)).background(ink.layer).padding(10.dp),
                        fontFamily = FontFamily.Monospace, fontSize = 13.sp, maxLines = 12, overflow = TextOverflow.Ellipsis)
                }
            },
            confirmButton = { TextButton({
                // As it was shown: where its file changed since, nothing is allowed and the sheet shows it as it is now.
                val shown = action.text("command", 16_384)
                host.scope.launch {
                    try {
                        val api = ProjectDirectory(host::request)
                        val now = (api.answer("actions", folder).opt("actions") as? JSONArray).objects(60).firstOrNull { it.text("id") == action.text("id") }
                        if (now == null || now.text("command", 16_384) != shown) {
                            changed = true
                            allowing = now
                            reading++
                            return@launch
                        }
                        api.answer("actions", folder, "allow", action.text("name"))
                        allowing = null
                        reading++
                    } catch (cancelled: CancellationException) {
                        throw cancelled
                    } catch (error: Exception) {
                        allowing = null
                        problem = host.wordsOf(error)
                    }
                }
            }, Modifier.testTag("action-allow-confirm")) { Text(t(R.string.action_allow)) } },
            dismissButton = { TextButton({ allowing = null }) { Text(t(R.string.cancel)) } })
    }
}

private fun actionGlyph(icon: String) = when (icon) {
    "test" -> G.ListChecks
    "lint" -> G.TextSearch
    "build" -> G.SquareTerminal
    "configure" -> G.SlidersHorizontal
    "debug" -> G.Crosshair
    else -> G.Play
}

/** A workspace's pull request on the phone (part `pr`, 0.29): `pull-page` reads it, `pull-log` a failed check's log,
 * `pull-ask` what goes to the agent, `pull-do` reruns, resolves a thread and merges, `pull-watch` opens or closes the eye. */
internal class PullPage(val host: Computer, val ws: WorkspaceInfo, private val number: Long? = null) : TaskPanel() {
    var pull by mutableStateOf<JSONObject?>(null)
        private set
    var read by mutableStateOf(false)
        private set
    var untold by mutableStateOf("")
        private set
    var outside by mutableStateOf(0L)
        private set
    var words by mutableStateOf<String?>(null)
    /** What was done, in the quiet ink: "The checks run again.", "Handed to the agent." */
    var told by mutableStateOf<String?>(null)
        private set
    /** Whether the computer tells the agent of failed checks and new comments by itself; null from a computer that cannot. */
    var watch by mutableStateOf<Boolean?>(null)
        private set
    /** The eye as it was just turned, until the page is read again. */
    var watching by mutableStateOf<Boolean?>(null)
        private set
    val logs = mutableStateMapOf<String, JSONObject>()
    var merging by mutableStateOf(false)
    private val api = ProjectDirectory(host::request)
    private val id get() = ws.id
    val shown get() = pull?.whole("number")?.takeIf { it > 0 }

    fun load() = act { refresh() }

    private suspend fun refresh() {
        take(api.answer(*listOfNotNull("pull-page", id, (shown ?: number)?.toString()).toTypedArray()))
    }

    /** What a `pull-page` answer says, shown; also for the pictures, which give it a page as a computer tells one. */
    @androidx.annotation.VisibleForTesting
    internal fun take(answer: JSONObject) {
        words = null
        pull = answer.optJSONObject("pull")
        untold = answer.text("untold", 1000)
        outside = answer.whole("outside")
        watch = answer.opt("watch") as? Boolean
        read = true
    }

    private fun act(work: suspend () -> Unit) = run({ words = host.wordsOf(it); read = true }) { words = null; told = null; work() }

    fun rerun(failed: Boolean) = act {
        val n = shown ?: return@act
        pull = api.answer("pull-do", id, n.toString(), "rerun", if (failed) "failed" else "all").optJSONObject("pull") ?: pull
        told = host.app.getString(R.string.pull_rerun_done)
    }

    /** Marks a review thread answered on GitHub. */
    fun resolve(thread: String) = act {
        val n = shown ?: return@act
        if (thread.isEmpty()) return@act
        pull = api.answer("pull-do", id, n.toString(), "resolve", thread).optJSONObject("pull") ?: pull
    }

    /** Opens or closes the eye: the computer then tells the workspace's agent of failed checks, new comments and a conflict
     * by itself, once for each change. */
    fun watch(on: Boolean) = act {
        watching = on
        try {
            api.answer("pull-watch", id, if (on) "on" else "off")
            refresh()
        } finally {
            watching = null
        }
    }

    fun merge(method: String) = act {
        val page = pull ?: return@act
        val n = shown ?: return@act
        merging = false
        pull = api.answer("pull-do", id, n.toString(), "merge", method, page.text("head")).optJSONObject("pull") ?: pull
    }

    fun log(job: String) {
        if (job in logs) return
        scope.launch {
            try {
                logs[job] = api.answer("pull-log", id, job)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                logs[job] = JSONObject().put("error", host.wordsOf(error))
            }
        }
    }

    fun hand(fleet: Fleet, vararg what: String) = act {
        val n = shown ?: return@act
        val text = api.answer("pull-ask", id, n.toString(), *what).text("text", 200_000)
        // A computer that put it into the agent's field itself says no text.
        if (text.isBlank()) told = host.app.getString(R.string.pull_handed) else handToAgent(fleet, host, ws, text)
    }
}

@Composable
internal fun PullScreen(fleet: Fleet, page: PullPage) {
    LaunchedEffect(page) { page.load() }
    val pull = page.pull
    val uri = LocalUriHandler.current
    Column(Modifier.fillMaxSize().testTag("pull-page")) {
        Top(page.shown?.let { "#$it" } ?: t(R.string.pull_title), visibleText(page.ws.name),
            if (LocalAsTab.current) null else ({ Tool(G.ArrowLeft, t(R.string.back)) { fleet.back() } })) {
            Tool(G.RefreshCw, t(R.string.pull_refresh), Modifier.testTag("pull-refresh")) { page.load() }
            if (pull != null) Tool(G.ExternalLink, t(R.string.pull_github)) { try { uri.openUri(pull.text("url")) } catch (_: Exception) {} }
        }
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("pull-list"), contentPadding = PaddingValues(start = 18.dp, end = 18.dp, bottom = 28.dp)) {
            page.words?.let { words -> item("words") { Text(said(words), Modifier.padding(vertical = 8.dp), color = ink.warning, fontSize = 15.sp, lineHeight = 20.sp) } }
            page.told?.let { told -> item("told") { Text(told, Modifier.padding(vertical = 8.dp).testTag("pull-told"), color = ink.muted, fontSize = 15.sp, lineHeight = 20.sp) } }
            if (pull == null) {
                if (page.read && page.words == null) item("none") { Text(t(R.string.pull_none), Modifier.padding(vertical = 24.dp), color = ink.muted, fontSize = 15.sp) }
                return@LazyColumn
            }
            item("head") { PullHead(pull) }
            item("stands") { Stands(fleet, page, pull) }
            val watch = page.watch
            if (watch != null && pull.text("state") in setOf("open", "draft")) item("watch") {
                Box(Modifier.fillMaxWidth().padding(top = 10.dp).clip(RoundedCornerShape(14.dp)).background(ink.card)) {
                    Toggle(t(R.string.pull_watch), page.watching ?: watch, Modifier.testTag("pull-watch"), subtitle = t(R.string.pull_watch_line),
                        icon = G.Eye, enabled = page.watching == null && !page.busy) { page.watch(it) }
                }
            }
            if (page.untold.isNotEmpty() || page.outside > 0) item("untold") {
                Column(Modifier.fillMaxWidth().padding(vertical = 6.dp).clip(RoundedCornerShape(12.dp)).background(ink.layer).padding(12.dp)) {
                    if (page.untold.isNotEmpty()) Text(said(page.untold), color = ink.text, fontSize = 14.5.sp, lineHeight = 19.sp)
                    if (page.outside > 0) Text(pluralStringResource(R.plurals.pull_outside, page.outside.toInt().coerceAtMost(9999), page.outside.toInt().coerceAtMost(9999)), color = ink.muted, fontSize = 13.5.sp, lineHeight = 18.sp)
                    TextButton({ page.hand(fleet, "news") }, Modifier.testTag("pull-hand-news")) { Text(t(R.string.pull_hand)) }
                }
            }
            val checks = (pull.opt("checks") as? JSONArray).objects(200)
            if (checks.isEmpty()) item("checks") {
                Column(Modifier.fillMaxWidth().padding(top = 16.dp, bottom = 4.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(t(R.string.pull_checks), color = ink.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                    Text(t(R.string.pull_no_checks), Modifier.testTag("pull-no-checks"), color = ink.muted, fontSize = 15.sp)
                }
            } else {
                item("checks") {
                    Row(Modifier.fillMaxWidth().padding(top = 16.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(t(when (pull.text("checks_state")) {
                            "failing" -> R.string.ship_checks_failing
                            "running" -> R.string.ship_checks_running
                            "passing" -> R.string.pull_checks_passed
                            else -> R.string.pull_checks
                        }), Modifier.weight(1f), color = ink.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                        if (pull.optBoolean("write")) {
                            if (checks.any { it.text("state") == "failing" || it.text("state") == "cancelled" })
                                TextButton({ page.rerun(true) }, Modifier.testTag("pull-rerun-failed")) { Text(t(R.string.pull_rerun_failed)) }
                            TextButton({ page.rerun(false) }, Modifier.testTag("pull-rerun-all")) { Text(t(R.string.pull_rerun_all)) }
                        }
                    }
                }
                for ((at, check) in checks.withIndex()) item("check/$at") { CheckRow(page, check) }
                if (checks.any { it.text("state") == "failing" }) item("hand-checks") {
                    TextButton({ page.hand(fleet, "checks") }, Modifier.testTag("pull-hand-checks")) { Text(t(R.string.pull_fix_checks)) }
                }
            }
            val threads = (pull.opt("threads") as? JSONArray).objects(200).filter { !it.optBoolean("resolved") }
            if (threads.isNotEmpty()) {
                item("threads") {
                    Row(Modifier.fillMaxWidth().padding(top = 16.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(t(R.string.pull_threads, threads.size), Modifier.weight(1f), color = ink.quiet, fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold)
                        TextButton({ page.hand(fleet, "review") }, Modifier.testTag("pull-hand-review")) { Text(t(R.string.pull_answer_review)) }
                    }
                }
                for ((at, thread) in threads.withIndex()) item("thread/$at") { ThreadCard(fleet, page, thread) }
            }
            // What was said of the whole: each review and comment with who wrote it, as the window's "On the whole".
            val whole = (pull.opt("comments") as? JSONArray).objects(100)
                .filter { it.text("body", 20_000).isNotBlank() || it.text("kind", 20).let { kind -> kind.isNotEmpty() && kind != "comment" } }.takeLast(30)
            if (whole.isNotEmpty()) {
                item("said") {
                    Text(t(R.string.pull_said), Modifier.padding(top = 16.dp, bottom = 4.dp), color = ink.quiet, fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold)
                }
                for ((at, comment) in whole.withIndex()) item("said/$at") { SaidRow(pull, comment) }
            }
            val reviewers = (pull.opt("reviewers") as? JSONArray).objects(50)
            if (reviewers.isNotEmpty()) item("reviewers") {
                Column(Modifier.padding(top = 16.dp)) {
                    Text(t(R.string.pull_reviewers), color = ink.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                    for (reviewer in reviewers) Row(Modifier.fillMaxWidth().heightIn(min = 36.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(visibleText(reviewer.text("name", 100)), Modifier.weight(1f), color = ink.text, fontSize = 15.sp, maxLines = 1)
                        Text(reviewWords(reviewer.text("state")), color = ink.muted, fontSize = 14.sp)
                    }
                }
            }
        }
    }
    if (page.merging && pull != null) MergeQuestion(page, pull)
}

@Composable
private fun PullHead(pull: JSONObject) {
    val state = pull.text("state")
    val tone = when (state) {
        "merged" -> androidx.compose.ui.graphics.Color(0xFFA371F7)
        "closed" -> ink.danger
        "draft" -> ink.muted
        else -> ink.good
    }
    Column(Modifier.fillMaxWidth().padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(visibleText(pull.text("title", 600)), color = ink.text, fontSize = 19.sp, lineHeight = 25.sp, fontWeight = FontWeight.SemiBold)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(t(when (state) { "merged" -> R.string.ship_merged; "closed" -> R.string.ship_closed; "draft" -> R.string.ship_draft
                else -> R.string.ship_open_state }), Modifier.clip(CircleShape).background(tone.copy(alpha = .16f)).padding(horizontal = 9.dp, vertical = 2.dp),
                color = tone, fontSize = 13.sp, fontWeight = FontWeight.Medium)
            Text(visibleText(pull.text("branch", 200)) + " → " + visibleText(pull.text("base", 200)), Modifier.weight(1f, false), color = ink.muted,
                fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        }
        Text(t(R.string.pull_size, pull.whole("added"), pull.whole("removed"), pull.whole("files").coerceAtMost(Int.MAX_VALUE.toLong()).toInt().let { pluralStringResource(R.plurals.file_count, it, it) }) + " · " + visibleText(pull.text("author", 100)),
            color = ink.quiet, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A review or a comment on the whole: who wrote it ("(you)" for the one who reads it on GitHub), what the review said, and
 * its words. */
@Composable
private fun SaidRow(pull: JSONObject, comment: JSONObject) {
    val author = visibleText(comment.text("author", 100))
    val viewer = pull.text("viewer", 100)
    val (kind, tone) = when (comment.text("kind", 20)) {
        "approved" -> t(R.string.review_approved) to ink.good
        "changes" -> t(R.string.review_changes) to ink.danger
        "dismissed" -> t(R.string.review_dismissed) to ink.quiet
        else -> null to ink.quiet
    }
    val body = comment.text("body", 20_000).trim()
    Column(Modifier.fillMaxWidth().padding(vertical = 6.dp).semantics(mergeDescendants = true) {}.testTag("pull-said"),
        verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(if (viewer.isNotEmpty() && comment.text("author", 100) == viewer) t(R.string.pull_you, author) else author,
                Modifier.weight(1f, false), color = ink.text, fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold, maxLines = 1,
                overflow = TextOverflow.Ellipsis)
            if (kind != null) Text(kind, Modifier.clip(RoundedCornerShape(5.dp)).background(tone.copy(alpha = .14f))
                .padding(horizontal = 6.dp, vertical = 1.dp), color = tone, fontSize = 12.5.sp, fontWeight = FontWeight.Medium, maxLines = 1)
        }
        if (body.isNotEmpty()) Text(visibleText(body), color = ink.muted, fontSize = 14.5.sp, lineHeight = 20.sp, maxLines = 8,
            overflow = TextOverflow.Ellipsis)
    }
}

/** One sentence on where it stands, and its one next step beside it: Merge with its question, or Resolve the Conflicts.
 * A merge the repository still blocks, or one with failing checks, is offered quieter, as the window's: GitHub says no
 * where it will not, and the page shows its words. */
@Composable
private fun Stands(fleet: Fleet, page: PullPage, pull: JSONObject) {
    val state = pull.text("state")
    val conflicts = pull.text("mergeable") == "no"
    val blocked = pull.text("blocked", 400)
    val checks = pull.text("checks_state")
    val sentence = when {
        state == "merged" -> t(R.string.pull_stands_merged)
        state == "closed" -> t(R.string.pull_stands_closed)
        conflicts -> t(R.string.pull_stands_conflicts, pull.text("base", 200))
        blocked.isNotEmpty() -> blocked
        checks == "failing" -> {
            // As the window counts them: skipped, neutral and cancelled ones are not.
            val counted = (pull.opt("checks") as? JSONArray).objects(200).filter { it.text("state") !in setOf("skipped", "neutral", "cancelled") }
            t(R.string.pull_stands_failing, counted.count { it.text("state") == "failing" }, counted.size)
        }
        checks == "running" -> t(R.string.pull_stands_running)
        state == "draft" -> t(R.string.pull_stands_draft)
        else -> t(R.string.pull_stands_ready)
    }
    val methods = (pull.opt("methods") as? JSONArray)?.let { list -> (0 until minOf(list.length(), 3)).mapNotNull { list.opt(it) as? String } }.orEmpty()
    Column(Modifier.fillMaxWidth().padding(top = 14.dp).clip(RoundedCornerShape(14.dp)).background(ink.card).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(said(sentence), color = ink.text, fontSize = 15.sp, lineHeight = 20.sp)
        when {
            conflicts && state == "open" -> Action(t(R.string.pull_resolve), Modifier.testTag("pull-hand-conflicts"), G.Bot, secondary = true) {
                page.hand(fleet, "conflicts")
            }
            state == "open" && pull.optBoolean("write") && methods.isNotEmpty() ->
                Action(t(mergeWords(methods.first())), Modifier.testTag("pull-merge"), G.GitPullRequest, busy = page.busy,
                    secondary = blocked.isNotEmpty() || checks == "failing" || checks == "running") { page.merging = true }
        }
    }
}

private fun mergeWords(method: String) = when (method) {
    "squash" -> R.string.pull_squash
    "rebase" -> R.string.pull_rebase
    else -> R.string.pull_merge
}

/** A merge asks first, with what it does and the repository's other ways. */
@Composable
private fun MergeQuestion(page: PullPage, pull: JSONObject) {
    val methods = (pull.opt("methods") as? JSONArray)?.let { list -> (0 until minOf(list.length(), 3)).mapNotNull { list.opt(it) as? String } }.orEmpty()
    var method by remember { mutableStateOf(methods.firstOrNull() ?: "merge") }
    AlertDialog(onDismissRequest = { page.merging = false },
        title = { Text(t(R.string.pull_merge_title, pull.whole("number"), pull.text("base", 200))) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                val files = pull.whole("files").coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
                Text(t(R.string.pull_merge_line, pull.whole("number"), visibleText(pull.text("base", 200)),
                    visibleText(pull.text("host", 40)).ifEmpty { "GitHub" }, pluralStringResource(R.plurals.file_count, files, files),
                    pull.whole("added"), pull.whole("removed")), color = ink.muted)
                if (methods.size > 1) for (one in methods) Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(8.dp))
                    .clickable(role = Role.RadioButton) { method = one }.testTag("merge-$one"), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) { if (method == one) Glyph(G.Check, tint = ink.tint, size = 18.dp) }
                    Spacer(Modifier.width(8.dp))
                    Text(t(mergeWords(one)), color = ink.text, fontSize = 15.sp)
                }
            }
        },
        confirmButton = { TextButton({ page.merge(method) }, Modifier.testTag("pull-merge-confirm")) { Text(t(mergeWords(method))) } },
        dismissButton = { TextButton({ page.merging = false }) { Text(t(R.string.cancel)) } })
}

@Composable
private fun reviewWords(state: String) = t(when (state) {
    "approved" -> R.string.review_approved
    "changes" -> R.string.review_changes
    "commented" -> R.string.review_commented
    "dismissed" -> R.string.review_dismissed
    else -> R.string.review_requested
})

/** A check with its state, Required and its time; a failed one opens the step it failed at, its notes and the end of its log. */
@Composable
private fun CheckRow(page: PullPage, check: JSONObject) {
    val state = check.text("state")
    val job = check.text("job", 64)
    var open by remember(job) { mutableStateOf(false) }
    val failed = state == "failing"
    val (glyph, tint) = when (state) {
        "failing" -> G.CircleExclamationPoint to ink.danger
        "passing" -> G.CircleCheck to ink.good
        "running" -> null to ink.warning
        "approval" -> G.Hand to ink.warning
        else -> G.Circle to ink.quiet
    }
    val stateWords = t(when (state) {
        "failing" -> R.string.check_failing
        "passing" -> R.string.check_passing
        "running" -> R.string.check_running
        "approval" -> R.string.check_approval
        "waiting" -> R.string.check_waiting
        "skipped" -> R.string.check_skipped
        "cancelled" -> R.string.check_cancelled
        else -> R.string.check_neutral
    })
    Column(Modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(8.dp))
            .clickable(enabled = failed && job.isNotEmpty(), role = Role.Button) { open = !open; if (open) page.log(job) }
            .semantics(mergeDescendants = true) { contentDescription = check.text("name", 200) + ", " + stateWords }
            .testTag("check-${check.text("name", 80)}"), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(22.dp), contentAlignment = Alignment.Center) {
                if (glyph == null) WorkSign(size = 15.dp) else Glyph(glyph, tint = tint, size = 16.dp)
            }
            Spacer(Modifier.width(10.dp))
            Text(visibleText(check.text("name", 200)), Modifier.weight(1f), color = ink.text, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (check.optBoolean("required")) Text(t(R.string.check_required), Modifier.padding(start = 6.dp), color = ink.quiet, fontSize = 12.5.sp)
            val seconds = check.whole("seconds")
            if (seconds > 0) Text(if (seconds >= 60) "${seconds / 60}m ${seconds % 60}s" else "${seconds}s", Modifier.padding(start = 8.dp),
                color = ink.quiet, fontSize = 12.5.sp)
            if (failed && job.isNotEmpty()) Glyph(if (open) G.ChevronDown else G.ChevronRight, Modifier.padding(start = 6.dp), tint = ink.quiet, size = 13.dp)
        }
        if (open) {
            val log = page.logs[job]
            if (log == null) LinearProgressIndicator(Modifier.fillMaxWidth().padding(vertical = 6.dp))
            else FailedLog(log)
        }
    }
}

@Composable
private fun FailedLog(log: JSONObject) {
    val context = androidx.compose.ui.platform.LocalContext.current
    Column(Modifier.fillMaxWidth().padding(start = 32.dp, bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        log.text("error", 600).takeIf { it.isNotEmpty() }?.let { Text(said(it), color = ink.warning, fontSize = 14.sp) }
        log.text("step", 300).takeIf { it.isNotEmpty() }?.let { Text(t(R.string.check_step, visibleText(it)), color = ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium) }
        for (note in (log.opt("annotations") as? JSONArray).objects(30)) {
            Text(visibleText(note.text("path", 300)) + ":" + note.whole("line") + "  " + visibleText(note.text("message", 1000)),
                color = if (note.text("level") == "failure") ink.danger else ink.muted, fontSize = 13.sp, lineHeight = 17.sp)
        }
        val text = log.text("log", 200_000)
        if (text.isNotEmpty()) {
            SelectionContainer {
                Text(visibleText(text.lines().takeLast(80).joinToString("\n")), Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp))
                    .background(ink.layer).horizontalScroll(rememberScrollState()).padding(10.dp).testTag("check-log"),
                    fontFamily = FontFamily.Monospace, fontSize = 12.sp, lineHeight = 16.sp, softWrap = false, color = ink.text)
            }
            TextButton({
                context.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText("log", text))
            }) { Text(t(R.string.copy)) }
        }
    }
}

/** A review thread: its file and line, what each said, and the hand that gives it to the agent. */
@Composable
private fun ThreadCard(fleet: Fleet, page: PullPage, thread: JSONObject) {
    Column(Modifier.fillMaxWidth().padding(vertical = 5.dp).clip(RoundedCornerShape(12.dp)).background(ink.card).padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(visibleText(thread.text("path", 400)) + (thread.whole("line").takeIf { it > 0 }?.let { ":$it" } ?: ""), Modifier.weight(1f),
                color = ink.muted, fontSize = 13.sp, fontFamily = FontFamily.Monospace, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
            Tool(G.Bot, t(R.string.pull_hand), Modifier.testTag("thread-hand")) { page.hand(fleet, "thread", thread.text("id", 200)) }
        }
        if (thread.optBoolean("outdated")) Text(t(R.string.thread_outdated), color = ink.quiet, fontSize = 12.5.sp)
        for (comment in (thread.opt("comments") as? JSONArray).objects(40)) {
            Text(visibleText(comment.text("author", 100)), color = ink.text, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold)
            Text(said(comment.text("body", 8000)), color = ink.text, fontSize = 14.5.sp, lineHeight = 20.sp, maxLines = 12, overflow = TextOverflow.Ellipsis)
        }
        val id = thread.text("id", 200)
        if (page.pull?.optBoolean("write") == true && id.isNotEmpty()) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            TextButton({ page.resolve(id) }, Modifier.testTag("thread-resolve"), enabled = !page.busy) { Text(t(R.string.pull_resolve_thread)) }
        }
    }
    HorizontalDivider(color = androidx.compose.ui.graphics.Color.Transparent)
}
