package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.RemoteFile

/** Which folders of a workspace's tree are open, for the panel's Files. */
internal class WorkspaceInspector(val root: String) {
    val expanded = mutableStateSetOf<String>()
    var folder by mutableStateOf(root)
        private set

    fun reveal(relative: String) {
        // A name from the desktop can be very deep. Bound automatic
        // directory requests while leaving manual disclosure available.
        val parents = relative.split('/').dropLast(1)
        if (parents.size > 24 || parents.any { it.isEmpty() || it == "." || it == ".." }) return
        var parent = root
        for (name in parents) {
            parent = parent.trimEnd('/') + "/" + name
            expanded.add(parent)
        }
        folder = parent
    }

    fun toggle(file: RemoteFile) {
        if (!file.directory || !file.path.startsWith(root.trimEnd('/') + "/")) return
        folder = if (expanded.remove(file.path)) file.parent else {
            expanded.add(file.path)
            file.path
        }
    }
}
