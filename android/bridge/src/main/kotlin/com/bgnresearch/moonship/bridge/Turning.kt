package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/* A conversation without a project becomes one, or goes into one there is. It stays on its computer and stays the same conversation. */

/** A folder of its own that an agent made in the conversation of [terminal], which has no project: it could be one. */
data class MadeThere(val terminal: Int, val folder: String, val name: String) {
    internal companion object {
        fun list(told: Any?): List<MadeThere> = (told as? JSONArray).objects().take(64).mapNotNull { row ->
            val folder = row.folder("folder").ifEmpty { return@mapNotNull null }
            (row.opt("terminal") as? Int)?.takeIf { it > 0 }?.let { MadeThere(it, folder, row.written("name").ifEmpty { folder.substringAfterLast('/') }) }
        }
    }
}

/** The conversation of [terminal] came into this project from none, and that can be taken back still. */
data class MovedThere(val terminal: Int, val folder: String,
    /** What of it stayed where it was, in the computer's words, and the same files by their names. */
    val left: String, val loose: List<String> = emptyList(),
    /** That folder; "" where it is not told. */
    val from: String = "") {
    internal companion object {
        fun list(told: Any?): List<MovedThere> = (told as? JSONArray).objects().take(64).mapNotNull { row ->
            (row.opt("terminal") as? Int)?.takeIf { it > 0 }?.let { MovedThere(it, row.folder("folder"), row.written("left"), row.optJSONArray("loose").strings().take(64), row.folder("from")) }
        }
    }
}

/** What a computer tells of such a conversation before anything is chosen. */
data class TurnLook(
    val can: Boolean,
    /** Why not now, in the computer's words. */
    val waits: String = "",
    /** A shell alone, which has nothing to go along. */
    val shell: Boolean = false,
    /** What people call its agent. */
    val agent: String = "",
    /** Where it works; "" where that cannot be told. */
    val now: String = "",
    /** The folders of its own, the one to be chosen first at the front. */
    val own: List<Own> = emptyList(),
    /** The project such a folder is of already, and the work in it. */
    val project: Its? = null,
    /** Files it made in a general folder, which stay there. */
    val loose: List<String> = emptyList(),
    /** Commands that stop with its agent's program. */
    val ends: List<String> = emptyList(),
    /** What becomes of the conversation in a folder that is none of its own. */
    val goes: Goes = Goes.Whole,
    /** Words that stand unsent at the program's prompt in a Terminal. */
    val prompt: String = "",
) {
    /** One of its folders: where it [works] now, or one that it made. */
    data class Own(val folder: String, val works: Boolean = false, val git: Boolean = false,
        /** What becomes of the conversation in this very one; null where the computer does not say it. */
        val goes: Goes? = null) {
        val name get() = folder.substringAfterLast('/')
    }

    /** What becomes of it in [folder]. */
    fun goes(folder: String): Goes = own.firstOrNull { it.folder == folder }?.let { it.goes ?: if (it.works) Goes.Stays else goes } ?: if (folder == now && folder.isNotEmpty()) Goes.Stays else goes
    data class Its(val id: String, val name: String, val work: String = "")
    enum class Goes {
        /** The agent is not touched: its folder stays the same. */
        Stays,
        /** It takes the whole conversation up there. */
        Whole,
        /** It goes on with a summary. */
        Summary;

        internal companion object {
            fun of(told: Any?): Goes? = when (told) {
                "stays" -> Stays
                "whole" -> Whole
                "summary" -> Summary
                else -> null
            }
        }
    }

    internal companion object {
        fun of(json: JSONObject) = TurnLook(json.opt("can") == true, json.written("waits"), json.opt("kind") == "shell", json.written("agent", 128), json.folder("now"),
            json.optJSONArray("own").objects().take(32).mapNotNull { row -> row.folder("folder").ifEmpty { null }?.let { Own(it, row.opt("how") == "works", row.opt("git") == true, Goes.of(row.opt("goes"))) } }
                .distinctBy { it.folder },
            json.optJSONObject("project")?.let { its -> its.written("id").ifEmpty { null }?.let { Its(it, its.written("name"), its.written("work")) } },
            json.optJSONArray("loose").strings().take(64), json.optJSONArray("ends").strings().take(16),
            Goes.of(json.opt("goes")) ?: Goes.Whole, json.written("prompt", 16_384))
    }
}

/** Where it goes on. */
sealed interface TurnTo {
    /** A folder of its own, as it is. */
    data class Own(val folder: String) : TurnTo
    /** A new folder, whose project is called [title]. */
    data class New(val folder: String, val title: String) : TurnTo
    /** A project there is, by its id, or one [work] in it. */
    data class Project(val id: String, val work: String = "") : TurnTo
    /** A new branch of a project there is. */
    data class Branch(val id: String) : TurnTo

    fun json(): JSONObject = when (this) {
        is Own -> JSONObject().put("to", "own").put("folder", folder)
        is New -> JSONObject().put("to", "new").put("folder", folder).put("title", title)
        is Project -> JSONObject().put("to", "project").put("id", id).apply { if (work.isNotEmpty()) put("work", work) }
        is Branch -> JSONObject().put("to", "branch").put("id", id)
    }
}

/** It goes on there: with [trust] as soon as the question that stands in it is answered. */
data class Turned(val trust: Boolean, val terminal: Int, val id: String,
    /** Those that work in the very same folder and came along. */
    val with: List<Int> = emptyList(),
    /** What of a folder that was made for it is not as it should be, in the computer's words. */
    val warning: String = "")

suspend fun ProjectDirectory.turnLook(terminal: Int): TurnLook = call("turn-look", terminal.toString()) { TurnLook.of(this) }

/** Moves it, once for each [key]. */
suspend fun ProjectDirectory.turn(terminal: Int, key: String, to: TurnTo): Turned {
    verify(key.length == 32 && key.hexId())
    return call("turn", terminal.toString(), key, to.json().toString()) {
        Turned(opt("state") == "trust", (opt("terminal") as? Int)?.takeIf { it > 0 } ?: terminal, written("id"),
            optJSONArray("with").let { all -> (0 until (all?.length() ?: 0)).mapNotNull { (all?.opt(it) as? Int)?.takeIf { one -> one > 0 } } }, written("warning"))
    }
}

/** Takes the move back, with those that came along. */
suspend fun ProjectDirectory.turnUndo(terminal: Int) { answer("turn-undo", terminal.toString()) }
