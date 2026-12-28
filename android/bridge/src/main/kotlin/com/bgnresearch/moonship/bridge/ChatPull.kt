package com.bgnresearch.moonship.bridge

import org.json.JSONObject

/** A pull request of a conversation, and how it stands (0.51). */
data class ChatPull(val url: String, val repo: String, val number: Long,
    /** It is of the repository that the conversation works in. */
    val own: Boolean,
    val title: String,
    /** "open", "draft", "merged" or "closed"; none where nothing is known of it. */
    val state: String,
    val base: String,
    /** The commit that the person saw, for a merge. */
    val head: String,
    val add: Long, val del: Long, val checks: Checks?, val conflict: Boolean,
    val next: Step?,
    /** The ways its repository can be merged into, the usual one first. */
    val methods: List<String>) {
    data class Checks(val of: Int, val passed: Int, val failed: Int, val running: Int)
    /** What stands in its way first. */
    enum class Step(val word: String) { Resolve("resolve"), Ready("ready"), Fix("fix"), Merge("merge") }

    /** Whether something of it can still change. */
    val stands get() = state == "open" || state == "draft"
    /** "#3", or "server #3" of another repository; as GitLab writes it, "!3". */
    val name: String get() {
        val sign = if ("/merge_requests/" in url) "!" else "#"
        return if (own || repo.isEmpty()) "$sign$number" else "${repo.substringAfterLast('/')} $sign$number"
    }

    companion object {
        fun of(json: JSONObject): ChatPull? {
            val url = json.written("url", 2048).takeIf { it.startsWith("https://") } ?: return null
            fun count(of: JSONObject, name: String) = (of.tally(name) ?: 0).coerceIn(0, 999_999_999)
            val checks = json.optJSONObject("checks")?.let { Checks(count(it, "of").toInt(), count(it, "passed").toInt(), count(it, "failed").toInt(), count(it, "running").toInt()) }?.takeIf { it.of > 0 }
            val methods = json.optJSONArray("methods").strings().filter { it in WAYS }
            val state = json.written("state").takeIf { it in STATES }.orEmpty()
            return ChatPull(url, json.written("repo"), json.tally("number")?.takeIf { it > 0 } ?: return null, json.opt("own") == true, json.written("title", 500), state, json.written("base"),
                json.written("head"), count(json, "add"), count(json, "del"), checks, json.opt("conflict") == true,
                Step.entries.firstOrNull { it.word == json.written("next") }?.takeIf { it != Step.Merge || methods.isNotEmpty() }, methods)
        }

        private val WAYS = setOf("merge", "squash", "rebase")
        private val STATES = setOf("open", "draft", "merged", "closed")
    }
}
