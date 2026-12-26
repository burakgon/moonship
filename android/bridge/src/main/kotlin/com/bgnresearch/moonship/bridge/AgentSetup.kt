package com.bgnresearch.moonship.bridge

import org.json.JSONArray
import org.json.JSONObject

/** What Moonship gives to the agents of a computer, by which they learn to ask each other, open pages and run servers, and how that stands in each of them, as the
 * computer tells it with its list (0.43). Where it is set up the computer renews it by itself with its Moonship. */
data class AgentSetup(
    val rows: List<Row> = emptyList(),
    /** What the person said to it for the agents of that computer; none where they were not asked yet. */
    val said: Boolean? = null,
) {
    /** One profile of an agent. */
    data class Row(val id: String, val state: State, /** Why it could not be put there: the rest of a sentence. */ val why: String = "")

    enum class State {
        Set,
        /** Some of it was never there. */
        Never,
        /** Some of it was, and somebody took it away. */
        Gone,
        /** Something of it was changed, or is another's, and stays as it is. */
        Changed,
        /** It could not be put there. */
        Cannot,
        /** Codex is still to ask whether Moonship's hook may run. */
        Asks,
    }

    fun ids(vararg states: State): List<String> = rows.filter { it.state in states }.map { it.id }

    /** What the computer is told to have it set up, in the words of a request each: the one yes for all its agents and for those that come later. Where the person said
     * that before, each profile that lacks it: another yes brings nothing back that was taken away. */
    val wishes: List<List<String>> get() {
        val lacks = ids(State.Never, State.Gone, State.Cannot)
        return if (lacks.isEmpty()) emptyList() else if (said == true) lacks.map { listOf("put", it) } else listOf(listOf("yes", "later"))
    }

    /** Sets it up there, and gives back how it stands then. The computer does it only for one who says that they judge this request ([Desktop.BRIDGE]). */
    suspend fun put(send: suspend (Request) -> Reply): AgentSetup = wishes.fold(this) { _, words ->
        of(told((send(Request.setup(*words.toTypedArray())) as? Reply.Text)?.text.orEmpty())?.optJSONObject("agentSetup")) ?: throw LinkException(Failure.Invalid)
    }

    companion object {
        /** More than a computer has profiles. */
        private const val MOST = 256

        /** None where it does not read. A profile that stands in a way only a later Moonship knows is left out. */
        internal fun of(told: JSONObject?): AgentSetup? {
            val rows = told?.opt("profiles") as? JSONArray ?: return null
            return AgentSetup((0 until minOf(rows.length(), MOST)).mapNotNull { (rows.opt(it) as? JSONObject)?.let(::row) }.distinctBy { it.id },
                when (told.opt("said")) { "yes" -> true; "no" -> false; else -> null })
        }

        private fun row(told: JSONObject): Row? {
            val id = (told.opt("id") as? String)?.takeIf { it.safeLabel(256) } ?: return null
            return Row(id, when (told.opt("state")) {
                "set" -> State.Set
                "never" -> State.Never
                "gone" -> State.Gone
                "changed" -> State.Changed
                "cannot" -> State.Cannot
                "asks" -> State.Asks
                else -> return null
            }, told.line("why"))
        }
    }
}
