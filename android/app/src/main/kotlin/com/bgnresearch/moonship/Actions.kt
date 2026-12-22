package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ProjectDirectory
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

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
