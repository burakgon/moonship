package com.bgnresearch.moonship.bridge

import org.json.JSONObject

/** One of several that were given the same task: what it changed since it began, where that can be told. */
data class AbreastOne(val id: String, val name: String, val changed: Changed?) {
    data class Changed(val files: Int, val added: Int, val removed: Int)

    internal companion object {
        fun of(json: JSONObject): AbreastOne? {
            val id = json.written("id").ifEmpty { return null }
            fun count(field: String) = json.tally(field)?.coerceAtMost(9_999_999)?.toInt()
            val files = count("files")
            val added = count("added")
            val removed = count("removed")
            return AbreastOne(id, json.written("name"), if (files == null || added == null || removed == null) null else Changed(files, added, removed))
        }
    }
}

/** What the person chose among them, as the computer is told it. */
enum class AbreastChoice(internal val word: String) {
    /** This one is kept, and the others are nothing it is compared with any more. */
    Keep("keep"),
    /** All of them stay, each as work of its own. */
    Apart("apart"),
    /** Neither, after all. */
    Again("again"),
}

/** Those that work on the same task as [workspace], with what each changed. Only read. */
suspend fun ProjectDirectory.abreast(workspace: String): List<AbreastOne> =
    call("abreast", workspace) { optJSONArray("workspaces").objects().mapNotNull(AbreastOne::of).take(64) }

/** One write. Answers the others by their ids: they are in the list as they were, and are put away as any workspace is. */
suspend fun ProjectDirectory.choose(workspace: String, choice: AbreastChoice): List<String> =
    call("abreast", workspace, choice.word) { optJSONArray("others").strings().filter { it.isNotEmpty() } }

/** What a chat tells of its end: what its agent said last, and how the tests ended that ran last, with whether they passed. */
data class ChatLast(val answer: String, val ran: String?, val well: Boolean) {
    companion object {
        /** None from a chat whose program does not tell that yet. */
        fun of(brief: JSONObject): ChatLast? = brief.optJSONObject("last")?.let { last ->
            ChatLast(last.written("answer", 8_192).trim(), last.written("ran").ifEmpty { null }, last.opt("well") == true)
        }
    }
}
