package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/** One of the Git repositories of a project, or of a piece of work that has a folder of each. */
data class ProjectRepository(
    /** It goes wherever a workspace's id goes. That of the row's own folder is the row's. */
    val id: String,
    /** What a person reads: its folder's name, with the folder before it where two are alike. */
    val name: String,
    /** The way to it from where an agent starts: "." is that folder. */
    val at: String,
    val folder: String,
    /** Its folder in the project: the same, but in a piece of work. */
    val source: String,
    val branch: String,
    /** Its folder is not there any more. */
    val missing: Boolean = false,
) {
    /** A path in it, from where an agent starts: "../server/src/a.rs". */
    fun path(inside: String) = if (at == ".") inside else "$at/$inside"

    internal companion object {
        /** Those of one row. With one that cannot be read, or twice, the row goes on as one of a project of one repository. */
        fun list(rows: Any?): List<ProjectRepository> = runCatching {
            if (rows !is JSONArray) return emptyList()
            verify(rows.length() <= MOST)
            val ids = mutableSetOf<String>()
            List(rows.length()) { i ->
                with(rows.getJSONObject(i)) {
                    ProjectRepository(text("id"), text("name"), text("at"), text("folder"), text("source"), text("branch"), opt("missing") == true).also {
                        verify(it.id.safeLabel() && ids.add(it.id) && it.name.isNotEmpty() && it.at.isNotEmpty())
                        for (folder in listOf(it.folder, it.source)) verify(folder.startsWith('/') && folder.safeLabel(4096))
                    }
                }
            }
        }.getOrDefault(emptyList())
    }
}

/** How many of a row are read. */
private const val MOST = 64

/** The bytes the 32 digits of an id stand for, as the review of changes and the files of a folder are asked for by it. */
internal fun String.idBytes(): ByteArray {
    verify(length == 32 && all { it in '0'..'9' || it in 'a'..'f' })
    return ByteArray(16) { substring(it * 2, it * 2 + 2).toInt(16).toByte() }
}

/** What waits in one repository of a row, as the computer tells of all of them in one look ([Shipping.looks]). It asks no server. */
data class RepositoryLook(
    val branch: String,
    /** How many files have changes, and how many of them are staged. */
    val files: Int = 0,
    val staged: Int = 0,
    val added: Int = 0,
    val removed: Int = 0,
    /** The lines of every file are counted. */
    val complete: Boolean = true,
    /** Commits that wait to be pushed, and those the remote has more. */
    val ahead: Int = 0,
    val behind: Int = 0,
    val conflicts: Int = 0,
    /** The operation Git waits in: merge, rebase, cherry-pick or revert; "" for none. */
    val paused: String = "",
    /** Its pull request as the computer saw it last. */
    val pull: PullRequest? = null,
    /** Why it cannot be read; "" where it can. */
    val problem: String = "",
    /** Its own programs, such as its hooks, wait for a person's yes. */
    val waits: Boolean = false,
) {
    /** There is something to commit in it, or Git waits in it. */
    val changed get() = files > 0 || paused.isNotEmpty()

    /** Another look saw the same: lines count where both have all of them. */
    fun counts(other: RepositoryLook) = branch == other.branch && paused == other.paused && files == other.files && staged == other.staged &&
        ahead == other.ahead && behind == other.behind && conflicts == other.conflicts &&
        (!complete || !other.complete || added == other.added && removed == other.removed)

    companion object {
        /** The same of a repository that was read whole. Its pull request stays as it was known [before] where this look asked no server, for as long as
         * the branch is the same. */
        fun of(ship: ShipStatus, before: RepositoryLook? = null): RepositoryLook {
            val changes = ship.changes.orEmpty()
            return RepositoryLook(
                ship.branch, ship.files,
                // One in conflict cannot be committed, whatever Git has staged of it.
                changes.count { it.staged && it.status != 'U' }, ship.added, ship.removed, ship.linesComplete,
                if (ship.remoteless) 0 else ship.ahead, ship.behind, ship.paused?.unresolved?.size ?: changes.count { it.status == 'U' },
                ship.paused?.operation.orEmpty(), ship.pr ?: before?.takeIf { !ship.checked && it.branch == ship.branch }?.pull,
                waits = ship.programs?.allowed == false,
            )
        }

        /** Of each repository of the row [workspace], by its id. */
        internal fun all(answer: JSONObject, workspace: String): Map<String, RepositoryLook> {
            verify(answer.text("workspace") == workspace)
            val rows = answer.getJSONArray("repositories")
            return (0 until minOf(rows.length(), MOST)).mapNotNull { rows.opt(it) as? JSONObject }.mapNotNull { row ->
                val id = (row.opt("id") as? String)?.takeIf { it.safeLabel() } ?: return@mapNotNull null
                fun words(name: String) = (row.opt(name) as? String).orEmpty().take(2000)
                id to RepositoryLook(
                    words("branch"), row.optCount("files"), row.optCount("staged"), row.optCount("added"), row.optCount("removed"),
                    row.opt("complete") == true, row.optCount("ahead"), row.optCount("behind"), row.optCount("conflicts"),
                    words("paused").takeIf { it in OPERATIONS }.orEmpty(), (row.opt("pull") as? JSONObject)?.let { runCatching { it.pull() }.getOrNull() },
                    words("problem"), row.opt("allow") == true,
                )
            }.toMap()
        }
    }
}
