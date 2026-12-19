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
import androidx.compose.ui.semantics.selected
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.foundation.layout.imePadding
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
    (error as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail
        // A request of a later Moonship that this computer's does not know (0.31) says what to do, never its bare refusal.
        ?.let { if (it == "Unknown Projects command.") app.getString(R.string.git_update_there) else it }
        ?: app.getString(error.failure().message())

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
    /** 0.31: the tab shown (conversation, files, checks, commits), and what `pull-more` tells (files, commits, the reader's). */
    var tab by mutableStateOf("conversation")
    var more by mutableStateOf<JSONObject?>(null)
        private set
    /** `pull-more` is asked and not answered yet. */
    var readingMore by mutableStateOf(false)
        private set
    /** Why `pull-more` was not had: an older computer's words. */
    var moreWords by mutableStateOf<String?>(null)
        private set
    var hideViewed by mutableStateOf(false)
    /** What is typed under each thread, and for the whole request; kept while the page is. */
    val replies = mutableStateMapOf<String, String>()
    var comment by mutableStateOf("")
    /** The sheet open over the page: review (with its kind), request, edit, close, or a line of a file. */
    var asking by mutableStateOf<String?>(null)
    var linePath by mutableStateOf<String?>(null)
    private val api = ProjectDirectory(host::request)
    private val id get() = ws.id
    val shown get() = pull?.whole("number")?.takeIf { it > 0 }

    fun load() = act { refresh() }

    private suspend fun refresh() {
        take(api.answer(*listOfNotNull("pull-page", id, (shown ?: number)?.toString()).toTypedArray()))
        readMore()
    }

    /** The files with what the reader viewed, the commits and the reader's own: asked after the page, quietly. */
    fun readMore() {
        val n = shown ?: return
        scope.launch {
            readingMore = true
            try {
                more = api.answer("pull-more", id, n.toString())
                moreWords = null
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                moreWords = host.wordsOf(error)
            } finally {
                readingMore = false
            }
        }
    }

    private suspend fun doing(vararg words: String) {
        val n = shown ?: return
        pull = api.answer("pull-do", id, n.toString(), *words).optJSONObject("pull") ?: pull
    }

    /** An answer under a thread, sent; the field empties. */
    fun reply(thread: String, text: String) = act {
        if (thread.isEmpty() || text.isBlank()) return@act
        doing("reply", thread, text)
        replies.remove(thread)
    }

    /** A comment on the whole request. */
    fun comment(text: String) = act {
        if (text.isBlank()) return@act
        doing("comment", text)
        comment = ""
    }

    /** Review: approve, comment or request-changes, with the line comments added before it. */
    fun review(kind: String, text: String) = act {
        doing("review", kind, text)
        asking = null
        readMore()
    }

    fun request(login: String) = act {
        if (login.isBlank()) return@act
        doing("request", login.trim().removePrefix("@"))
        asking = null
    }

    fun ready(on: Boolean) = act { doing(if (on) "ready" else "draft") }

    fun close(on: Boolean) = act {
        doing(if (on) "close" else "reopen")
        asking = null
    }

    fun edit(title: String, body: String) = act {
        doing("edit", title, body)
        asking = null
    }

    fun viewed(path: String, on: Boolean) = act {
        doing("viewed", path, if (on) "on" else "off")
        readMore()
    }

    /** A comment on a line of a file: into the review to come ([add]), or alone at once. */
    fun line(path: String, line: Long, add: Boolean, text: String) = act {
        if (text.isBlank() || line <= 0) return@act
        doing("line", path, line.toString(), "right", if (add) "add" else "now", text)
        linePath = null
        readMore()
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
        // 0.31: GitHub answers through the computer, and slowly at times: after four seconds the page says it still reads.
        if (slow(page.busy)) Text(t(R.string.pull_still_reading), Modifier.padding(horizontal = 18.dp, vertical = 6.dp).testTag("pull-still-reading"),
            color = ink.muted, fontSize = 14.sp)
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("pull-list"), contentPadding = PaddingValues(start = 18.dp, end = 18.dp, bottom = 28.dp)) {
            page.words?.let { words -> item("words") { Text(said(words), Modifier.padding(vertical = 8.dp), color = ink.warning, fontSize = 15.sp, lineHeight = 20.sp) } }
            page.told?.let { told -> item("told") { Text(told, Modifier.padding(vertical = 8.dp).testTag("pull-told"), color = ink.muted, fontSize = 15.sp, lineHeight = 20.sp) } }
            if (pull == null) {
                if (page.read && page.words == null) item("none") { Text(t(R.string.pull_none), Modifier.padding(vertical = 24.dp), color = ink.muted, fontSize = 15.sp) }
                return@LazyColumn
            }
            item("head") { PullHead(pull) }
            // 0.31: four tabs, as the window's page and T3 Code's on the phone have them.
            item("tabs") { PullTabs(page, pull) }
            when (page.tab) {
                "files" -> filesTab(page)
                "checks" -> checksTab(fleet, page, pull)
                "commits" -> commitsTab(page)
                else -> conversationTab(fleet, page, pull)
            }
        }
        if (pull != null && page.tab == "conversation" && pull.text("state") in setOf("open", "draft")) PullActions(page, pull)
    }
    if (page.merging && pull != null) MergeQuestion(page, pull)
    if (pull != null) PullSheets(page, pull)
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
        // 0.31, as drawn: what holds and that Merge waits for it, never a merge that nobody set to come by itself.
        checks == "failing" -> t(R.string.pull_merge_waits)
        checks == "running" -> t(R.string.pull_stands_running)
        state == "draft" -> t(R.string.pull_stands_draft)
        else -> t(R.string.pull_stands_ready)
    }
    val methods = (pull.opt("methods") as? JSONArray)?.let { list -> (0 until minOf(list.length(), 3)).mapNotNull { list.opt(it) as? String } }.orEmpty()
    Column(Modifier.fillMaxWidth().padding(top = 14.dp).clip(RoundedCornerShape(14.dp)).background(ink.card).padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(said(sentence), color = ink.text, fontSize = 15.sp, lineHeight = 20.sp)
        val agent = agentOf(page.host, page.ws)
        if (conflicts && state == "open") Action(t(R.string.pull_ask_conflicts, agent), Modifier.testTag("pull-hand-conflicts"), G.Bot, secondary = true) {
            page.hand(fleet, "conflicts")
        }
        if (checks == "failing" && state == "open") Action(t(R.string.pull_ask_fix, agent), Modifier.testTag("pull-hand-checks-top"), G.Bot, secondary = true) {
            page.hand(fleet, "checks")
        }
        // Merge stands at the top, dimmed with its reason over it while something holds it.
        if (state == "open" && pull.optBoolean("write") && methods.isNotEmpty()) {
            val held = conflicts || blocked.isNotEmpty() || checks == "failing" || checks == "running"
            Action(t(mergeWords(methods.first())), Modifier.testTag("pull-merge"), G.GitPullRequest, busy = page.busy,
                enabled = !held, secondary = held) { page.merging = true }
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

/** A review thread (0.31): its file and line, what each said, a field to answer in, Reply, Resolve and Ask the agent to
 * answer, in words. */
@Composable
private fun ThreadCard(fleet: Fleet, page: PullPage, thread: JSONObject) {
    val id = thread.text("id", 200)
    Column(Modifier.fillMaxWidth().padding(vertical = 5.dp).clip(RoundedCornerShape(12.dp)).background(ink.card).padding(12.dp)
        .testTag("pull-thread-$id"), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(visibleText(thread.text("path", 400)) + (thread.whole("line").takeIf { it > 0 }?.let { " · " + t(R.string.pull_line_n, it) } ?: ""),
            color = ink.muted, fontSize = 13.sp, fontFamily = FontFamily.Monospace, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        if (thread.optBoolean("outdated")) Text(t(R.string.thread_outdated), color = ink.quiet, fontSize = 12.5.sp)
        for (comment in (thread.opt("comments") as? JSONArray).objects(40)) {
            Text(visibleText(comment.text("author", 100)), color = ink.text, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold)
            Text(said(comment.text("body", 8000)), color = ink.text, fontSize = 14.5.sp, lineHeight = 20.sp, maxLines = 12, overflow = TextOverflow.Ellipsis)
        }
        val write = page.pull?.optBoolean("write") == true && id.isNotEmpty()
        val typed = page.replies[id].orEmpty()
        if (write) WordsBox(typed, t(R.string.pull_reply_hint), "pull-reply-$id") { page.replies[id] = it }
        androidx.compose.foundation.layout.FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            if (write && typed.isNotBlank()) TextButton({ page.reply(id, typed) }, Modifier.testTag("thread-reply"), enabled = !page.busy) { Text(t(R.string.pull_reply)) }
            if (write) TextButton({ page.resolve(id) }, Modifier.testTag("thread-resolve"), enabled = !page.busy) { Text(t(R.string.pull_resolve_thread)) }
            TextButton({ page.hand(fleet, "thread", id) }, Modifier.testTag("thread-hand")) { Text(t(R.string.pull_ask_answer, agentOf(page.host, page.ws))) }
        }
    }
}

/** The name of the agent of a workspace, for "Ask Claude Code to …": the agent in its tabs, else "the agent". */
@Composable
private fun agentOf(host: Computer, ws: WorkspaceInfo): String =
    ws.terminals.firstNotNullOfOrNull { id -> host.sessions[id]?.facts?.let { AgentProgram.told(it.app, it.program) } }?.label ?: t(R.string.pull_the_agent)

/** Conversation, Files 4, Checks 1 failed, Commits 3. */
@Composable
private fun PullTabs(page: PullPage, pull: JSONObject) {
    val checks = (pull.opt("checks") as? JSONArray).objects(200)
    val failing = checks.count { it.text("state") == "failing" }
    val files = (page.more?.opt("files") as? JSONArray)?.length() ?: pull.whole("files").toInt()
    val commits = (page.more?.opt("commits") as? JSONArray)?.length()
    val tabs = listOf(
        "conversation" to t(R.string.pull_tab_conversation),
        "files" to t(R.string.pull_tab_files, files),
        "checks" to if (failing > 0) t(R.string.pull_tab_checks_failed, failing) else t(R.string.pull_tab_checks, checks.size),
        "commits" to (commits?.let { t(R.string.pull_tab_commits, it) } ?: t(R.string.pull_tab_commits_plain)),
    )
    androidx.compose.foundation.lazy.LazyRow(Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        items(tabs.size) { at ->
            val (id, words) = tabs[at]
            val on = page.tab == id
            Box(Modifier.heightIn(min = 38.dp).clip(RoundedCornerShape(10.dp)).background(if (on) activeTab else androidx.compose.ui.graphics.Color.Transparent)
                .clickable(role = Role.Tab) { page.tab = id }.semantics { selected = on }.testTag("pull-tab-$id").padding(horizontal = 12.dp),
                contentAlignment = Alignment.Center) {
                Text(words, color = if (on) ink.text else if (id == "checks" && failing > 0) ink.danger else ink.muted, fontSize = 14.5.sp,
                    fontWeight = if (on) FontWeight.Medium else FontWeight.Normal, maxLines = 1)
            }
        }
    }
}

/** Where it stands and Merge, the switch of what the agent is told, each thread with its answer, what was said of the whole, and
 * a comment on the whole request. */
private fun androidx.compose.foundation.lazy.LazyListScope.conversationTab(fleet: Fleet, page: PullPage, pull: JSONObject) {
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
            TextButton({ page.hand(fleet, "news") }, Modifier.testTag("pull-hand-news")) { Text(t(R.string.pull_ask_news, agentOf(page.host, page.ws))) }
        }
    }
    val threads = (pull.opt("threads") as? JSONArray).objects(200).filter { !it.optBoolean("resolved") }
    if (threads.isNotEmpty()) item("threads") {
        Text(t(R.string.pull_threads, threads.size), Modifier.padding(top = 16.dp, bottom = 4.dp), color = ink.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
    }
    for ((at, thread) in threads.withIndex()) item("thread/$at") { ThreadCard(fleet, page, thread) }
    // What was said of the whole: each review and comment with who wrote it, as the window's "On the whole".
    val whole = (pull.opt("comments") as? JSONArray).objects(100)
        .filter { it.text("body", 20_000).isNotBlank() || it.text("kind", 20).let { kind -> kind.isNotEmpty() && kind != "comment" } }.takeLast(30)
    if (whole.isNotEmpty()) {
        item("said") {
            Text(t(R.string.pull_said), Modifier.padding(top = 16.dp, bottom = 4.dp), color = ink.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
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
    if (pull.text("state") in setOf("open", "draft")) item("comment") {
        WordsBox(page.comment, t(R.string.pull_comment_whole), "pull-comment", Modifier.padding(top = 16.dp)) { page.comment = it }
        if (page.comment.isNotBlank()) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            TextButton({ page.comment(page.comment) }, Modifier.testTag("pull-comment-send"), enabled = !page.busy) { Text(t(R.string.pull_comment_send)) }
        }
    }
}

/** A field for words in a card, growing to six lines. */
@Composable
private fun WordsBox(value: String, hint: String, tag: String, modifier: Modifier = Modifier, change: (String) -> Unit) {
    androidx.compose.foundation.text.BasicTextField(value, change, modifier.fillMaxWidth().heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp))
        .background(ink.text.copy(alpha = .06f)).padding(horizontal = 12.dp, vertical = 11.dp).semantics { contentDescription = hint }.testTag(tag),
        textStyle = androidx.compose.ui.text.TextStyle(color = ink.text, fontSize = 15.sp, lineHeight = 21.sp), maxLines = 6,
        cursorBrush = androidx.compose.ui.graphics.SolidColor(ink.tint),
        decorationBox = { field -> Box { if (value.isEmpty()) Text(hint, color = ink.quiet, fontSize = 15.sp); field() } })
}

/** The checks with their logs, Run again, and Ask the agent to fix them. */
private fun androidx.compose.foundation.lazy.LazyListScope.checksTab(fleet: Fleet, page: PullPage, pull: JSONObject) {
    val checks = (pull.opt("checks") as? JSONArray).objects(200)
    if (checks.isEmpty()) {
        item("checks") { Text(t(R.string.pull_no_checks), Modifier.padding(top = 16.dp).testTag("pull-no-checks"), color = ink.muted, fontSize = 15.sp) }
        return
    }
    item("checks") {
        Row(Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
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
        TextButton({ page.hand(fleet, "checks") }, Modifier.testTag("pull-hand-checks")) { Text(t(R.string.pull_ask_fix, agentOf(page.host, page.ws))) }
    }
}

/** The files with what the reader viewed: "2 of 4 viewed", Hide viewed; a press opens a comment on one of its lines. */
private fun androidx.compose.foundation.lazy.LazyListScope.filesTab(page: PullPage) {
    val more = page.more
    if (more == null) {
        item("files-none") {
            val words = page.moreWords?.let { said(it) } ?: if (slow(page.readingMore)) t(R.string.pull_still_reading) else t(R.string.pull_reading)
            Text(words, Modifier.padding(top = 16.dp).testTag("pull-files-reading"), color = ink.muted, fontSize = 15.sp, lineHeight = 21.sp)
        }
        return
    }
    val files = (more.opt("files") as? JSONArray).objects(3000)
    val viewed = files.count { it.text("viewed") == "viewed" }
    item("files-head") {
        Row(Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(t(R.string.pull_viewed_of, viewed, files.size), Modifier.weight(1f), color = ink.quiet, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            TextButton({ page.hideViewed = !page.hideViewed }, Modifier.testTag("pull-hide-viewed")) {
                Text(t(if (page.hideViewed) R.string.pull_show_viewed else R.string.pull_hide_viewed))
            }
        }
    }
    for (file in files.filter { !page.hideViewed || it.text("viewed") != "viewed" }) item("file/" + file.text("path", 4096)) {
        val path = file.text("path", 4096)
        val seen = file.text("viewed") == "viewed"
        Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(RoundedCornerShape(10.dp)).clickable(role = Role.Button) { page.linePath = path }
            .testTag("pull-file-$path"), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            androidx.compose.material3.Checkbox(seen, { on -> page.viewed(path, on) }, Modifier.testTag("pull-viewed-$path"), enabled = !page.busy)
            Column(Modifier.weight(1f)) {
                Text(visibleText(path.substringAfterLast('/')), color = ink.text, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val (word, tone) = when (file.text("change")) {
                    "added" -> t(R.string.git_file_new) to ink.good
                    "removed", "deleted" -> t(R.string.git_file_deleted) to ink.danger
                    "renamed" -> t(R.string.git_file_renamed) to ink.muted
                    else -> t(R.string.git_file_changed) to ink.warning
                }
                Text(listOfNotNull(word, t(R.string.pull_changed_since).takeIf { file.text("viewed") == "changed" }).joinToString(" · "),
                    color = if (file.text("viewed") == "changed") ink.warning else tone, fontSize = 13.sp, maxLines = 1)
            }
            Text("+" + file.whole("added"), color = ink.good, fontSize = 13.sp, fontFamily = FontFamily.Monospace)
            Text("−" + file.whole("removed"), color = ink.danger, fontSize = 13.sp, fontFamily = FontFamily.Monospace)
        }
    }
}

/** The request's commits with their checks. */
private fun androidx.compose.foundation.lazy.LazyListScope.commitsTab(page: PullPage) {
    val more = page.more
    if (more == null) {
        item("commits-none") { Text(page.moreWords?.let { said(it) } ?: t(R.string.pull_reading), Modifier.padding(top = 16.dp), color = ink.muted, fontSize = 15.sp, lineHeight = 21.sp) }
        return
    }
    for (commit in (more.opt("commits") as? JSONArray).objects(500)) item("commit/" + commit.text("oid", 64)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Sign(S.Commit, tint = ink.quiet, size = 15.dp)
            Column(Modifier.weight(1f)) {
                Text(visibleText(commit.text("title", 500)), color = ink.text, fontSize = 15.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(listOf(commit.text("oid", 64).take(7), visibleText(commit.text("author", 100))).filter { it.isNotEmpty() }.joinToString(" · "),
                    color = ink.quiet, fontSize = 13.sp, maxLines = 1)
            }
            when (commit.text("ci")) {
                "failing" -> Glyph(G.X, tint = ink.danger, size = 14.dp)
                "running" -> Glyph(G.Circle, tint = ink.warning, size = 12.dp)
                "passing" -> Glyph(G.Check, tint = ink.good, size = 14.dp)
            }
        }
    }
}

/** Under the conversation: Review with its three kinds, Request review, and "…" with Ready for Review or Convert to Draft,
 * Edit and Close. */
@Composable
private fun PullActions(page: PullPage, pull: JSONObject) {
    var review by remember { mutableStateOf(false) }
    var more by remember { mutableStateOf(false) }
    val draft = pull.text("state") == "draft"
    HorizontalDivider(color = ink.hairline)
    Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Box {
            Row(Modifier.heightIn(min = 42.dp).clip(RoundedCornerShape(12.dp)).background(ink.text).clickable(role = Role.Button, enabled = !page.busy) { review = true }
                .testTag("pull-review").padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(t(R.string.pull_review), color = ink.base, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
                Glyph(G.ChevronDown, tint = ink.base, size = 14.dp)
            }
            Menu(review, { review = false }) {
                Choice(G.Check, R.string.pull_review_approve, "pull-review-approve") { review = false; page.asking = "approve" }
                Choice(G.MessagesSquare, R.string.pull_review_comment, "pull-review-comment") { review = false; page.asking = "comment" }
                Choice(G.CircleExclamationPoint, R.string.pull_review_changes, "pull-review-changes") { review = false; page.asking = "request-changes" }
            }
        }
        TextButton({ page.asking = "request" }, Modifier.testTag("pull-request-review"), enabled = !page.busy) { Text(t(R.string.pull_request_review)) }
        Spacer(Modifier.weight(1f))
        Box {
            Tool(G.Ellipsis, t(R.string.more), Modifier.testTag("pull-more")) { more = true }
            Menu(more, { more = false }) {
                Choice(if (draft) G.Eye else G.Pencil, if (draft) R.string.pull_ready else R.string.pull_to_draft, "pull-ready") { more = false; page.ready(draft) }
                Choice(G.SquarePen, R.string.pull_edit, "pull-edit") { more = false; page.asking = "edit" }
                Choice(G.X, R.string.pull_close, "pull-close", danger = true) { more = false; page.asking = "close" }
            }
        }
    }
}

/** The sheets of the page: a review's words, whom to ask to review, Edit of the title and description, Close asked first, and
 * a comment on a line of a file. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PullSheets(page: PullPage, pull: JSONObject) {
    val asking = page.asking
    page.linePath?.let { path -> LineSheet(page, path) }
    when (asking) {
        null -> return
        "close" -> AlertDialog(onDismissRequest = { page.asking = null },
            title = { Text(t(R.string.pull_close_title, pull.whole("number"))) },
            text = { Text(t(R.string.pull_close_line), color = ink.muted) },
            confirmButton = { TextButton({ page.close(true) }, Modifier.testTag("pull-close-confirm")) { Text(t(R.string.pull_close_now), color = ink.danger) } },
            dismissButton = { TextButton({ page.asking = null }) { Text(t(R.string.cancel)) } })
        else -> Sheet(when (asking) {
            "approve" -> t(R.string.pull_review_approve)
            "comment" -> t(R.string.pull_review_comment)
            "request-changes" -> t(R.string.pull_review_changes)
            "request" -> t(R.string.pull_request_review)
            else -> t(R.string.pull_edit)
        }, { page.asking = null }) {
            var title by remember(asking) { mutableStateOf(if (asking == "edit") pull.text("title", 512) else "") }
            var words by remember(asking) { mutableStateOf(if (asking == "edit") pull.text("body", 24_000) else "") }
            Column(Modifier.fillMaxWidth().padding(bottom = 16.dp).imePadding(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                when (asking) {
                    "request" -> {
                        val people = (pull.opt("people") as? JSONArray)?.let { a -> (0 until minOf(a.length(), 50)).mapNotNull { a.opt(it) as? String } }.orEmpty()
                        for (login in people) Row(Modifier.fillMaxWidth().heightIn(min = 46.dp).clip(RoundedCornerShape(10.dp))
                            .clickable(role = Role.Button) { page.request(login) }.padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text("@" + visibleText(login), color = ink.text, fontSize = 15.5.sp)
                        }
                        WordsBox(words, t(R.string.pull_request_who), "pull-request-login") { words = it }
                    }
                    "edit" -> {
                        WordsBox(title, t(R.string.pull_edit_title), "pull-edit-title") { title = it.replace('\n', ' ') }
                        WordsBox(words, t(R.string.pull_edit_body), "pull-edit-body") { words = it }
                    }
                    else -> WordsBox(words, t(if (asking == "request-changes") R.string.pull_review_needs else R.string.pull_review_words), "pull-review-words") { words = it }
                }
                page.words?.let { Text(said(it), color = ink.danger, fontSize = 14.sp) }
                val ready = !page.busy && when (asking) {
                    "request" -> words.isNotBlank()
                    "edit" -> title.isNotBlank()
                    "request-changes" -> words.isNotBlank()
                    else -> true
                }
                MainButton(t(when (asking) {
                    "request" -> R.string.pull_request_send
                    "edit" -> R.string.save
                    else -> R.string.pull_review_send
                }), "pull-sheet-send", ready, page.busy) {
                    when (asking) {
                        "request" -> page.request(words)
                        "edit" -> page.edit(title.trim(), words)
                        else -> page.review(asking, words)
                    }
                }
            }
        }
    }
}

/** A comment under a line of a file: its line's number and the words; into the review to come, or at once. */
@Composable
private fun LineSheet(page: PullPage, path: String) {
    var line by remember(path) { mutableStateOf("") }
    var words by remember(path) { mutableStateOf("") }
    Sheet(visibleText(path), { page.linePath = null }) {
        Column(Modifier.fillMaxWidth().padding(bottom = 16.dp).imePadding(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(t(R.string.pull_line_about), color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
            if (slow(page.busy)) Text(t(R.string.pull_still_reading), Modifier.testTag("pull-line-still-reading"), color = ink.muted, fontSize = 14.sp)
            WordsBox(line, t(R.string.pull_line_number), "pull-line-number") { typed -> line = typed.filter { it in '0'..'9' }.take(7) }
            WordsBox(words, t(R.string.pull_line_words), "pull-line-words") { words = it }
            page.words?.let { Text(said(it), color = ink.danger, fontSize = 14.sp) }
            val n = line.toLongOrNull() ?: 0
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                TextButton({ page.line(path, n, true, words) }, Modifier.testTag("pull-line-add"), enabled = n > 0 && words.isNotBlank() && !page.busy) {
                    Text(t(R.string.pull_line_add))
                }
                TextButton({ page.line(path, n, false, words) }, Modifier.testTag("pull-line-now"), enabled = n > 0 && words.isNotBlank() && !page.busy) {
                    Text(t(R.string.pull_line_now))
                }
            }
        }
    }
}

/** Whether [waiting] has held for four seconds: then a page says it is still reading from GitHub. */
@Composable
internal fun slow(waiting: Boolean): Boolean {
    var long by remember { mutableStateOf(false) }
    LaunchedEffect(waiting) {
        long = false
        if (waiting) {
            kotlinx.coroutines.delay(4_000)
            long = true
        }
    }
    return waiting && long
}
