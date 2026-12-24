package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Deletion
import com.bgnresearch.moonship.bridge.Kept
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.RepositoryLoss

/** What is said of a piece of work before it is deleted: what nobody has any more, what goes, and what stays. Where it has several repositories each sentence names
 * those it is about, up to three of them; with one nothing has a name. [all]: those that the list has for it. */
internal class LossWords(private val words: Words, private val all: List<ProjectRepository> = emptyList()) {
    private fun say(id: Int, vararg values: Any) = words(id, values)

    /** What is lost for good: what Git ignores, and what was made or changed beside the repositories, of which it knows nothing. */
    fun lost(seen: Deletion): List<String> {
        val parts = seen.repositories
        val all = seen.lost.size + seen.more
        val ignored = when {
            parts.size > 1 -> files(ofEach(parts), parts.sumOf { it.atStake })
            parts.size == 1 -> files(parts[0].lost, parts[0].atStake)
            seen.loose.isEmpty() -> files(seen.lost, all)
            else -> null
        }
        val beside = files(seen.loose, all - parts.sumOf { it.atStake })
        return listOfNotNull(ignored?.let { say(R.string.home_lost, it) },
            beside?.let { say(if (parts.size > 1) R.string.delete_loose else R.string.delete_loose_one, it) })
    }

    /** The first of [names], and how many there are besides them of [all]. */
    private fun files(names: List<String>, all: Int): String? {
        val shown = names.take(SHOWN).joinToString(", ") { visibleText(it) }.ifEmpty { return null }
        return if (all > SHOWN) say(R.string.remove_and_more, shown, all - SHOWN) else shown
    }

    /** Of each repository one before a second of any, by the repository they are in. */
    private fun ofEach(parts: List<RepositoryLoss>): List<String> =
        (0 until SHOWN).flatMap { n -> parts.indices.filter { n < parts[it].lost.size }.map { it to n } }.take(SHOWN)
            .sortedWith(compareBy({ it.first }, { it.second })).map { (of, n) -> parts[of].name + "/" + parts[of].lost[n] }

    private val RepositoryLoss.atStake get() = lost.size + more

    /** Those whose folder was gone before: the computer tells of the others alone, and nothing is deleted of these. */
    private fun missing(seen: Deletion): List<String> =
        if (seen.folder != "deleted" || seen.repositories.isEmpty()) emptyList()
        else all.filter { one -> seen.repositories.none { it.id == one.id } }.map { visibleText(it.name) }

    fun gone(seen: Deletion): String? {
        val names = missing(seen)
        return when (names.size) {
            0 -> null
            1 -> say(if (endsInS(names[0])) R.string.delete_gone_s else R.string.delete_gone, names[0])
            else -> say(R.string.delete_gone_all, of(names))
        }
    }

    /** What becomes of the folder and the branch. */
    fun goes(seen: Deletion): String = when {
        seen.folder == "missing" -> say(R.string.delete_missing)
        seen.folder == "shared" -> say(R.string.delete_shared)
        seen.folder != "deleted" -> say(R.string.delete_kept)
        seen.repositories.size > 1 -> goes(seen.repositories)
        missing(seen).isNotEmpty() -> goes(seen.repositories[0])
        seen.branch.isEmpty() -> say(R.string.home_folder_goes)
        seen.commits > 0 -> say(R.plurals.home_branch_stays, seen.commits, visibleText(seen.branch))
        else -> say(R.string.home_both_go)
    }

    /** The same of the only one that is still there. */
    private fun goes(one: RepositoryLoss): String = visibleText(one.name).let { name ->
        when {
            one.branch.isEmpty() -> say(R.string.delete_folder_of_goes, name)
            one.commits > 0 -> say(R.string.delete_folder_of_goes_alone, name, visibleText(one.branch), say(R.plurals.delete_nowhere, one.commits))
            else -> say(R.string.delete_both_of_go, name)
        }
    }

    /** A branch goes with its folder unless it has commits that are nowhere else. */
    private fun goes(parts: List<RepositoryLoss>): String {
        val (stay, go) = parts.filter { it.branch.isNotEmpty() }.partition { it.commits > 0 }
        if (go.size == parts.size) return say(R.string.delete_all_go, ofThe(parts))
        val branches = (go + stay).map { visibleText(it.branch) }
        if (branches.isEmpty()) return say(R.string.delete_folders_of_go, ofThe(parts))
        // Elsewhere than in their names they are one branch, and are said as one.
        val branch = branches.distinct().singleOrNull()
        val gone = when {
            go.isEmpty() -> null
            go.size == 1 -> say(R.string.delete_one_goes, whose(go[0]), visibleText(go[0].branch))
            branch != null -> say(R.string.delete_branch_goes, branch, within(go))
            else -> say(R.string.delete_branches_go, ofThe(go))
        }
        val nowhere = say(R.plurals.delete_nowhere, stay.sumOf { it.commits })
        val stays = when {
            stay.isEmpty() -> null
            stay.size == 1 && gone != null && branch != null -> say(R.string.delete_whose_stays, whose(stay[0]), nowhere)
            stay.size == 1 -> say(R.string.delete_one_stays, whose(stay[0]), visibleText(stay[0].branch), nowhere)
            branch != null -> if (gone == null) say(R.string.delete_branch_stays, branch, within(stay), nowhere) else say(R.string.delete_it_stays, within(stay), nowhere)
            else -> say(if (gone == null) R.string.delete_branches_stay else R.string.delete_branches_stay_too, ofThe(stay), nowhere)
        }
        return say(R.string.delete_folders_go, listOfNotNull(gone, stays).joinToString("; "))
    }

    /** What Git's stash keeps of what is not committed. */
    fun stash(seen: Deletion): String? {
        if (seen.repositories.size < 2 && missing(seen).isEmpty()) return if (seen.uncommitted > 0) say(R.plurals.delete_stash, seen.uncommitted) else null
        val with = seen.repositories.filter { it.uncommitted > 0 }.ifEmpty { return null }
        val sum = with.sumOf { it.uncommitted }
        if (with.size > MOST_NAMED) return say(R.plurals.delete_stash_count, sum, with.size)
        return say(R.plurals.delete_stash_of, sum, words.listed(with.mapIndexed { at, part ->
            say(if (at == 0) R.plurals.delete_stash_first else R.string.delete_stash_next, part.uncommitted, visibleText(part.name))
        }))
    }

    private fun endsInS(name: String) = name.endsWith('s', ignoreCase = true)
    private fun whose(part: RepositoryLoss) = visibleText(part.name).let { say(if (endsInS(it)) R.string.delete_whose_s else R.string.delete_whose, it) }
    private fun within(parts: List<RepositoryLoss>) = words.within(parts.map { visibleText(it.name) })
    private fun ofThe(parts: List<RepositoryLoss>) = of(parts.map { visibleText(it.name) })
    private fun of(names: List<String>) = if (names.size > MOST_NAMED) say(R.plurals.delete_of_count, names.size) else say(R.string.delete_of, words.listed(names))

    private companion object {
        /** So many of the files that are lost have their names said. */
        const val SHOWN = 4
    }
}

/** What the computer kept of a workspace that was deleted, by its names there; null where nothing of it is left. */
internal fun Kept.words(): String? {
    fun kept(stash: String, branch: String) = listOf(stash, branch).filter { it.isNotEmpty() }.joinToString(", ") { visibleText(it) }
    val all = if (repositories.size < 2) kept(stash, branch) else repositories.mapNotNull { one ->
        kept(one.stash, one.branch).ifEmpty { null }?.let { visibleText(one.name) + ": " + it }
    }.joinToString("; ")
    return all.ifEmpty { null }
}
