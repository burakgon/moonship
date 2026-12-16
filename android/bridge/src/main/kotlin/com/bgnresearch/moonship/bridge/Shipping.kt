package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/** A workspace's pull request, as `ship` and `pr` give it. */
data class PullRequest(val number: Int, val title: String, val url: String, val state: String, val checks: String)

/** One answer to "what is next here?" (`projects ship ID`). */
data class ShipStatus(
    val workspace: String, val branch: String, val head: String, val base: String,
    val files: Int, val added: Int, val removed: Int, val linesComplete: Boolean,
    val ahead: Int, val published: Boolean, val remote: String, val target: String, val repo: String,
    val refresh: Boolean, val checked: Boolean, val pr: PullRequest?, val next: String, val reason: String,
    /** Each changed file once with its lines, where the computer tells them (since 0.17). */
    val changes: List<ShipFile>? = null,
    /** This branch's own commits since its base, where the computer tells them (since 0.17). */
    val commits: OwnCommits? = null,
)

/** [added] and [removed] are null where the computer could not count a file's lines. */
data class ShipFile(
    val path: String, val from: String, val status: Char, val staged: Boolean, val unstaged: Boolean,
    val added: Int?, val removed: Int?,
)

data class OwnCommit(val key: String, val subject: String, val time: Long) {
    /** The same commit's key as a review's history gives it. */
    val reviewKey: String get() = ByteArray(32) { key.substring(it * 2, it * 2 + 2).toInt(16).toByte() }.base64()
}

/** [more] says there are older ones than [list] holds. */
data class OwnCommits(val key: String, val list: List<OwnCommit>, val more: Boolean, val added: Int, val removed: Int)

class PushPreview internal constructor(
    val workspace: String, internal val key: String, val branch: String, val head: String, val remote: String,
    val target: String, val destination: String, val setUpstream: Boolean, val hooks: Boolean, val signed: Boolean,
)

class PullForm internal constructor(
    val workspace: String, internal val key: String, val repo: String, val branch: String, val head: String,
    val target: String, val base: String, val title: String, val body: String, val draft: Boolean,
)

/** The form, or a pull request that is already there for this branch. */
class PullAnswer(val form: PullForm?, val existing: PullRequest?)

class CommitChoice internal constructor(
    val workspace: String, internal val key: String, val branch: String, val head: String,
    val staged: List<String>, val unstaged: List<String>?, val message: String, val hooks: Boolean, val signed: Boolean,
) {
    /** Computers before "Choosing the files of a commit" only commit what is staged. */
    val choosable get() = unstaged != null
    val paths get() = (staged + unstaged.orEmpty()).distinct()
}

/** Commit, push and pull request of a saved workspace through its computer
 * (`road-0170/ship/CONTRACT.md`). Never retries a write. */
class Shipping(private val send: suspend (Request) -> Reply) {
    private val directory = ProjectDirectory(send)

    companion object {
        const val TEXT = 24 * 1024
        const val TITLE = 512
        fun validTitle(title: String) = title.safeLabel(TITLE) && '\n' !in title && title == title.trim()
        fun validText(text: String) = text.length <= TEXT && '\u0000' !in text &&
            validated { text.encodeToByteArray(throwOnInvalidSequence = true).size <= TEXT }
    }

    /** Null when the computer is older than shipping. */
    suspend fun status(workspace: String, refresh: Boolean = false): ShipStatus? = try {
        val args = if (refresh) arrayOf("ship", workspace, "--refresh") else arrayOf("ship", workspace)
        directory.call(*args) { ship(workspace) }
    } catch (error: LinkException) {
        if (error.older()) null else throw error
    }

    suspend fun pushPreview(workspace: String): PushPreview = directory.call("push", workspace) {
        PushPreview(workspace, receipt(), text("branch"), text("head"), text("remote"), text("target"),
            text("destination"), flag("setUpstream"), flag("hooks"), flag("signed"))
    }

    suspend fun push(preview: PushPreview): String =
        directory.call("push", preview.workspace, preview.key) { text("message") }

    suspend fun pullForm(workspace: String): PullAnswer = directory.call("pr", workspace) {
        if (has("created")) PullAnswer(null, getJSONObject("pr").pull())
        else PullAnswer(PullForm(workspace, receipt(), text("repo"), text("branch"), text("head"), text("target"),
            text("base"), text("title"), text("body"), flag("draft")), null)
    }

    /** True in `created` when this call opened it, false when one was there. */
    suspend fun openPull(form: PullForm, draft: Boolean, title: String, body: String): Pair<Boolean, PullRequest> {
        verify(validTitle(title) && validText(body))
        return directory.call("pr", form.workspace, form.key, if (draft) "draft" else "ready", title, body) {
            flag("created") to getJSONObject("pr").pull()
        }
    }

    suspend fun commitPreview(workspace: String): CommitChoice = directory.call("commit", workspace) {
        val staged = paths("paths")
        val unstaged = if (has("unstaged")) paths("unstaged") else null
        val message = optString("message", "").takeIf { it.length <= TEXT && '\u0000' !in it }.orEmpty()
        CommitChoice(workspace, receipt(), text("branch"), text("head"), staged, unstaged, message,
            flag("hooks"), flag("signed"))
    }

    /** With [paths], exactly those files as they are on disk; without, what is staged. */
    suspend fun commit(choice: CommitChoice, message: String, paths: List<String>? = null): String {
        verify(message.isNotBlank() && validText(message))
        if (paths != null) verify(choice.choosable && paths.isNotEmpty() && paths.all { it in choice.paths })
        val args = listOf("commit", choice.workspace, choice.key, message) +
            if (paths == null) emptyList() else listOf("--") + paths
        return directory.call(*args.toTypedArray()) { text("message") }
    }
}

private fun LinkException.older() = failure == Failure.Ended || failure == Failure.Unsupported ||
    failure == Failure.Remote && detail in setOf(
        "malformed request", "Unknown Projects command.",
        "Check the connection and update Moonship on this computer to use Projects.",
    )

private fun JSONObject.flag(name: String) = has(name) && (get(name) as? Boolean ?: throw LinkException(Failure.Invalid))

private fun JSONObject.paths(name: String): List<String> {
    val values: JSONArray = getJSONArray(name)
    verify(values.length() <= 10_000, Failure.Overflow)
    return List(values.length()) { i ->
        val path = values.get(i) as? String ?: throw LinkException(Failure.Invalid)
        path.also { verify(it.safeLabel(4096)) }
    }
}

private fun JSONObject.pull(): PullRequest {
    val number = count("number")
    val url = text("url")
    verify(url.startsWith("https://") && url.safeLabel(2048))
    val state = text("state").takeIf { it in setOf("open", "draft", "merged", "closed") } ?: "open"
    val checks = optString("checks", "none").takeIf { it in setOf("passing", "failing", "running", "none") } ?: "none"
    return PullRequest(number, text("title").take(512), url, state, checks)
}

private fun JSONObject.ship(workspace: String): ShipStatus {
    verify(text("workspace") == workspace)
    val next = text("next").takeIf { it in setOf("commit", "push", "open", "view", "delete", "none") } ?: "none"
    val pr = if (isNull("pr")) null else getJSONObject("pr").pull()
    return ShipStatus(
        workspace, text("branch"), text("head"), text("base"), count("files"), count("added"), count("removed"),
        flag("linesComplete"), count("ahead"), flag("published"), text("remote"), text("target"), text("repo"),
        flag("refresh"), flag("checked"), pr, next, text("reason").take(1024),
        if (has("changes") && !isNull("changes")) shipFiles(getJSONArray("changes")) else null,
        if (has("commits") && !isNull("commits")) getJSONObject("commits").own() else null,
    )
}

private fun JSONObject.lines(name: String) = if (!has(name) || isNull(name)) null else count(name)

private fun shipFiles(rows: JSONArray): List<ShipFile> {
    verify(rows.length() <= 10_000, Failure.Overflow)
    return List(rows.length()) { i ->
        val row = rows.get(i) as? JSONObject ?: throw LinkException(Failure.Invalid)
        val path = row.text("path").also { verify(it.safeLabel(4096)) }
        val status = row.text("status").singleOrNull() ?: throw LinkException(Failure.Invalid)
        ShipFile(path, row.optString("from", "").take(4096), status, row.flag("staged"), row.flag("unstaged"),
            row.lines("added"), row.lines("removed"))
    }
}

private fun String.key() = also { verify(length == 64 && all { it in '0'..'9' || it in 'a'..'f' }) }

private fun JSONObject.own(): OwnCommits {
    val rows = getJSONArray("list")
    verify(rows.length() <= 10_000, Failure.Overflow)
    val list = List(rows.length()) { i ->
        val row = rows.get(i) as? JSONObject ?: throw LinkException(Failure.Invalid)
        OwnCommit(row.text("key").key(), row.text("subject").take(2048), row.number("time"))
    }
    return OwnCommits(text("key").key(), list, flag("more"), count("added"), count("removed"))
}
