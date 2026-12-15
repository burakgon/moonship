package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Directory
import com.bgnresearch.moonship.bridge.ProjectDirectory

internal class AddProject(val host: Computer) : TaskPanel() {
    private val origin = host.bridge
    val current get() = host.interactive && origin != null && origin === host.bridge
    var path by mutableStateOf("")
    var directory by mutableStateOf<Directory?>(null)
        private set
    val valid get() = current && ProjectDirectory.validPath(path)

    init {
        if (host.canUseFiles && !host.projects.legacy) browse(".")
    }

    fun browse(location: String) {
        if (!current || !host.canUseFiles) return
        val before = path
        run {
            val result = host.files().list(if (location.startsWith('~')) "." + location.drop(1) else location)
            if (current) {
                directory = result
                if (path == before) path = result.path
            }
        }
    }
}

@Composable
internal fun AddProjectScreen(fleet: Fleet, page: AddProject) {
    val host = page.host
    val projects = host.projects
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.project_add), host.profile.name, { Tool(G.ArrowLeft, t(R.string.back), onClick = fleet::back) })
        LazyColumn(Modifier.widthIn(max = 580.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp)) {
            when {
                projects.legacy -> {
                    item { CopyText(t(R.string.project_old)) }
                    host.selectedSession?.let { terminal ->
                        item { Detail(t(R.string.workspaces), icon = G.GitBranch) { fleet.open(WorkspacePage(terminal)) } }
                    }
                    return@LazyColumn
                }
                !page.current -> {
                    item { ErrorNote(t(R.string.project_offline)) }
                    return@LazyColumn
                }
            }
            item { CopyText(t(R.string.project_add_hint, host.profile.name)) }
            item {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Field(page.path, t(R.string.folder), Modifier.weight(1f).testTag("project-folder"),
                        mono = true, single = false, maxLines = 3, enabled = !projects.changing,
                        submit = { if (page.valid) page.browse(page.path) }) { page.path = it }
                    if (host.canUseFiles) Tool(G.FolderOpen, t(R.string.folder_goto),
                        enabled = !page.busy && page.valid) { page.browse(page.path) }
                }
            }
            item {
                Action(t(R.string.project_add), Modifier.testTag("project-save-folder"), icon = G.FolderPlus,
                    enabled = page.valid && projects.available, busy = projects.changing) {
                    if (fleet.panel === page && page.valid) projects.add(fleet, page.path)
                }
            }
            item { ErrorNote(projects.detail ?: (projects.failure ?: page.problem)?.let { t(it) }) }
            if (page.busy) item { LinearProgressIndicator(Modifier.fillMaxWidth()) }
            page.directory?.let { folder ->
                item {
                    Detail(t(R.string.folder_up), icon = G.ArrowUp, subtitle = visibleText(folder.path),
                        enabled = !page.busy && folder.path != "/") { page.browse(folder.parent) }
                }
                items(folder.files.filter { it.directory && !it.name.startsWith('.') }, key = { it.path }) {
                    Detail(visibleText(it.name), icon = G.Folder, enabled = !page.busy) { page.browse(it.path) }
                }
            }
        }
    }
}
