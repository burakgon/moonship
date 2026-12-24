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
    /** Since 0.29: the step the button names (`pull`, `update`, `replace` and `continue` beside [next]'s), null before. */
    val step: String? = null,
    /** One line about [step], or why there is none. */
    val why: String = "",
    /** The remote copy's commits this branch lacks, the base's new ones and how Git names that base here. */
    val behind: Int = 0,
    val baseNew: Int = 0,
    val baseFrom: String = "",
    /** The remote copy is an older version of this branch: a push takes its place. */
    val rewritten: Boolean = false,
    /** The merge, rebase, cherry-pick or revert Git waits in. */
    val paused: GitPaused? = null,
    /** The repository has no remote (0.29's last round): nowhere to push, so no step names a push or its count. */
    val remoteless: Boolean = false,
    /** Git's stash entry of what was kept when the person last switched away from this branch, while it is there (0.29). */
    val kept: String? = null,
    /** Whether the folder is a Git repository at all. */
    val git: Boolean = true,
    /** The newest commits of a branch that has none of its own, as the base itself has none (0.29). */
    val recent: List<OwnCommit> = emptyList(),
    /** What of the repository's own runs programs, such as its hooks; none where it has no such thing, or a computer does not say (0.29). */
    val programs: OwnPrograms? = null,
) {
    companion object {
        /** What is left of a repository whose folder is gone, of which its computer reads nothing. */
        fun gone(workspace: String) = ShipStatus(workspace, branch = "", head = "", base = "", files = 0, added = 0, removed = 0, linesComplete = true, ahead = 0,
            published = false, remote = "", target = "", repo = "", refresh = false, checked = false, pr = null, next = "none", reason = "", step = "none", git = false)
    }

    /** Something for Changes to show: files, commits to push or to pull, a pull request, or a Git operation that waits. */
    val anything get() = files > 0 || ahead > 0 || behind > 0 || rewritten || pr != null || paused != null

    /** The base the branch's commits are counted from, as the computer names it; none where that is the branch itself, or there is none, as
     * on the main branch of a repository without a remote. */
    val since: String? get() = base.takeIf { it.isNotEmpty() && it != branch }

    /** No step comes next, by this computer's own words. */
    private val still get() = step == "none" || step == null && next == "none"

    /** What there is to say of the next step: what it is about, or why there is none. What kept GitHub from being asked goes before what the
     * computer alone can tell, as in the window. */
    val about: String get() = if (why.isEmpty() || still && reason.isNotEmpty()) reason else why

    /** This answer with why GitHub could not be asked, where it says nothing of that itself: the computer's own look never does. */
    fun missing(words: String?): ShipStatus = if (words == null || reason.isNotEmpty() || checked) this else copy(reason = words)

    /** This answer with what GitHub said last. The computer's own look says nothing of GitHub, and a pull request must not go from the screen
     * each time a file changes: it stays until GitHub is asked again. The window joins the two the same way. */
    fun with(seen: ShipSeen?): ShipStatus {
        val there = seen?.status ?: return this
        if (checked || branch != there.branch || remote != there.remote || target != there.target || repo != there.repo) return this
        var state = copy(checked = true, pr = there.pr)
        val calm = files == 0 && reason.isEmpty() && paused == null
        if (seen.place == place) {
            state = state.copy(ahead = there.ahead, published = there.published, base = there.base, commits = there.commits)
            // With files to commit it said nothing of what comes after them.
            if (there.next != "commit" && calm) return state.copy(next = there.next, step = there.step, reason = there.reason, why = there.why)
        }
        // An open pull request is what comes next, before an update.
        val open = there.pr?.state == "open" || there.pr?.state == "draft"
        return if (open && calm && (still || step == "update")) state.copy(next = "view", step = step?.let { "view" }, why = "") else state
    }

    /** Where a branch's commits go and how far they got: what GitHub said of the branch holds while this is the same. */
    data class Place(val branch: String, val head: String, val remote: String, val target: String, val repo: String, val ahead: Int, val published: Boolean)

    val place get() = Place(branch, head, remote, target, repo, ahead, published)
}

/** What GitHub said last of a workspace, and how far its commits had got as its computer knew it just before. */
class ShipSeen private constructor(internal val status: ShipStatus, internal val place: ShipStatus.Place) {
    companion object {
        /** None where the look did not reach GitHub. [local] is the computer's own look, right before it. */
        fun of(status: ShipStatus, local: ShipStatus): ShipSeen? = if (status.checked) ShipSeen(status, local.place) else null
    }
}

/** The repository's own programs, which only Moonship's window on a computer allows: until then Git takes no step from here. */
data class OwnPrograms(
    val allowed: Boolean,
    /** Hooks alone, and no setting that names a program. */
    val hooks: Boolean,
)

/** What Git is in the middle of (0.29). [kinds] says, for each of [conflicts], what the two sides did to it. [byHand]: the computer puts Git's
 * markers back also into a file whose conflict was resolved by hand, as one does that tells which files hold them. */
data class GitPaused(
    val operation: String, val onto: String, val branch: String, val at: Int, val of: Int,
    val conflicts: List<String>, val unresolved: List<String>, val kinds: List<String>, val settled: List<Settled>, val byHand: Boolean = false,
) {
    /** A file settled since Git stopped: which side it [took] (Git's ours or theirs, deleted or edited), and whether Undo can put it back. */
    data class Settled(val path: String, val took: String, val kind: String, val undo: Boolean)

    fun kind(path: String) = conflicts.indexOf(path).takeIf { it >= 0 }?.let { kinds.getOrNull(it) } ?: "both-changed"
    fun settled(path: String) = settled.firstOrNull { it.path == path }
}

/** A preview of one of 0.29's Git steps: its [key] binds the yes to the branch as the preview found it. */
class GitPreview internal constructor(val workspace: String, val verb: String, internal val key: String, val json: JSONObject)

/** What a discard kept: Git's stash entry, and how it is named there. No entry where nothing was left to keep. */
data class Discarded(val stash: String?, val label: String, val message: String)

/** [added] and [removed] are null where the computer could not count a file's lines. */
data class ShipFile(
    val path: String, val from: String, val status: Char, val staged: Boolean, val unstaged: Boolean,
    val added: Int?, val removed: Int?,
)

/** [pushed]: whether the branch's remote has it already; none from a computer that does not say (before 0.31). */
data class OwnCommit(val key: String, val subject: String, val time: Long, val pushed: Boolean? = null) {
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
    /** Of the last commit, to amend it: the remote's branch that has it already, "" where none has. */
    val on: String = "",
) {
    /** Computers before "Choosing the files of a commit" only commit what is staged. */
    val choosable get() = unstaged != null
    val paths get() = (staged + unstaged.orEmpty()).distinct()
}

/** The branches of a workspace's folder as `branches` tells them, the key binding Switch to what was seen (0.29). */
class Branches internal constructor(
    val workspace: String, internal val key: String, val current: String,
    /** How many files are changed and not committed; one of before 0.31 says only that some are. */
    val changed: Int,
    val local: List<String>, val remote: List<String>,
    /** The branches checked out in another folder, which Git lets no second one have, each with that folder. */
    val held: Map<String, String>,
)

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

    /** What waits in each repository of the row [workspace], by its id, in one look that asks no server; none from a computer that knows no such look. */
    suspend fun looks(workspace: String): Map<String, RepositoryLook>? = try {
        directory.call("ship", workspace, "--repositories") { RepositoryLook.all(this, workspace) }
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

    /** The preview of `pull`, `update`, `continue`, `abort`, `resolve`, `discard` or `push` (0.29). */
    suspend fun preview(verb: String, workspace: String): GitPreview {
        verify(verb in setOf("pull", "update", "continue", "abort", "resolve", "discard", "push"))
        return directory.call(verb, workspace) { GitPreview(workspace, verb, receipt(), this) }
    }

    /** Says yes to what [preview] showed, with what more the step takes; the computer's sentence on what was done. */
    suspend fun confirm(preview: GitPreview, vararg more: String): String {
        verify(more.all { it.isNotEmpty() && it.length <= 4096 && '\u0000' !in it })
        return directory.call(preview.verb, preview.workspace, preview.key, *more) { optString("message", "").take(1024) }
    }

    /** As the window's panel does where nothing is asked first: the preview read, then yes to it at once. */
    suspend fun take(verb: String, workspace: String, vararg more: String): String = confirm(preview(verb, workspace), *more)

    /** Keeps [paths] in Git's stash, then puts them back as the last commit has them; without any, all that [preview] showed. */
    suspend fun discard(preview: GitPreview, paths: List<String> = emptyList()): Discarded {
        verify(preview.verb == "discard" && paths.size <= 10_000 && paths.all { it.safeLabel(4096) })
        val own = own(preview, paths)
        val named = (own?.second ?: paths).let { if (it.isEmpty()) emptyList() else listOf("--") + it }
        return directory.call("discard", preview.workspace, own?.first ?: preview.key, *named.toTypedArray()) {
            val stash = if (has("kept")) text("kept").also { verify((it.length == 40 || it.length == 64) && it.hexId()) } else null
            Discarded(stash, if (stash == null) "" else text("stash").take(512), optString("message", "").take(1024))
        }
    }

    /** The keys of [paths] alone, or of all that [preview] showed, with their names: a yes to them holds while an agent
     * writes other files. None where the computer gives no file a key of its own (0.40), or where they are too many. */
    private fun own(preview: GitPreview, paths: List<String>): Pair<String, List<String>>? {
        val rows = preview.json.optJSONArray("files")?.let { rows -> List(rows.length()) { rows.optJSONObject(it) ?: return null } } ?: return null
        val ours = rows.filter { paths.isEmpty() || it.optString("path") in paths || it.optString("from").ifEmpty { null } in paths }
        val keys = ours.map { it.optString("key").takeIf(String::isKey) ?: return null }
        val names = ours.flatMap { listOf(it.optString("from"), it.optString("path")) }.filter(String::isNotEmpty)
        return if (keys.size in 1..BY_FILE && names.all { it.safeLabel(4096) }) keys.joinToString(",") to names else null
    }

    /** Asks the remote what it has now, as Fetch does; the computer's sentence on what came. */
    suspend fun fetch(workspace: String): String = directory.call("fetch", workspace) { optString("message", "").take(1024) }

    /** Brings a discard back from Git's stash. */
    suspend fun restore(workspace: String, stash: String): String {
        verify((stash.length == 40 || stash.length == 64) && stash.hexId())
        return directory.call("restore", workspace, stash) { optString("message", "").take(1024) }
    }

    /** Amend Last Commit's preview: what is staged now and the last commit's message (0.29). */
    suspend fun amendPreview(workspace: String): CommitChoice = directory.call("amend", workspace) {
        val message = optString("message", "").takeIf { it.length <= TEXT && '\u0000' !in it }.orEmpty()
        CommitChoice(workspace, receipt(), text("branch"), text("head"), paths("paths"), null, message, flag("hooks"), flag("signed"),
            (opt("on") as? String).orEmpty().take(512))
    }

    /** The last commit made anew with what is staged and [message]. */
    suspend fun amend(choice: CommitChoice, message: String): String {
        verify(message.isNotBlank() && validText(message))
        return directory.call("amend", choice.workspace, choice.key, message) { text("message") }
    }

    suspend fun branches(workspace: String): Branches = directory.call("branches", workspace) {
        val held = HashMap<String, String>()
        optJSONObject("held")?.let { all -> for (name in all.keys().asSequence().take(1000)) (all.opt(name) as? String)?.let { held[name.take(4096)] = it.take(4096) } }
        Branches(workspace, receipt(), text("current"), if (opt("changed") == true) 1 else optCount("changed"), words("local"), words("remote"), held)
    }

    /** Switches to [to]: a new branch where [new], the changes kept aside where [keep], else carried along. */
    suspend fun switch(branches: Branches, to: String, new: Boolean, keep: Boolean): String {
        verify(to.safeLabel(256) && '\n' !in to)
        val how = listOfNotNull("new".takeIf { new }, if (keep) "keep" else "carry")
        return directory.call("switch", branches.workspace, branches.key, to, *how.toTypedArray()) { text("message") }
    }

    /** 0.31: whole files into the index or out of it; an older computer says it does not know the word. */
    suspend fun stage(workspace: String, paths: List<String>, on: Boolean): String {
        verify(paths.isNotEmpty() && paths.size <= 10_000 && paths.all { it.safeLabel(4096) })
        return directory.call(if (on) "stage" else "unstage", workspace, "--", *paths.toTypedArray()) { optString("message", "").take(1024) }
    }

    suspend fun stageAll(workspace: String, on: Boolean): String =
        directory.call(if (on) "stage-all" else "unstage-all", workspace) { optString("message", "").take(1024) }

    /** The branch's commits after the newest [skip], at most [count] (0.31); whether there are more. [base]: what they are counted from. */
    suspend fun log(workspace: String, skip: Int, count: Int, base: String?): Pair<List<OwnCommit>, Boolean> {
        verify(skip >= 0 && count in 1..200)
        val args = listOfNotNull("log", workspace, skip.toString(), count.toString(), base?.takeIf { it.isNotEmpty() })
        return directory.call(*args.toTypedArray()) { optJSONArray("commits").newest() to (opt("more") == true) }
    }

    /** What a hook printed that refused the last step here, while the computer keeps it (0.31); none where it keeps nothing. */
    suspend fun refused(workspace: String): String? =
        directory.call("refused", workspace) { (opt("output") as? String)?.takeIf { it.isNotBlank() } }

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

internal fun JSONObject.pull(): PullRequest {
    val number = count("number")
    val url = text("url")
    verify(url.startsWith("https://") && url.safeLabel(2048))
    val state = text("state").takeIf { it in setOf("open", "draft", "merged", "closed") } ?: "open"
    val checks = optString("checks", "none").takeIf { it in setOf("passing", "failing", "running", "none") } ?: "none"
    return PullRequest(number, (opt("title") as? String).orEmpty().take(512), url, state, checks)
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
        step = (opt("step") as? String)?.takeIf { it in STEPS } ?: if (has("step")) "none" else null,
        why = (opt("why") as? String).orEmpty().take(1024),
        behind = optCount("behind"), baseNew = optCount("baseNew"),
        baseFrom = (opt("baseFrom") as? String).orEmpty().take(512),
        rewritten = opt("rewritten") == true,
        paused = (opt("paused") as? JSONObject)?.paused(),
        remoteless = opt("remoteless") == true,
        kept = ((opt("kept") as? JSONObject)?.opt("stash") as? String)?.takeIf { (it.length == 40 || it.length == 64) && it.hexId() },
        git = opt("git") != false,
        recent = optJSONArray("recent").newest(),
        programs = (opt("programs") as? JSONObject)?.programs(),
    )
}

/** The repository's own programs, where there is one: a list of none says that nothing runs. */
private fun JSONObject.programs(): OwnPrograms? {
    val rows = optJSONArray("list") ?: return null
    val list = (0 until minOf(rows.length(), 200)).mapNotNull { rows.opt(it) as? JSONObject }
    return if (list.isEmpty()) null else OwnPrograms(opt("allowed") == true, list.all { it.opt("hook") == true })
}

/** What Git can be in the middle of. */
internal val OPERATIONS = setOf("merge", "rebase", "cherry-pick", "revert")

private val STEPS = setOf("commit", "push", "open", "view", "delete", "pull", "update", "replace", "continue", "none")

internal fun JSONObject.optCount(name: String) = ((opt(name) as? Number)?.toLong() ?: 0L).coerceIn(0L, Int.MAX_VALUE.toLong()).toInt()

private fun JSONObject.words(name: String, most: Int = 10_000): List<String> {
    val values = optJSONArray(name) ?: return emptyList()
    verify(values.length() <= most, Failure.Overflow)
    return (0 until values.length()).mapNotNull { (values.opt(it) as? String)?.takeIf { path -> path.safeLabel(4096) } }
}

private fun JSONObject.paused(): GitPaused? {
    val operation = (opt("operation") as? String)?.takeIf { it in OPERATIONS } ?: return null
    val rows = optJSONArray("settled")
    val settled = if (rows == null) emptyList() else (0 until minOf(rows.length(), 10_000)).mapNotNull { i ->
        val row = rows.opt(i) as? JSONObject ?: return@mapNotNull null
        val path = (row.opt("path") as? String)?.takeIf { it.safeLabel(4096) } ?: return@mapNotNull null
        val took = (row.opt("took") as? String)?.takeIf { it in setOf("ours", "theirs", "deleted", "edited") } ?: return@mapNotNull null
        GitPaused.Settled(path, took, (row.opt("kind") as? String).orEmpty(), (row.opt("undo") as? Boolean) ?: (took != "edited"))
    }
    return GitPaused(operation, (opt("onto") as? String).orEmpty().take(512), (opt("branch") as? String).orEmpty().take(512),
        optCount("at"), optCount("of"), words("conflicts"), words("unresolved"), words("kinds"), settled, byHand = optJSONArray("marked") != null)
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

/** How many files are discarded each by its own key, as the window does; more go by the key of all that changed. */
private const val BY_FILE = 100

private fun String.isKey() = length == 64 && all { it in '0'..'9' || it in 'a'..'f' }
private fun String.key() = also { verify(isKey()) }

/** The commits of a list that 0.29 and later add to an answer; one that is not whole is left out and the others stay. */
private fun JSONArray?.newest(): List<OwnCommit> = if (this == null) emptyList() else (0 until minOf(length(), 200)).mapNotNull { i ->
    val row = opt(i) as? JSONObject ?: return@mapNotNull null
    val key = (row.opt("key") as? String)?.takeIf { it.isKey() } ?: return@mapNotNull null
    OwnCommit(key, (row.opt("subject") as? String).orEmpty().take(2048), (row.opt("time") as? Number)?.toLong()?.coerceAtLeast(0) ?: 0, row.opt("pushed") as? Boolean)
}

private fun JSONObject.own(): OwnCommits {
    val rows = getJSONArray("list")
    verify(rows.length() <= 10_000, Failure.Overflow)
    val list = List(rows.length()) { i ->
        val row = rows.get(i) as? JSONObject ?: throw LinkException(Failure.Invalid)
        OwnCommit(row.text("key").key(), row.text("subject").take(2048), row.number("time"), row.opt("pushed") as? Boolean)
    }
    return OwnCommits(text("key").key(), list, flag("more"), count("added"), count("removed"))
}
