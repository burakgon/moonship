package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.DocumentIssue
import com.bgnresearch.moonship.bridge.ProjectDocument

internal class ProjectEditor(
    initial: ProjectDocument,
    /** It is saved the way it was read. */
    val place: FilePlace,
    connection: Long,
    line: Int = 1,
) {
    var source by mutableStateOf(initial)
        private set
    val path get() = source.path

    /** The same after the name of its repository, where it is asked for by that. */
    val shown get() = place.repository?.let { it.name + "/" + path } ?: path
    var draft by mutableStateOf(ProjectBuffer(initial.text, line))
        private set
    var previous by mutableStateOf<ProjectBuffer?>(null)
        private set
    var disk by mutableStateOf<ProjectDocument?>(null)
        private set
    var outside by mutableStateOf<ProjectBuffer?>(null)
        private set
    var showingDisk by mutableStateOf(false)
    var checkedLink by mutableLongStateOf(connection)
        private set
    var issue by mutableStateOf<DocumentIssue?>(null)
        private set
    var requiresCheck by mutableStateOf(false)
        private set
    val current get() = if (showingDisk) outside ?: draft else draft
    val editable get() = source.editable && !showingDisk
    val comparing get() = disk != null
    val dirty get() = draft.body != source.text
    val retain get() = dirty || requiresCheck || comparing || previous != null

    fun needsCheck(link: Long) = requiresCheck || checkedLink != link

    fun preparing() {
        // Set before suspension so a cancelled callback cannot clear the
        // one-shot save or make it eligible for an automatic replay.
        issue = DocumentIssue.Unknown
        requiresCheck = true
    }

    fun failed(value: DocumentIssue) {
        if (value == DocumentIssue.Conflict || value == DocumentIssue.Unknown || value == DocumentIssue.Changed)
            requiresCheck = true
        issue = value
    }

    fun rejected(value: DocumentIssue) {
        requiresCheck = false
        failed(value)
    }

    private fun sameFile(value: ProjectDocument) =
        value.path == path && value.project == source.project && value.root == source.root

    fun saved(value: ProjectDocument, link: Long) {
        require(sameFile(value))
        // Acknowledgement advances the disk baseline only. A second edit
        // or undo made while waiting is still part of the local buffer.
        source = value
        checkedLink = link
        requiresCheck = false
        issue = null
        disk = null
        outside = null
        showingDisk = false
    }

    fun checked(value: ProjectDocument, link: Long) {
        require(sameFile(value))
        if (value.revision == source.revision || value.text == draft.body) {
            saved(value, link)
        } else {
            disk = value
            outside = ProjectBuffer(value.text, draft.span.first)
            showingDisk = true
            checkedLink = link
            requiresCheck = true
            issue = DocumentIssue.Conflict
        }
    }

    fun choose(useDisk: Boolean) {
        val value = disk ?: return
        if (useDisk) {
            previous = draft
            draft = outside ?: return
        }
        saved(value, checkedLink)
    }

    fun restore() {
        if (comparing) return
        draft = previous ?: return
        previous = null
    }

    fun clearPrevious() { previous = null }
}

/** A file to open at a [line], read through a Terminal in [folder]. Its [path] is that in the repository at [root] or, where nobody has told
 * that, in the one [of] is in: a Terminal may have gone on into another repository within it. */
internal class ExactFile(val folder: String, private val root: String?, val path: String, val line: Int?, private val of: String = folder) {
    fun isIn(found: String) = if (root == null) !found.startsWith(of.trimEnd('/') + "/") else found == root
}
internal class FileSave(val target: Target, val editor: ProjectEditor) {
    val original = editor.source
    val text = editor.draft.body
}

internal class FileQuestion(
    val target: Target,
    val editor: ProjectEditor,
    val excerpt: CodeExcerpt,
    val updated: String,
) {
    val original = editor.source
    val text = editor.draft.body
    val range = editor.draft.selection
    val previous = target.session.agent.text
}
