package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/* A start that makes, brings or adds its project first. Its computer gets the whole order at once and carries it out once, whether or not this phone is still there: with the
 * same key it answers what became of it, so that a phone which lost its connection asks again. */

/** What is asked of a computer for a project it does not have yet. */
data class BeginOrder(
    val kind: Kind,
    /** Exactly this one, or it says why not. */
    val folder: String,
    /** Of a new one: its name, as it was typed. */
    val title: String = "",
    /** Of a clone: where from, and the branch or the pull request it is about. */
    val address: String = "",
    val branch: String = "",
    val pull: Int? = null,
    /** Where its first work goes; none: in its folder. */
    val place: LastStart.Place? = null,
    /** The computer a clone was chosen from, which has the project with what was not pushed. */
    val from: From? = null,
    /** What starts in it once it is there; none: it is only made, brought or added. */
    val start: First? = null,
) {
    enum class Kind(internal val word: String) { New("new"), Clone("clone"), Add("add") }

    data class From(val computer: String, val root: String, val secrets: List<SecretFile> = emptyList())

    data class First(
        /** As a start names it: `chat:claude`, a profile's word; "" for a Terminal without an agent. */
        val agent: String,
        val words: String = "",
        val model: String = "",
        val effort: String = "",
        /** The agent's own model, whatever its profile says. */
        val plain: Boolean = false,
        val name: String = "",
        /** Files that go with the words and are on that computer already, by their paths there, */
        val files: List<String> = emptyList(),
        /** and those that are still on their way to it. */
        val awaits: List<Awaited> = emptyList(),
    )

    /** A file by its name, and whoever sends it. */
    data class Awaited(val name: String, val from: String)

    fun json(): JSONObject = JSONObject().put("kind", kind.word).put("folder", folder).some("title", title).some("address", address).some("branch", branch).putOpt("pull", pull)
        .putOpt("place", when (place) {
            LastStart.Place.Branch -> "branch"
            LastStart.Place.Folder -> "folder"
            null -> null
        }).putOpt("from", from?.let { JSONObject().put("computer", it.computer).put("root", it.root).put("private", JSONArray(it.secrets.map(SecretFile::json))) })
        .putOpt("start", start?.let { first ->
            JSONObject().put("agent", first.agent).some("words", first.words).some("model", first.model).some("effort", first.effort).apply { if (first.plain) put("default", true) }
                .some("name", first.name).apply {
                    if (first.files.isNotEmpty()) put("files", JSONArray(first.files))
                    if (first.awaits.isNotEmpty()) put("awaits", JSONArray(first.awaits.map { JSONObject().put("name", it.name).put("from", it.from) }))
                }
        })

    companion object {
        /** The most a computer takes at once. */
        const val MOST = 64 * 1024

        private fun JSONObject.some(field: String, words: String) = apply { if (words.isNotEmpty()) put(field, words) }

        /** As a computer gives one back, or as this phone kept it: none where it cannot be read. */
        fun of(json: JSONObject): BeginOrder? {
            val kind = Kind.entries.firstOrNull { it.word == json.opt("kind") } ?: return null
            val folder = json.folder("folder").ifEmpty { return null }
            return BeginOrder(kind, folder, json.written("title"), json.written("address", 4096), json.written("branch"), (json.opt("pull") as? Int)?.takeIf { it > 0 },
                LastStart.Place.of(json.opt("place")), json.optJSONObject("from")?.let { from ->
                    from.folder("root").ifEmpty { null }?.let { From(from.written("computer"), it, SecretFile.list(from.optJSONArray("private"))) }
                }, json.optJSONObject("start")?.let { first ->
                    First(first.written("agent"), first.written("words", MOST), first.written("model"), first.written("effort"), first.opt("default") == true, first.written("name"),
                        first.optJSONArray("files").strings(), first.optJSONArray("awaits").objects().map { Awaited(it.written("name"), it.written("from")) })
                })
        }
    }
}

/** What became of an order: with [coming] a clone goes on there. */
data class Begun(val id: String, val folder: String, val coming: Boolean, val terminal: Int?, val git: Boolean, val commit: Boolean, val warning: String)

/** Gives an order under a [key] made for it: 32 digits, the same ones for as long as it is not known what became of it. */
suspend fun ProjectDirectory.begin(key: String, order: BeginOrder): Begun {
    val told = order.json().toString()
    verify(key.length == 32 && key.hexId())
    verify(told.encodeToByteArray().size <= BeginOrder.MOST, Failure.Overflow)
    return call("begin", key, told) {
        val terminal = (opt("terminal") as? Int)?.takeIf { it > 0 }
        Begun(written("id"), text("folder").also { verify(it.wholeFolder()) }, opt("state") == "coming", terminal, opt("git") != false, opt("commit") != false, written("warning"))
    }
}

/** A file its order waits for has got there. */
suspend fun ProjectDirectory.beginFile(key: String, name: String, path: String) { answer("begin-file", key, name, path) }

/** Stops it, and comes back once it is stopped: true where it came too late and the project is there. */
suspend fun ProjectDirectory.comingStop(id: String): Boolean = call("coming-stop", id) { opt("late") == true }

/** The page has the order back, or a person put it away: the computer lets go of it. */
suspend fun ProjectDirectory.comingDone(id: String) { answer("coming-done", id) }

/** Work in [folder] of no project: [agent] as a start names it, with what is said of its model, or a Terminal alone. */
suspend fun ProjectDirectory.without(folder: String, agent: String?, choice: List<String> = emptyList(), task: String? = null): Started {
    verify(ProjectDirectory.validPath(folder))
    verify(task == null || agent != null && task.isNotBlank() && '\u0000' !in task && task.encodeToByteArray().size <= TASK_LIMIT)
    val args = listOf("temp", folder) + (agent?.let { listOf("--agent", it) + choice }.orEmpty()) + (task?.let { listOf("--task", it) }.orEmpty())
    return call(*args.toTypedArray()) { Started(number("terminal").also { verify(it in 1..Int.MAX_VALUE.toLong()) }.toInt(), "", written("warning")) }
}
