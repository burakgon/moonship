package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.RemoteFile

/** Which folders of a workspace's tree are open, for the panel's Files. Of several repositories of its project each is a folder at the top. */
internal class WorkspaceInspector(val root: String) {
    val expanded = mutableStateSetOf<String>()
    var folder by mutableStateOf(root)
        private set

    private var begun = false

    /** As the tree is first seen, the repository with this [id] stands open. */
    fun begin(id: String) {
        if (begun) return
        begun = true
        expanded.add(row(id))
    }

    fun isOpen(repository: ProjectRepository) = row(repository.id) in expanded

    fun toggle(repository: ProjectRepository) {
        if (!expanded.remove(row(repository.id))) expanded.add(row(repository.id))
    }

    /** No path begins so: a repository can also stand as a folder in the one around it. */
    private fun row(id: String) = "repository $id"

    /** Opens what a file is in: its folders, from the top of its [repository] where there are several. */
    fun reveal(relative: String, repository: ProjectRepository? = null) {
        // A name from the desktop can be very deep. Bound automatic
        // directory requests while leaving manual disclosure available.
        val parents = relative.split('/').dropLast(1)
        if (parents.size > 24 || parents.any { it.isEmpty() || it == "." || it == ".." }) return
        if (repository != null) expanded.add(row(repository.id))
        var parent = repository?.folder ?: root
        for (name in parents) {
            parent = parent.trimEnd('/') + "/" + name
            expanded.add(parent)
        }
        folder = parent
    }

    /** [within]: the folder its tree begins at. */
    fun toggle(file: RemoteFile, within: String = root) {
        if (!file.directory || !file.path.startsWith(within.trimEnd('/') + "/")) return
        folder = if (expanded.remove(file.path)) file.parent else {
            expanded.add(file.path)
            file.path
        }
    }
}
