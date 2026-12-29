package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

// What a chat tells since 0.54, and what can be asked of it: another agent goes on in it, the tasks that write there, what it changed
// in each repository, and which program stopped a turn.

/** An agent that has a conversation in this chat: it goes on here at a press, with what was said since. */
data class ChatHad(
    /** What a request names it by: the agent, or one of its profiles. */
    val agent: String, val name: String) {
    internal companion object {
        fun of(json: JSONObject) = json.written("agent", 256).ifEmpty { null }?.let { ChatHad(it, json.written("name", 256).ifEmpty { it }) }
    }
}

/** A scheduled task that writes into this chat. */
data class ChatTask(val id: String, val name: String,
    /** When it runs, in its computer's words: "Every weekday at 09:00". */
    val whenever: String,
    /** In milliseconds since 1970; none of one that is paused or whose times are over. */
    val next: Long?, val paused: Boolean, val runs: Boolean, val last: Last?) {
    /** What became of its last run, by its word: "done", "failed", "missed"; and why, in words. */
    data class Last(val at: Long, val end: String, val why: String)

    internal companion object {
        fun of(json: JSONObject): ChatTask? {
            val id = json.written("id", 256).ifEmpty { return null }
            val last = json.optJSONObject("last")?.let { last -> last.written("end", 40).ifEmpty { null }?.let { Last(last.tally("at") ?: 0, it, last.written("why")) } }
            return ChatTask(id, json.written("name"), json.written("when"), json.tally("next")?.takeIf { it > 0 }, json.opt("paused") == true, json.opt("runs") == true, last)
        }
    }
}

/** What the whole conversation changed in one of the repositories it works in. */
data class ChatRepository(val id: String, val name: String, val folder: String, val branch: String?,
    /** How many files, and lines put in and taken out; none where Git keeps the states no longer. */
    val files: Int?, val added: Int?, val removed: Int?, val pull: Pull?) {
    /** [state]: "open", "merged", "closed", "draft"; empty where nothing tells. */
    data class Pull(val number: Int, val url: String, val state: String)

    internal companion object {
        fun of(json: JSONObject): ChatRepository? {
            val folder = json.folder("folder").ifEmpty { return null }
            fun count(name: String) = json.tally(name)?.coerceAtMost(Int.MAX_VALUE.toLong())?.toInt()
            val pull = json.optJSONObject("pull")?.let { pull ->
                val number = pull.tally("number")?.toInt()?.takeIf { it > 0 }
                val url = pull.written("url")
                if (number == null || url.isEmpty()) null else Pull(number, url, pull.written("state", 40))
            }
            return ChatRepository(json.written("id").ifEmpty { folder }, json.written("name").ifEmpty { folder }, folder, json.written("branch").ifEmpty { null },
                count("files"), count("add"), count("del"), pull)
        }
    }
}

/** Who stopped a turn, where that was no person: a program in one of its computer's Terminals. */
data class ChatStopper(val terminal: Int?, val name: String?) {
    internal companion object {
        fun of(json: JSONObject?) = json?.takeIf { it.opt("as") == "agent" }?.let { ChatStopper((it.opt("terminal") as? Int)?.takeIf { n -> n > 0 }, it.written("name", 256).ifEmpty { null }) }
    }
}

val ChatItem.stopper: ChatStopper? get() = if (kind == "turn") ChatStopper.of(json.optJSONObject("stopper")) else null

/** The agents that were here before the one there now, the last first. */
val ChatState.had: List<ChatHad> get() = json.optJSONArray("had").objects().mapNotNull(ChatHad::of)
val ChatState.tasks: List<ChatTask> get() = json.optJSONArray("tasks").objects().mapNotNull(ChatTask::of)
/** The size at which it compacts by itself, where one smaller than its room is set. */
val ChatState.compacts: Long? get() = json.optJSONObject("context")?.tally("compacts")?.takeIf { it > 0 && it < (of ?: Long.MAX_VALUE) }

/** What came of a wish that another agent goes on in the chat. */
sealed interface ChatHandOver {
    /** It goes on. [terminal]: in another than the one it was in. */
    data class Goes(val name: String, val terminal: Int?) : ChatHandOver
    /** These run beside the one there and end with it: the person says whether they may. */
    data class Ends(val what: List<String>) : ChatHandOver
}

/** Has the agent [to] go on in this chat, which begins anew for it with all that was said. [ends]: what runs beside the one there may end. */
suspend fun ChatLine.goesOn(to: String, ends: Boolean = false): ChatHandOver {
    if (!connected) throw LinkException(Failure.Offline)
    val told = try {
        ask(JSONObject().put("do", "agent").put("to", to).apply { if (ends) put("ends", true) }, again = false)
    } catch (refused: ChatRefusal) {
        if (ends || refused.ends.isEmpty()) throw refused
        return ChatHandOver.Ends(refused.ends)
    }
    return ChatHandOver.Goes(told.written("name", 256).ifEmpty { to }, (told.opt("terminal") as? Int)?.takeIf { it > 0 })
}

/** Pauses a scheduled task of it ("pause"), has it go on ("resume") or run now ("run"), or takes it away ("remove"). */
suspend fun ChatLine.task(id: String, act: String) {
    if (!connected) throw LinkException(Failure.Offline)
    ask(JSONObject().put("do", "task").put("id", id).put("act", act), again = false)
}

/** What it changed in each repository of its work. */
suspend fun ChatLine.repositories(): List<ChatRepository> =
    ask(JSONObject().put("do", "repositories"), again = false).optJSONArray("repositories").objects().mapNotNull(ChatRepository::of).take(64)

/** The whole words of the skill or command at [path]; none from a program that has only its names. */
suspend fun ChatLine.skill(path: String): String? = ask(JSONObject().put("do", "commands").put("path", path), again = false).opt("text") as? String

/** The address that a sign-in to a server came back to, whole: the answer says how its servers stand then. */
suspend fun ChatLine.finishSignIn(server: String, address: String): JSONObject =
    ask(JSONObject().put("do", "mcp").put("server", server).put("act", "finish").put("address", address), again = false)

/** The keys of a start as its computer takes them, before the words that name each as `⟦NAME:TOKEN⟧`. */
suspend fun ProjectDirectory.startKeys(token: String, keys: Map<String, String>) {
    val all = JSONArray(keys.toSortedMap().map { (name, value) -> JSONObject().put("name", name).put("value", value) })
    answer("start-keys", token, JSONObject().put("secrets", all).toString())
}
