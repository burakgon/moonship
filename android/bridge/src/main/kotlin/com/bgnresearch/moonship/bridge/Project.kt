package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.IOException

enum class ProjectIssue {
    NotRepo, NoAccess, Changed, Missing, NoHistory, Conflict, Invalid, Unavailable, Launch, Check, Busy, Old,
    Offline, TooMany, InProject, Broken, Access, RepositoryChanged, SaveFailed, Full,
    Moved, Unrelated, Stale, Large, Unsupported, MergeConflict, FolderChanged, UpdateFailed, Unconfirmed, Gone, PictureLarge,
}

class ProjectException(val reason: ProjectIssue) : IOException(reason.name)

internal fun Reader.reviewKey() = blob(32).also { verify(it.size == 32) }.base64()

internal fun Reader.absolute(limit: Int): String = string(limit).also { verify(it.startsWith('/') && '\u0000' !in it) }

internal fun String.hexId() = all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }

/** All project paths and revision identities are resolved on the host.
 * The caller captures a particular session and Keeper and rejects later links. */
class Project private constructor(
    val terminal: Int, val folder: String, internal val workspaceId: String?,
    /** The bytes of the id it is asked for by, in the place of its folder. */
    private val named: ByteArray?,
    private val send: suspend (Request) -> Reply,
) {
    constructor(terminal: Int, folder: String, send: suspend (Request) -> Reply) : this(terminal, folder, null, null, send)
    constructor(workspace: WorkspaceInfo, send: suspend (Request) -> Reply) :
        this(0, workspace.folder, workspace.id, null, send)

    /** The changes and the files of a workspace, or of one of its repositories, by its [id]. The computer finds its folder, and no Terminal has to
     * stand there: the calls name Terminal 0. Each changed file is told once, against the last commit, whatever is staged of it, and none is staged
     * this way. */
    constructor(id: String, folder: String, send: suspend (Request) -> Reply) : this(0, folder, null, id.idBytes(), send)
    private val folderKey: ByteArray

    init {
        if (workspaceId == null) verify(terminal > 0 || named != null) else verify(workspaceId.safeLabel() && folder.safeLabel(4096))
        verify(folder.startsWith('/') && '\u0000' !in folder)
        val bytes = validated { folder.encodeToByteArray(throwOnInvalidSequence = true) }
        verify(bytes.size <= 65_536)
        folderKey = named ?: bytes.sha256()
    }

    val review: GitReview = CoreReview(this)
    fun commits(greeting: Greeting): ProjectCommits {
        verify(workspaceId == null && named == null)
        return ProjectCommits(greeting, terminal, folderKey, send)
    }

    fun documents(greeting: Greeting): ProjectDocuments {
        verify(workspaceId == null)
        return ProjectDocuments(greeting, terminal, folder, folderKey, send)
    }

    internal suspend fun <T> call(
        tag: Int, changing: Boolean = false, command: Writer.() -> Unit, decode: Reader.(Int) -> T,
    ): T {
        verify(named == null || tag == 45 && !changing)
        val request = Request.command(tag, terminal) {
            blob(folderKey)
            if (workspaceId != null) {
                verify(tag == 46)
                int(4)
                string(workspaceId)
                string("") // Reserved for older hosts.
            }
            command()
        }
        val result = try {
            send(request) as? Reply.Project ?: throw LinkException(Failure.Invalid)
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            if (changing) throw ProjectException(if (tag == 45) ProjectIssue.Unconfirmed else ProjectIssue.Check)
            if (error is LinkException && (error.failure == Failure.Ended ||
                workspaceId != null && error.failure == Failure.Remote && error.detail == "malformed request")
            ) throw ProjectException(ProjectIssue.Old)
            throw error
        }
        return withContext(Dispatchers.Default) {
            val reader = Reader(result.data)
            val kind = reader.byte()
            if (kind == 0) throw ProjectException(reader.failure(tag))
            try {
                val value = reader.decode(kind)
                reader.finish()
                value
            } catch (error: LinkException) {
                if (changing) throw ProjectException(if (tag == 45) ProjectIssue.Unconfirmed else ProjectIssue.Check)
                throw error
            }
        }
    }

    private fun Reader.failure(tag: Int): ProjectIssue {
        val issue = when (tag) {
            45 -> when (string(1024)) {
                "The branch or commit moved. Open History and choose it again." -> ProjectIssue.Moved
                "These branches have no shared history. Choose another base." -> ProjectIssue.Unrelated
                "No commits yet. Make the first commit to see history." -> ProjectIssue.NoHistory
                "The change has moved on. Refresh to review it again." -> ProjectIssue.Stale
                "No Git repository in this terminal’s folder." -> ProjectIssue.NotRepo
                "This patch is too large to preview." -> ProjectIssue.Large
                "This picture is too large to show here." -> ProjectIssue.PictureLarge
                "Use Git to review this file type.", "This file has no lines to show." -> ProjectIssue.Unsupported
                "This workspace or its folder is gone. Refresh Changes." -> ProjectIssue.Gone
                "Resolve the merge conflict before staging this file." -> ProjectIssue.MergeConflict
                "Terminal folder changed. Reopen Changes from the terminal." -> ProjectIssue.FolderChanged
                "Too many changes to display. Narrow the change in Git." -> ProjectIssue.TooMany
                "Could not update the index. Refresh and check the change." -> ProjectIssue.UpdateFailed
                "Update not confirmed. Refresh before trying again." -> ProjectIssue.Unconfirmed
                "Connection lost. Refresh to check the current changes." -> ProjectIssue.Offline
                "Git took too long. Refresh to check the current state.",
                "Another review is loading. Try again in a moment." -> ProjectIssue.Busy
                else -> ProjectIssue.Broken
            }
            46 -> ProjectIssue.entries[int().also { verify(it in 0..ProjectIssue.Full.ordinal) }]
            else -> throw LinkException(Failure.Invalid)
        }
        finish()
        return issue
    }
}
