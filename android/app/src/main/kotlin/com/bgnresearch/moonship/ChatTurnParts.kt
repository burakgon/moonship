package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ProjectRepository
import org.json.JSONObject

/** What a turn tells of one Git repository of its project (docs/chat.md). */
internal class ChatTurnPart(place: JSONObject?, counts: JSONObject) {
    /** Its id, its name in the project's list and its folder: empty where the project had it alone as the turn began. */
    val id = place.words("id")
    val name = place.words("name")
    val folder = place.words("folder")
    /** How many files it changed there, as far as that was counted, and by how many lines. */
    val files: Int? = (counts.opt("files") as? Number)?.toInt()
    val added = counts.optInt("add")
    val removed = counts.optInt("del")
    /** The way to the one it changed there, where it was one (0.49). */
    val file: String? = place.words("file").ifEmpty { null }
    /** A checkpoint of the files from before the turn is kept there. */
    val kept = place.words("before").isNotEmpty()
    /** Why none is. */
    val why: String? = place.words("why").ifEmpty { null }
    /** The trees that its checkpoints kept as it began, which is its base where one is told, and as it ended. */
    val began: String? = place.words("base").ifEmpty { place.words("before") }.ifEmpty { null }
    val ended: String? = place.words("after").ifEmpty { null }

    private fun JSONObject?.words(name: String) = (this?.opt(name) as? String)?.trim().orEmpty()
}

/** What a turn changed in all repositories of its project together. */
internal data class ChatTurnChange(
    val files: Int = 0, val added: Int = 0, val removed: Int = 0,
    /** The names of those where it changed any, as a button says them, where the project has several. */
    val within: List<String> = emptyList(),
)

/** The files of one repository, as going back to before a message finds them. */
internal data class ChatFilesBack(
    val name: String = "", val folder: String = "",
    /** Why they stay as they are, where no checkpoint of before is kept; empty where nothing says it. */
    val stays: String? = null,
    /** The chat works in it: there all that changed since goes back, and in the others what the turns that go had changed. */
    val own: Boolean = false,
)

/** What a turn tells of each repository: of the one the chat's folder is in first, as a turn always told it, then of the others in the project's order. */
internal val ChatItem.parts: List<ChatTurnPart> get() {
    val first = json.optJSONObject("checkpoint")
    val others = first?.optJSONArray("others")
    return listOf(ChatTurnPart(first, json)) + (0 until (others?.length() ?: 0)).mapNotNull { others?.optJSONObject(it) }.map { ChatTurnPart(it, it) }
}

/** What a button and a row under this turn call the repository with this [name] beside the others. */
internal fun ChatItem.short(name: String): String = RepositoryWords.short(name, parts.map { it.name })

internal val ChatItem.changed: ChatTurnChange get() {
    val all = parts
    val changed = all.filter { (it.files ?: 0) > 0 }
    // The only one goes without its name.
    val within = if (all.size > 1) changed.map { it.name }.filter { it.isNotEmpty() }.map(::short) else emptyList()
    return ChatTurnChange(changed.sumOf { it.files ?: 0 }, changed.sumOf { it.added }, changed.sumOf { it.removed }, within)
}

/** The way to the one file this turn changed, as its computer tells it. */
internal val ChatItem.onlyFile: String? get() = parts.singleOrNull { (it.files ?: 0) > 0 }?.takeIf { it.files == 1 }?.file

/** The same by what was done in it, where an older computer does not tell: the file that all its edits went into. */
internal fun onlyFile(steps: List<ChatItem>): String? =
    steps.filter { it.kind == "step" && it.state == "done" && it.json.optString("verb") == "edit" }.flatMapTo(HashSet(), ::filesOf).singleOrNull()

/** What becomes of the files of each repository as [message] and all after it go: each goes back to where the first of the turns that go began, among those
 * it is told in. [here]: the folder the chat works in. With one repository there is one, without a name. */
internal fun List<ChatItem>.filesBack(message: ChatItem, here: String): List<ChatFilesBack> {
    fun String.holds(path: String) = (path.trimEnd('/') + "/").startsWith(trimEnd('/') + "/")
    // Each by its folder; "" is that of the one the chat works in, which has no name in a turn from before the project had another.
    val all = LinkedHashMap<String, ChatFilesBack>()
    for (turn in this) if (turn.kind == "turn" && turn.at > message.at) turn.parts.forEachIndexed { i, part ->
        val own = part.folder.isEmpty() || i == 0 && part.folder.holds(here)
        val before = all[if (own) "" else part.folder]
        all[if (own) "" else part.folder] = when {
            before == null -> ChatFilesBack(part.name, part.folder, if (part.kept) null else part.why.orEmpty(), own)
            before.name.isEmpty() -> before.copy(name = part.name, folder = part.folder)
            else -> before
        }
    }
    return all.values.toList()
}

/** Which repositories the files can go back in, and why they stay in the others, in the words of the note that says so afterwards; none where there are not
 * several, or they go back in none. */
internal fun whereFilesGoBack(all: List<ChatFilesBack>): Say? {
    val back = all.filter { it.stays == null }.map { it.name }
    if (all.size < 2 || back.isEmpty()) return null
    val said = arrayListOf<Any>(Say.of(if (back.size == 1) R.string.repository_back_one else R.string.repository_back, RepositoryWords.listed(back)))
    for (one in all) if (one.stays != null) {
        said += " "
        said += Say.theirs("Those in ${one.name} stay as they are" + if (one.stays.isEmpty()) "." else ": ${one.stays}")
    }
    return Say.all(*said.toTypedArray())
}

/** What becomes of a person's own changes as the files go back in several repositories; none where there are not several. */
internal fun whatGoesBack(all: List<ChatFilesBack>): Say? {
    if (all.size < 2) return null
    val back = all.filter { it.stays == null }
    val own = back.firstOrNull { it.own }?.let { visibleText(it.name) }
    val beside = back.filter { !it.own }.map { it.name }
    val one = beside.size == 1
    return when {
        own == null -> Say.of(if (one) R.string.repository_rewind_beside_one else R.string.repository_rewind_beside, RepositoryWords.listed(beside))
        beside.isEmpty() -> Say.of(R.string.repository_rewind_own, own)
        else -> Say.of(if (one) R.string.repository_rewind_one else R.string.repository_rewind, own, RepositoryWords.listed(beside))
    }
}

/** What [turn] changed as it can be looked at: for each repository where it changed a file the trees its checkpoints kept. [repositories] are those of its
 * project now. None where one of them did not keep both ends, or is no more of the project: then it could not be shown whole. */
internal fun turnParts(turn: ChatItem, repositories: List<ProjectRepository>): List<Pair<ProjectRepository, ChatTurnPart>>? {
    val changed = turn.parts.filter { (it.files ?: 0) > 0 }
    if (changed.isEmpty() || changed.any { it.name.isEmpty() || it.began == null || it.ended == null }) return null
    return changed.map { part -> (repositories.firstOrNull { it.id == part.id } ?: repositories.firstOrNull { it.folder == part.folder } ?: return null) to part }
}
