package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/** A project on its way to a computer (0.50): its repository is being brought there. It is in no list of projects before it stands there. */
data class Coming(
    /** What the project will be known by once it is there. */
    val id: String,
    /** What whoever began it knows it by. */
    val key: String,
    val folder: String,
    val title: String,
    /** Where it comes from, as "github.com/charmbracelet/gum". */
    val address: String,
    /** The chat or the Terminal it was begun with, whose words wait for it; none where nothing was written. */
    val terminal: Int?,
    val state: State,
    /** Why it did not come, in a sentence of the computer's, and what Git said. */
    val why: String = "",
    val detail: String = "",
    /** Something was written that goes once it is there. */
    val words: Boolean = false,
    /** Since which second, by its computer's clock; null where that does not tell. */
    val since: Long? = null,
    /** A person stopped it: that is why it did not come. */
    val stopped: Boolean = false,
) {
    enum class State {
        Cloning,
        /** It is there, and asks whether its folder is trusted before anything is started in it. */
        Trust,
        Stopping,
        /** It did not come, or was stopped. What was written is kept for it. */
        Failed;

        internal companion object {
            /** A word of a later version is a way of being on its way. */
            fun of(word: Any?) = when (word) {
                "failed" -> Failed
                "trust" -> Trust
                "stopping" -> Stopping
                else -> Cloning
            }
        }
    }

    internal companion object {
        /** Those of a computer's list. One that does not read is left out by itself. */
        fun list(told: Any?): List<Coming> {
            val all = told as? JSONArray ?: return emptyList()
            return (0 until minOf(all.length(), 256)).mapNotNull { runCatching { of(all.getJSONObject(it)) }.getOrNull() }.distinctBy { it.id }
        }

        private fun of(json: JSONObject) = with(json) {
            Coming(text("id").also { verify(it.safeLabel()) }, optString("key"), text("folder").also { verify(it.startsWith('/') && it.safeLabel(4096)) },
                text("title").take(512).also { verify(it.isNotBlank()) }, optString("address").take(2048), (opt("terminal") as? Int)?.takeIf { it > 0 },
                State.of(opt("state")), optString("why").take(1024), optString("detail").take(16_384), opt("words") == true,
                (opt("since") as? Number)?.toLong()?.takeIf { it > 0 }, opt("stopped") == true)
        }
    }
}

/** How far a project on its way is. */
data class ComingNow(
    val state: Coming.State,
    /** Of the whole, 0 to 100; null where nothing can be said of it. */
    val percent: Int?,
    /** The server that is waited for, while nothing comes from it; else "". */
    val waits: String,
    /** Why it did not come, and what Git said. */
    val why: String = "",
    val detail: String = "",
    /** What was asked for, whole, */
    val order: BeginOrder? = null,
    /** and all that was written for it and not sent, in order: both for the page that comes back. */
    val said: List<String> = emptyList(),
    /** A person stopped it: that is why it did not come. */
    val stopped: Boolean = false,
    /** The files of what was [said] that reached that computer, by their paths there. */
    val files: List<String> = emptyList(),
)

/** What [ComingNow] says of the one that [Coming.id] names. The computer tells no more of its own accord than that it goes on: who shows it asks once a second. */
suspend fun ProjectDirectory.coming(id: String): ComingNow = call("coming", id) {
    ComingNow(Coming.State.of(opt("state")), (opt("percent") as? Number)?.toInt()?.takeIf { it in 0..100 }, optString("waits").take(256),
        written("why"), written("detail", 16_384), (opt("order") as? JSONObject)?.let(BeginOrder::of), optJSONArray("said").strings(), opt("stopped") == true,
        optJSONArray("attached").objects().map { it.folder("path") }.filter(String::isNotEmpty))
}
