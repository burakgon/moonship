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

/** One repository of a project with several, as a new branch would start in it. */
data class RepositoryBase(
    /** Its id in the project, by which a start names it. */
    val id: String,
    val name: String,
    /** It gets one unless something else is said. */
    val ticked: Boolean,
    /** Where that starts by itself: at its default branch. None where no branch can start there. */
    val from: BranchBase?,
    /** What is checked out there where it was asked. */
    val here: BranchBase?,
    /** Why no branch can start there. */
    val why: String = "",
    /** The way to it in the new work from where its agent starts, such as "../server": "." is that folder. "" where the computer does not say. */
    val at: String = "",
) {
    internal companion object {
        /** None where the project has one repository, or its computer keeps one for each. */
        fun list(answer: JSONObject): List<RepositoryBase> = answer.each { ids ->
            val from = (opt("from") as? JSONObject)?.base()
            val here = (opt("here") as? JSONObject)?.base()
            val why = (opt("why") as? String).orEmpty().take(2000)
            verify(from != null && here != null || why.isNotEmpty())
            val at = (opt("at") as? String)?.takeIf { it.safeLabel(4096) }.orEmpty()
            RepositoryBase(text("id"), text("name"), opt("ticked") == true && from != null, from, here, why, at).also { verify(it.id.safeLabel() && ids.add(it.id)) }
        }
    }
}

/** A new branch in several repositories at once. */
class BranchInEach(
    /** Those that get it, by their ids in the project, which the next one is made in too; none: those the computer has it made in by itself. */
    private val repositories: List<String>? = null,
    /** Where it starts in those that do not start from their default branch, by the key of a branch there. */
    private val from: List<Pair<String, String>> = emptyList(),
) {
    internal val words get() = repositories?.let { listOf("--repositories", it.joinToString(",")) }.orEmpty() + from.flatMap { (id, key) -> listOf("--from", id, key) }
}

/** What goes with one repository of a piece of work that is deleted. */
data class RepositoryLoss(val id: String, val name: String, val uncommitted: Int, val branch: String, val commits: Int, val lost: List<String>, val more: Int) {
    internal companion object {
        fun list(answer: JSONObject): List<RepositoryLoss> = answer.each { ids ->
            val lost = getJSONArray("lost")
            verify(lost.length() <= 100)
            RepositoryLoss(text("id"), text("name"), count("uncommitted"), text("branch"), count("commits"), List(lost.length()) { lost.getString(it) }, count("more"))
                .also { verify(it.id.safeLabel() && ids.add(it.id)) }
        }
    }
}

/** What its computer kept of one: "" for what it did not. */
data class RepositoryKept(val name: String, val stash: String, val branch: String) {
    internal companion object {
        fun list(answer: JSONObject): List<RepositoryKept> = answer.each { RepositoryKept(text("name"), text("stash"), text("branch")) }
    }
}

/** What an answer tells of each repository, in its order; none where it tells of none. */
private fun <T> JSONObject.each(read: JSONObject.(ids: MutableSet<String>) -> T): List<T> {
    if (!has("repositories")) return emptyList()
    val rows = getJSONArray("repositories")
    verify(rows.length() <= MOST, Failure.Overflow)
    val ids = mutableSetOf<String>()
    return List(rows.length()) { rows.getJSONObject(it).read(ids) }
}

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
    /** Why it cannot be read, or what stands in the way; "" where nothing is said. */
    val problem: String = "",
    /** Its own programs, such as its hooks, wait for a person's yes. */
    val waits: Boolean = false,
) {
    /** There is something to commit in it, or Git waits in it. */
    val changed get() = files > 0 || paused.isNotEmpty()

    /** Something can be done in it: its folder is there, and holds a repository. */
    val there get() = problem.isEmpty() || changed || branch.isNotEmpty()

    /** Another look saw the same: lines count where both have all of them. */
    fun counts(other: RepositoryLook) = branch == other.branch && paused == other.paused && files == other.files && staged == other.staged &&
        ahead == other.ahead && behind == other.behind && conflicts == other.conflicts &&
        (!complete || !other.complete || added == other.added && removed == other.removed)

    companion object {
        /** What a computer says of the next step where there is no remote to go to. */
        private const val NO_REMOTE = "Add a Git remote named origin or set the upstream in Terminal."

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
                // The one reason that is as true of it once it is read whole.
                if (ship.remoteless && ship.reason == NO_REMOTE) "Only on this computer" else "", ship.programs?.allowed == false,
            )
        }

        /** Of each repository of the row [workspace], by its id. */
        internal fun all(answer: JSONObject, workspace: String): Map<String, RepositoryLook> {
            verify(answer.text("workspace") == workspace)
            val rows = answer.getJSONArray("repositories")
            return (0 until minOf(rows.length(), MOST)).mapNotNull { rows.opt(it) as? JSONObject }.mapNotNull { row ->
                val id = (row.opt("id") as? String)?.takeIf { it.safeLabel() } ?: return@mapNotNull null
                fun words(name: String) = (row.opt(name) as? String).orEmpty().take(2000)
                val waits = row.opt("allow") == true
                id to RepositoryLook(
                    words("branch"), row.optCount("files"), row.optCount("staged"), row.optCount("added"), row.optCount("removed"),
                    row.opt("complete") == true, row.optCount("ahead"), row.optCount("behind"), row.optCount("conflicts"),
                    words("paused").takeIf { it in OPERATIONS }.orEmpty(), (row.opt("pull") as? JSONObject)?.let { runCatching { it.pull() }.getOrNull() },
                    // That its programs wait for a yes is no problem of what is read, and has words of its own.
                    if (waits) "" else words("problem"), waits,
                )
            }.toMap()
        }
    }
}
