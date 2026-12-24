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
        Work
    }

    sealed interface Says {
        data class Plain(val words: String) : Says
        /** Who is at work there: nobody is kept from starting beside them. */
        data class Busy(val words: String) : Says
        /** The branch chosen, by the name the words give it, and what it starts from; none while that is not known. */
        data class Branch(val from: String?) : Says
    }
}

/** What the places say. Each sentence tells what happens to the files, and nothing the computer has not told. */
internal class StartWords(private val words: Words, locale: Locale) {
    private val turkish = locale.language == "tr"

    private fun say(id: Int, vararg values: Any) = words(id, values)

    /** A branch's name in a sentence: of a long one its two ends, by which it is known among those of its kind. */
    private fun short(name: String): String {
        val length = name.codePointCount(0, name.length)
        if (length <= 28) return name
        return name.substring(0, name.offsetByCodePoints(0, 14)) + "…" + name.substring(name.offsetByCodePoints(name.length, -13))
    }

    private fun from(name: String) = BranchWords.from(short(name), turkish)
    private fun on(name: String) = BranchWords.on(short(name), turkish)

    val folder get() = say(R.string.place_folder)
    val branch get() = say(R.string.place_branch)

    /** On what the work in a project's own folder goes on: the branch there, or the commit where it is on none; and how many files are not
     * committed, left out until the computer has counted them. */
    fun folder(head: Head?, changed: Int?): String {
        val files = when (val count = changed ?: 0) {
            0 -> say(R.string.place_files)
            else -> say(R.plurals.place_files_some, count)
        }
        return when (head) {
            is Head.Branch -> say(R.string.place_on, on(head.name), files)
            is Head.Commit -> say(R.string.place_on_commit, head.name, files)
            null -> files.replaceFirstChar(Char::uppercaseChar)
        }
    }

    /** A new branch that is not chosen. */
    fun branch(from: String?) = if (from == null) say(R.string.place_own_folder) else say(R.string.place_from_own_folder, from(from))

    /** One that is, before a word gives it its name. */
    fun unnamed(from: String?) = if (from == null) say(R.string.place_named) else say(R.string.place_named_from, from(from))

    /** What the branch starts from, beside its name; and the ending behind that which says from where, in the language that has one. */
    fun beside(base: String) = say(R.string.place_from, base) to BranchWords.from(base, turkish).drop(base.length)

    /** The folder of a work that is there already. */
    fun work(branch: String) = if (branch.isEmpty()) say(R.string.place_has) else say(R.string.place_on_has, on(branch))

    /** A folder that is the only place, and why there are no branches. */
    fun alone(folder: String, git: Boolean, busy: String?) = (busy?.let { "$it." } ?: say(R.string.place_itself, folder)) + " " +
        say(if (git) R.string.place_no_commit else R.string.place_no_git)

    /** Who is at work in a folder: up to two by name, more as a number. They wait only where every one of them does. None: nobody is. */
    fun busy(there: List<Worker>): String? {
        val waits = there.all { it.waits }
        return when {
            there.isEmpty() -> null
            there.size == 1 -> say(if (waits) R.string.place_waits else R.string.place_works, there[0].name)
            there.size == 2 && there[0].name != there[1].name ->
                say(if (waits) R.string.place_two_wait else R.string.place_two_work, there[0].name, there[1].name)
            else -> say(if (waits) R.plurals.place_some_wait else R.plurals.place_some_work, there.size)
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
