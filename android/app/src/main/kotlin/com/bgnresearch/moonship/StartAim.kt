package com.bgnresearch.moonship

import androidx.annotation.StringRes
import com.bgnresearch.moonship.bridge.BranchBase
import com.bgnresearch.moonship.bridge.Looked
import com.bgnresearch.moonship.bridge.RepositoryPlace
import java.util.Locale
import org.json.JSONObject

/* What new work is for: a project of a computer's list, or what becomes one as the button is pressed, or none. */

/** The three ways to begin, in the order they stand in. */
internal enum class StartKind(@StringRes val words: Int) { Project(R.string.start_project), New(R.string.start_new_kind), None(R.string.start_none) }

/** Where a folder goes that a start makes. */
internal data class StartPut(
    /** The folder it goes into; null: where new projects go on its computer. */
    val parent: String? = null,
    /** What it is called there; null: as the project's name is spelled. */
    val leaf: String? = null,
    /** A person chose it: one more copy of what is there already is meant. */
    val own: Boolean = false,
) {
    fun json(): JSONObject = JSONObject().putOpt("parent", parent).putOpt("leaf", leaf).put("own", own)

    companion object {
        fun of(json: JSONObject?) = if (json == null) StartPut() else StartPut(json.opt("parent") as? String, json.opt("leaf") as? String, json.optBoolean("own"))
    }
}

/** A project of another computer that a repository was chosen by: that one has what was not pushed. */
internal data class StartFrom(val computer: String, val root: String) {
    fun json(): JSONObject = JSONObject().put("computer", computer).put("root", root)

    companion object {
        fun of(json: JSONObject?) = json?.let { StartFrom(it.optString("computer"), it.optString("root")) }?.takeIf { it.computer.isNotEmpty() && it.root.isNotEmpty() }
    }
}

/** What new work is for where that is no project of the list. The computer it is on is the draft's. */
internal sealed interface StartAim {
    /** A folder that is no project yet. */
    data class Folder(val folder: String, val git: Boolean = false, val origin: String = "") : StartAim {
        val name get() = folder.substringAfterLast('/')
    }

    /** A repository, which is cloned first. */
    data class Repository(
        /** With the branch or the pull request its address leads to. */
        val place: RepositoryPlace,
        /** Its address as it was typed, for it to be mended; "" where it was chosen in a list. */
        val typed: String = "",
        val put: StartPut = StartPut(),
        val from: StartFrom? = null,
        /** Why the last try to clone it ended, and what Git said. */
        val failed: String = "",
        val detail: String = "",
    ) : StartAim {
        /** What a computer is told to clone. */
        val address get() = typed.ifEmpty { "https://${place.origin}.git" }
    }

    /** A project that only another computer has, with no address it could be cloned from. */
    data class Lost(val name: String, val from: StartFrom, val git: Boolean) : StartAim

    /** A new folder, called after the name the draft has. */
    data class New(val put: StartPut = StartPut()) : StartAim

    /** No project: a folder as it is; null: the home folder. */
    data class Loose(val folder: String? = null) : StartAim

    fun json(): JSONObject = when (this) {
        is Folder -> JSONObject().put("is", "folder").put("folder", folder).put("git", git).put("origin", origin)
        is Repository -> JSONObject().put("is", "repository").put("origin", place.origin).putOpt("branch", place.branch).putOpt("pull", place.pull).put("typed", typed)
            .put("put", put.json()).putOpt("from", from?.json()).put("failed", failed).put("detail", detail)
        is Lost -> JSONObject().put("is", "lost").put("name", name).put("from", from.json()).put("git", git)
        is New -> JSONObject().put("is", "new").put("put", put.json())
        is Loose -> JSONObject().put("is", "none").putOpt("folder", folder)
    }

    /** The same on another computer: a folder of the one before is none there. */
    fun elsewhere(): StartAim = when (this) {
        is Repository -> copy(put = StartPut(), failed = "", detail = "")
        is New -> New(StartPut(leaf = put.leaf))
        is Loose -> Loose()
        is Folder, is Lost -> this
    }

    companion object {
        /** None where it cannot be read: then the words are for no project yet. */
        fun of(json: JSONObject?): StartAim? = when (json?.optString("is")) {
            "folder" -> json.optString("folder").ifEmpty { null }?.let { Folder(it, json.optBoolean("git"), json.optString("origin")) }
            "repository" -> RepositoryPlace.of(json.optString("origin"))?.let { place ->
                Repository(place.copy(branch = json.opt("branch") as? String, pull = json.opt("pull") as? Int), json.optString("typed"), StartPut.of(json.optJSONObject("put")),
                    StartFrom.of(json.optJSONObject("from")), json.optString("failed"), json.optString("detail"))
            }
            "lost" -> StartFrom.of(json.optJSONObject("from"))?.let { Lost(json.optString("name"), it, json.optBoolean("git")) }
            "new" -> New(StartPut.of(json.optJSONObject("put")))
            "none" -> Loose(json.opt("folder") as? String)
            else -> null
        }
    }
}

/** What an address was about beside its repository, where that repository is a project of the list already: a branch of its own goes on from it. */
internal data class StartAbout(val branch: String = "", val pull: Int? = null) {
    fun json(): JSONObject = JSONObject().put("branch", branch).putOpt("pull", pull)

    /** Whether the branch [name] of that repository is the one: what an address says behind it is a folder in it, for no branch is called so beside it. */
    fun isOn(name: String) = pull == null && name.isNotEmpty() && (branch == name || branch.startsWith("$name/"))

    /** With the branch alone, where a project with these [bases] has that one: its own, or as its remote had it. */
    fun among(bases: List<BranchBase>): StartAbout =
        bases.map { it.name.removePrefix("origin/") }.filter(::isOn).maxByOrNull(String::length)?.let { copy(branch = it) } ?: this

    /** What of it is there, as a computer [looked]: which part of an address is the branch only that can tell, and the words stand for it as long as it did not. Null where it has neither. */
    fun found(looked: Looked?): StartAbout? = when {
        looked == null -> this
        looked.lacks -> null
        pull == null && looked.branch.isNotEmpty() -> copy(branch = looked.branch)
        else -> this
    }

    companion object {
        fun of(json: JSONObject?) = json?.let { StartAbout(it.optString("branch"), it.opt("pull") as? Int) }
        fun of(place: RepositoryPlace) = StartAbout(place.branch.orEmpty(), place.pull).takeIf { place.branch != null || place.pull != null }
    }
}

/** Under what words wait that were written and not sent: each project has its own, and so has a repository with the branch or the pull request it is about, on whichever computer,
 * a folder, a new project, and the work without one in each folder. */
internal object StartKey {
    const val NEW = "new"

    fun of(computer: String?, root: String?, aim: StartAim?): String = when (aim) {
        null -> if (root == null) "" else "in:$computer:$root"
        is StartAim.Folder -> "folder:$computer:${aim.folder}"
        is StartAim.Lost -> "lost:$computer:${aim.name}"
        is StartAim.Repository -> of(aim.place)
        is StartAim.New -> NEW
        is StartAim.Loose -> loose(computer) + aim.folder.orEmpty()
    }

    fun of(place: RepositoryPlace) = "repository:${place.origin}:${place.pull?.let { "#$it" } ?: place.branch.orEmpty()}".lowercase(Locale.ROOT)

    /** What the keys of all work without a project on a [computer] begin with. */
    fun loose(computer: String?) = "none:$computer:"
}
