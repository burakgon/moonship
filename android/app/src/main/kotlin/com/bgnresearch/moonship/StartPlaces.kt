package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.WorkspaceProject
import java.util.Locale
import org.json.JSONObject

/** Where new work goes. */
internal sealed interface StartPlace {
    /** On a new branch from the project's default one. */
    data object Main : StartPlace
    /** On a new branch from the one of this name. */
    data class From(val name: String) : StartPlace
    /** In the project's own folder. */
    data object Folder : StartPlace
    /** In the folder an earlier work has, that of the row its page was opened from. */
    data object Row : StartPlace

    /** As it is kept on this phone. */
    val kept get() = when (this) {
        Main -> "main"
        is From -> "from:$name"
        Folder -> "folder"
        Row -> "row"
    }

    companion object {
        fun of(kept: String?): StartPlace? = when {
            kept == "main" -> Main
            kept == "folder" -> Folder
            kept == "row" -> Row
            kept?.startsWith("from:") == true -> From(kept.removePrefix("from:"))
            else -> null
        }
    }
}

/** What is checked out in a folder. */
internal sealed interface Head {
    data class Branch(val name: String) : Head
    /** On no branch: the commit, as short as Git writes it. */
    data class Commit(val name: String) : Head
}

/** An agent at work somewhere, by its own name and not by its tab's; [waits]: for the person. */
internal data class Worker(val name: String, val waits: Boolean = false)

/** One of the places new work can go to, as the card over the field shows it: what it is, and in one line what happens to the files there. */
internal data class StartHalf(val kind: Kind, val title: String, val says: Says, val chosen: Boolean = true,
    /** There is no other: nothing is chosen by a press on it. */
    val alone: Boolean = true,
    /** There are more branches to start from: they come with one press more. */
    val more: Boolean = false) {
    enum class Kind {
        /** The project's own folder, with the files that are in it now. */
        Folder,
        /** A new branch, which gets a folder of its own. */
        Branch,
        /** The folder of a work that is there already. */
        Work,
        /** Of work without a project: the person's own folder, */
        Home,
        /** or another one. */
        Other,
        /** Of a conversation that becomes a project: the folder it has of its own, */
        Own,
        /** or a new one. */
        Fresh
    }

    sealed interface Says {
        /** All there is to say, and shorter ways to say it for where that has no room. */
        data class Plain(val ways: List<String>) : Says {
            constructor(words: String) : this(listOf(words))
            val words get() = ways.first()
        }
        /** Who is at work there: nobody is kept from starting beside them. */
        data class Busy(val words: String) : Says
        /** The branch chosen, by the name the words give it, and what it starts from; none while that is not known. */
        data class Branch(val from: String?) : Says
        /** The same in several repositories: where it starts in them, in words from the fullest to the shortest. That is a branch's name where all start from one [base], else
         * how many there are. */
        data class Each(val from: List<String>, val base: String?) : Says
    }
}

/** What the places say. Each sentence tells what happens to the files, and nothing the computer has not told. */
internal class StartWords(private val words: Words, locale: Locale) {
    private val turkish = locale.language == "tr"

    private fun say(id: Int, vararg values: Any) = words(id, values)

    /** A branch's name in a sentence: of a long one its two ends, by which it is known among those of its kind. */
    private fun short(name: String, to: Int = 28): String {
        val length = name.codePointCount(0, name.length)
        if (length <= to) return name
        return name.substring(0, name.offsetByCodePoints(0, to / 2)) + "…" + name.substring(name.offsetByCodePoints(name.length, 1 - to / 2))
    }

    private fun from(name: String) = BranchWords.from(short(name), turkish)
    private fun on(name: String) = BranchWords.on(short(name), turkish)

    /** A pull request as what a branch starts from, by its name: "pull request #812". */
    fun pull(number: Int) = say(R.string.start_pull, "#$number")

    val folder get() = say(R.string.place_folder)
    val branch get() = say(R.string.place_branch)

    /** On what the work in a project's own folder goes on: the branch there, or the commit where it is on none; and how many files are not
     * committed, left out until the computer has counted them. */
    fun folder(head: Head?, changed: Int?): String = when (head) {
        is Head.Branch -> say(R.string.place_on, on(head.name), files(changed))
        is Head.Commit -> say(R.string.place_on_commit, head.name, files(changed))
        null -> files(changed).replaceFirstChar(Char::uppercaseChar)
    }

    /** The same, and with less room the branch alone. */
    fun folderWays(head: Head?, changed: Int?) = listOfNotNull(folder(head, changed), (head as? Head.Branch)?.let { say(R.string.start_half_on, on(it.name)) })

    private fun files(changed: Int?) = if (changed == null || changed == 0) say(R.string.place_files) else say(R.plurals.place_files_some, changed)

    /** A new branch that is not chosen. */
    fun branch(from: String?) = if (from == null) say(R.string.place_own_folder) else say(R.string.place_from_own_folder, from(from))

    /** The same, and with less room the branch alone it starts from. */
    fun branchWays(from: String?) = listOfNotNull(branch(from), from?.let { say(R.string.place_from_each, from(it)) })

    /** One that is, before a word gives it its name. */
    fun unnamed(from: String?) = if (from == null) say(R.string.place_named) else say(R.string.place_named_from, from(from))

    /** What the branch starts from, beside its name; and the ending behind that which says from where, in the language that has one. */
    fun beside(base: String) = say(R.string.place_from, base) to BranchWords.from(base, turkish).drop(base.length)

    // In several repositories.

    /** What the branch starts from in one of them. */
    fun start(base: String) = say(R.string.place_from, from(base))

    /** What the project's own folders are on, each by its name, and their files; more than [MOST_NAMED] of them are counted. */
    fun folders(there: List<Pair<Head?, String>>, changed: Int?): List<String> {
        val files = files(changed)
        val counted = if ((changed ?: 0) > 0) say(R.plurals.place_count_files, there.size, files) else say(R.plurals.place_count_own, there.size)
        if (there.size > MOST_NAMED) return listOf(counted)
        val on = there.filter { it.first != null }.groupBy({ it.first }, { it.second }).map { (head, within) ->
            say(R.string.place_each, if (head is Head.Commit) say(R.string.place_commit, head.name) else on((head as Head.Branch).name), words.listed(within))
        }
        return if (on.isEmpty()) listOf(files.replaceFirstChar(Char::uppercaseChar)) else listOf(say(R.string.place_on, on.joinToString(", "), files), counted)
    }

    /** Where a new branch starts in those that get it, as "from" is followed by it: from the fullest that can be said of it to the shortest. */
    fun starts(taking: List<StartSeveral.One>): List<String> {
        val groups = taking.groupBy({ it.from }, { it.short }).toList()
        val count = taking.size
        fun counted(from: String) = say(R.plurals.place_in_count, count, from)
        if (groups.size < 2) {
            val from = from(groups.firstOrNull()?.first ?: return emptyList())
            val whole = when {
                count == 1 -> say(R.string.place_in_alone, from, words.listed(groups[0].second))
                count <= MOST_NAMED -> say(R.string.place_in_names, from, words.listed(groups[0].second))
                else -> counted(from)
            }
            return listOf(whole, counted(from), from).filterIndexed { at, _ -> at != 1 || count in 2..MOST_NAMED }
        }
        val points = say(if (taking.any { it.commit }) R.plurals.place_points else R.plurals.place_bases, groups.size)
        return buildList {
            if (count <= MOST_NAMED) add(groups.joinToString(", ") { (from, within) -> say(R.string.place_each, from(from), words.listed(within)) })
            if (groups.size == 2) add(counted(say(R.string.place_two_bases, short(groups[0].first, 16), BranchWords.from(short(groups[1].first, 16), turkish))))
            add(counted(points))
            add(points)
        }
    }

    /** A new branch in several that is not chosen. */
    fun branches(starts: List<String>) = starts.map { say(R.string.place_from_each, it) }
    /** One that is, before a word gives it its name; and what it starts from, under its name. */
    fun unnamedEach(starts: List<String>) = starts.map { say(R.string.place_named_from_each, it) }
    fun besideEach(starts: List<String>) = starts.map { say(R.string.place_from, it) }

    /** What becomes of the files beside the repositories in a folder without Git: they go along, but for those that are too [large]. */
    fun along(some: Boolean, large: List<String>): List<String> = buildList {
        if (some) add(say(R.string.place_beside))
        if (large.isNotEmpty()) add(say(if (large.size == 1) R.string.place_large_one else R.string.place_large, words.listed(large)))
    }

    // What is no project of the list.

    val home get() = say(R.string.folder_home)
    val homeAbout get() = say(R.string.start_half_home)
    val another get() = say(R.string.start_another)
    fun anotherAbout(usual: String?) = usual?.let { say(R.string.start_half_another, it) } ?: say(R.string.start_half_any)
    /** The folder of a clone: as far as another computer has pushed it, or on the branch that is known to be its own. */
    fun cloned(from: String?, branch: String?) = from?.let { say(R.string.start_half_pushed, it) } ?: branch?.let { say(R.string.start_half_on, on(it)) } ?: say(R.string.start_half_default)
    /** A new branch of what is brought first: [base] is null where nobody knows yet what its default branch is called. */
    fun fresh(base: String?, chosen: Boolean): List<String> {
        if (base != null) return if (chosen) listOf(unnamed(base)) else branchWays(base)
        val from = say(R.string.start_half_from_default)
        return (if (chosen) listOf(R.string.place_named_from) else listOf(R.string.place_from_own_folder, R.string.place_from_each)).map { say(it, from).replaceFirstChar(Char::uppercaseChar) }
    }
    val plain get() = say(R.string.start_half_no_git)
    val hollow get() = say(R.string.start_half_hollow)

    // Of a conversation that becomes a project.

    val worksNow get() = say(R.string.turn_where_works)
    val madeHere get() = say(R.string.turn_where_made)
    /** There are [count] more of its own folders than the one this is said of. */
    fun more(how: String, count: Int) = say(R.string.turn_more, how, count)
    val newFolder get() = say(R.string.turn_new_folder)
    fun newAbout(git: Boolean) = say(if (git) R.string.turn_new_about else R.string.turn_new_about_plain)

    /** The folder of a work that is there already. */
    fun work(branch: String) = if (branch.isEmpty()) say(R.string.place_has) else say(R.string.place_on_has, on(branch))

    /** A folder that is the only place, and why there are no branches. Of several repositories [lacks] is the one that has no commit yet, "" where none of them has. */
    fun alone(folder: String, git: Boolean, busy: String?, lacks: String? = null) = (busy?.let { "$it." } ?: say(R.string.place_itself, folder)) + " " + when {
        !git -> say(R.string.place_no_git)
        lacks == null -> say(R.string.place_no_commit)
        lacks.isEmpty() -> say(R.string.place_no_commit_any)
        else -> say(R.string.place_no_commit_in, lacks)
    }

    /** Who is at work in a folder, or in the repositories [within] it: up to two by name, more as a number. They wait only where every one of them does. None: nobody is. */
    fun busy(there: List<Worker>, within: List<String> = emptyList()): String? {
        val waits = there.all { it.waits }
        val place = if (within.isEmpty()) say(R.string.place_there) else words.within(within)
        return when {
            there.isEmpty() -> null
            there.size == 1 -> say(if (waits) R.string.place_waits else R.string.place_works, there[0].name, place)
            there.size == 2 && there[0].name != there[1].name ->
                say(if (waits) R.string.place_two_wait else R.string.place_two_work, there[0].name, there[1].name, place)
            else -> say(if (waits) R.plurals.place_some_wait else R.plurals.place_some_work, there.size, place)
        }
    }
}

/** How a computer names the branch of new work after what it is called, by the project's settings, else by those of all its projects. */
internal data class BranchNaming(
    /** As `ms/{name}`, or `{user}/{name}`. */
    val pattern: String = "ms/{name}",
    /** The person's name on GitHub; empty where the computer has none. */
    val user: String = "",
) {
    /** None where only the computer can tell it: it names no person here. */
    fun name(title: String): String? = if (user.isEmpty() && "{user}" in pattern) null
        else pattern.replace("{user}", user).replace("{name}", WorkspaceProject.slug(title))

    companion object {
        /** Of all the settings a computer tells, these two are read and no more. */
        fun of(settings: JSONObject): BranchNaming {
            val told = listOf(settings, settings.optJSONObject("all"), settings.optJSONObject("defaults")).firstNotNullOfOrNull { it?.opt("branch") as? String }
            return BranchNaming(told?.takeIf { "{name}" in it } ?: BranchNaming().pattern, settings.opt("user") as? String ?: "")
        }
    }
}
