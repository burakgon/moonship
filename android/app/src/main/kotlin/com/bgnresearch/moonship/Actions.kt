package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.kit.DialogAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuGroup
import com.bgnresearch.moonship.kit.MenuRows
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Notice
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.StatusGlyph
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** One of a project's actions, as its computer tells it (part `actions`, 0.29). */
internal class ProjectAction(json: JSONObject) {
    val id = json.text("id")
    val name = visibleText(json.text("name"))
    val command = json.text("command", 16_384)
    val icon = json.text("icon")
    /** It is the repository's and would run by itself, and nobody on that computer has allowed it. By hand it runs as any other. */
    val asks = json.text("source") == "repository" && json.text("when").isNotEmpty() && !json.optBoolean("on")
    val deleting = json.text("when") == "deleting"
    /** By this the computer tells whether a repository's action is still what was shown. */
    val hash = json.text("hash")
    /** Whether it is still what a person read, who was shown [other]. */
    fun same(other: ProjectAction) = hash == other.hash && command == other.command && deleting == other.deleting
}

/** The newest tab an action runs in, or ran in and is still there; and the [port] its server listens on there. */
internal class ActionTab(val id: Int, val running: Boolean, val code: Int? = null, val port: Int? = null) {
    /** It ended by itself and not well. 130 is what Ctrl-C leaves, by which a person stops one. */
    val failed get() = !running && code != null && code != 0 && code != 130
}

/** The ports that servers listen on, by the tab each runs in, as a computer told them on one connection. */
@Stable
internal class ActionPorts {
    private var told by mutableStateOf(0L to emptyMap<Int, Int>())
    fun on(connection: Long) = told.takeIf { it.first == connection }?.second.orEmpty()

    /** Asks for them as long as one of the tabs that run has none yet, for a server needs a while until it listens: [every] so many ms, [times] at most. */
    suspend fun follow(connection: Long, running: Set<Int>, every: Long = 3_000, times: Int = 60, ask: suspend () -> Map<Int, Int>) {
        repeat(times) {
            if (on(connection).keys.containsAll(running)) return
            try {
                told = connection to ask()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                // The next one asks again.
            }
            delay(every)
        }
    }
}

/** A project's actions from a phone: read as its workspace comes in front and again as the menu opens, run, stopped, and allowed. */
@Stable
internal class ProjectActions(private val fleet: Fleet, private val host: Computer) {
    /** What was read last, of the workspace in [folder]; [trouble] where it could not be. */
    private class Read(val folder: String, val list: List<ProjectAction> = emptyList(), val broken: Boolean = false, val trouble: String? = null)
    private var read by mutableStateOf<Read?>(null)
    private var asking = 0
    private val ports = ActionPorts()
    /** Why the last thing that was asked of one of them was not done. */
    var refused by mutableStateOf<String?>(null)
    /** The one that is asked about: whether it may run by itself. */
    var asked by mutableStateOf<ProjectAction?>(null)
    /** It is not what it was as its question was read. */
    var changed by mutableStateOf(false)
        private set

    private fun of(ws: WorkspaceInfo) = read?.takeIf { it.folder == ws.folder }
    fun list(ws: WorkspaceInfo) = of(ws)?.list.orEmpty()
    fun broken(ws: WorkspaceInfo) = of(ws)?.broken == true
    fun trouble(ws: WorkspaceInfo) = of(ws)?.trouble
    /** Whether there is anything to say of the project's own. */
    fun offers(ws: WorkspaceInfo) = list(ws).isNotEmpty() || broken(ws) || trouble(ws) != null

    /** Its newest tab in this workspace tells how it stands. */
    fun tab(ws: WorkspaceInfo, action: ProjectAction): ActionTab? =
        ws.terminals.mapNotNull(host.sessions::get).filter { it.facts.program == "action:${action.id}" && !it.closing }.maxByOrNull { it.id }
            ?.let { ActionTab(it.id, it.facts.exitStatus == null, it.facts.exitCode, ports.on(host.connectionId)[it.id]) }

    /** The tabs in which one of them runs now, whoever started it. */
    fun running(ws: WorkspaceInfo): Set<Int> = list(ws).mapNotNullTo(mutableSetOf()) { action -> tab(ws, action)?.takeIf { it.running }?.id }

    /** Has the computer tell what the servers of the [running] ones listen on, where it gives its workspaces ports. */
    suspend fun follow(ws: WorkspaceInfo, running: Set<Int>) {
        if (host.interactive && host.projects.listing.ports) ports.follow(host.connectionId, running) { ProjectDirectory(host::request).servers(ws.id) }
    }

    fun read(ws: WorkspaceInfo) {
        if (!host.interactive) return
        val turn = ++asking
        host.scope.launch {
            val now = try {
                fetch(ws.folder)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                Read(ws.folder, list(ws), broken(ws), host.wordsOf(error))
            }
            if (turn == asking) read = now
        }
    }

    private suspend fun fetch(folder: String): Read {
        val answer = ProjectDirectory(host::request).answer("actions", folder)
        val list = (answer.opt("actions") as? JSONArray).objects(60).map(::ProjectAction).filter { it.id.isNotEmpty() && it.name.isNotEmpty() }
        return Read(folder, list, answer.optBoolean("broken"))
    }

    private fun ask(act: suspend () -> Unit) {
        host.scope.launch {
            try {
                act()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                refused = host.wordsOf(error)
            }
        }
    }

    /** It runs in a tab of its own. The phone goes there once the computer lists that tab, unless the person has gone elsewhere: then
     * they are told where it runs. */
    fun run(ws: WorkspaceInfo, action: ProjectAction) {
        val spot = fleet.spot
        ask {
            val answer = ProjectDirectory(host::request).answer("actions", ws.folder, "run", action.id)
            val terminal = answer.whole("terminal").coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
            if (terminal > 0 && fleet.spot == spot && fleet.inFront(host)) host.selectOpened(terminal, unseen = R.string.action_runs_elsewhere)
            else host.notice = R.string.action_runs_elsewhere
        }
    }

    fun show(tab: ActionTab) { fleet.show(host, tab.id) }

    /** The page of its server, as an address in a Terminal opens in the app: through a tunnel, which is asked about first. */
    fun open(port: Int) {
        val page = BrowserPage(host)
        fleet.open(page)
        page.visit("http://localhost:$port/")
    }

    /** As Ctrl-C in its Terminal does, whichever tab is in front: a Terminal itself takes keys only where it is seen. */
    fun stop(tab: ActionTab) {
        if (tab.id in host.sessions && host.bridge?.takeIf { host.interactive }?.write(tab.id, byteArrayOf(3)) != true) host.notice = R.string.failure_offline
    }

    fun question(action: ProjectAction) {
        changed = false
        asked = action
    }

    /** Allows [action] as its question showed it. Where its file changed since, nothing is allowed and it is asked again, as it is now. */
    fun allow(action: ProjectAction) {
        val folder = read?.folder ?: return
        asked = null
        ask {
            val now = fetch(folder).also { read = it }.list.firstOrNull { it.id == action.id }
            when {
                now == null -> refused = host.app.getString(R.string.failure_not_found)
                !now.same(action) -> {
                    changed = true
                    asked = now
                }
                else -> {
                    // The computer compares once more, for its file may change between the two.
                    val shown = if (action.hash.isEmpty()) emptyArray() else arrayOf("--shown", action.hash)
                    ProjectDirectory(host::request).answer("actions", folder, "allow", action.id, *shown)
                    read = fetch(folder)
                }
            }
        }
    }
}

/** The project's actions in the session's menu, each with how it stands in this workspace. [trouble] is why they could not be read. */
internal fun MenuRows.projectRows(actions: ProjectActions, ws: WorkspaceInfo, trouble: String?) =
    projectRows(actions.list(ws), { actions.tab(ws, it) }, trouble ?: if (actions.broken(ws)) t(R.string.actions_broken) else null, { actions.read(ws) }) { action, tab, act ->
        when (act) {
            ActionAct.Run -> actions.run(ws, action)
            ActionAct.Ask -> actions.question(action)
            ActionAct.Open -> if (tab?.port != null) actions.open(tab.port)
            ActionAct.Show -> if (tab != null) actions.show(tab)
            ActionAct.Stop -> if (tab != null) actions.stop(tab)
        }
    }

internal enum class ActionAct { Run, Ask, Open, Show, Stop }

/** A press runs an action. One that runs, that failed, or that asks to run by itself opens what else there is to do with it; one that runs is named with the
 * port of its server, once that is up. [said] is what is to be known of all of them, and [again] reads them once more where there is none. */
internal fun MenuRows.projectRows(list: List<ProjectAction>, tab: (ProjectAction) -> ActionTab?, said: String?, again: () -> Unit,
    act: (ProjectAction, ActionTab?, ActionAct) -> Unit) = group(said) {
    for (action in list) {
        val id = action.id
        val at = tab(action)
        val show: MenuGroup.() -> Unit = { item(t(R.string.session_action_show), G.SquareTerminal, "action-terminal-$id") { act(action, at, ActionAct.Show) } }
        when {
            at?.running == true -> more(if (at.port == null) action.name else "${action.name} · ${at.port}", tag = "action-$id", note = t(R.string.action_running),
                mark = { ActionSign(Status.Working) }) {
                group {
                    if (at.port != null) item(t(R.string.open), G.Globe, "action-open-$id") { act(action, at, ActionAct.Open) }
                    show()
                    item(t(R.string.action_stop), G.CircleStop, "action-stop-$id", danger = true) { act(action, at, ActionAct.Stop) }
                }
            }
            at?.failed == true || action.asks -> {
                val failed = at?.code?.takeIf { at.failed }
                more(action.name, G.Hand, "action-$id", if (failed != null) t(R.string.action_ended, failed) else t(R.string.session_action_asks),
                    mark = if (failed != null) ({ ActionSign(Status.Failed) }) else null) {
                    group {
                        item(t(if (failed == null) R.string.session_action_now else R.string.session_action_again), G.Play, "action-run-$id", action.line) { act(action, at, ActionAct.Run) }
                        if (at != null) show()
                        if (action.asks) item(t(R.string.session_action_allow), G.Hand, "action-allow-$id",
                            if (failed != null) t(R.string.session_action_asks) else null) { act(action, at, ActionAct.Ask) }
                    }
                }
            }
            else -> item(action.name, actionGlyph(action.icon), "action-run-$id", action.line) { act(action, at, ActionAct.Run) }
        }
    }
    if (list.isEmpty() && said != null) item(t(R.string.kit_try_again), G.RefreshCw, "actions-again", onClick = again)
}

@Composable
private fun ActionSign(status: Status) = StatusGlyph(status, size = 20.dp.grown(), silent = true)

/** How its command begins, enough to know it by, with a sign that there is more of it; none where it has no command. */
internal val ProjectAction.line: String?
    get() = command.trim().lines().let { lines ->
        val first = lines.first()
        visibleText(first.take(LINE)) + if (lines.size > 1 || first.length > LINE) " …" else ""
    }.ifEmpty { null }
private const val LINE = 60

/** Whether an action of the repository may run by itself, with the whole of what it then runs; and why the last thing asked was not done. */
@Composable
internal fun ActionQuestion(fleet: Fleet, actions: ProjectActions) {
    val refused = actions.refused
    val words = refused?.let { said(it) }
    LaunchedEffect(refused) {
        if (words == null) return@LaunchedEffect
        actions.refused = null
        fleet.notices.say(Notice(words, failed = true, tag = "action-refused"))
    }
    val action = actions.asked ?: return
    val away = { actions.asked = null }
    AlertDialog(away, title = { NameText(t(R.string.session_action_question, action.name), style = Type.title) }, text = {
        Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(Measure.gap)) {
            if (actions.changed) NameText(t(R.string.action_changed, action.name), color = ink.warning)
            NameText(t(R.string.action_allow_line, t(if (action.deleting) R.string.action_when_deleting else R.string.action_when_made)), color = ink.muted)
            Text(action.command.trim().lines().joinToString("\n", transform = ::visibleText), Modifier.fillMaxWidth().background(Plane.field, RoundedCornerShape(Measure.corner))
                .padding(Measure.inset), color = ink.text, style = Type.code)
        }
    }, confirmButton = { DialogAnswer(t(R.string.action_allow), "action-allow-confirm") { actions.allow(action) } },
        dismissButton = { DialogAnswer(t(R.string.cancel), "action-ask-cancel", onClick = away) }, modifier = Modifier.testTag("action-ask"))
}

private fun actionGlyph(icon: String) = when (icon) {
    "test" -> G.ListChecks
    "lint" -> G.TextSearch
    "build" -> G.SquareTerminal
    "configure" -> G.SlidersHorizontal
    "debug" -> G.Crosshair
    else -> G.Play
}
