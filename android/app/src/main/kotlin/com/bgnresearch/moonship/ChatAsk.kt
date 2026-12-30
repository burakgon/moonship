package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import org.json.JSONObject

/** The card at a chat's foot: what the agent asks the person, one at a time. Its kind says how it is answered, and is the item's own
 * each time: what is asked in an agent's Terminal can turn from one kind into the other under one id. */
internal sealed interface ChatAsk {
    val item: ChatItem

    /** What words that are written in the field for it are kept by, while question [at] of it is in front; none where it takes none. */
    fun takes(at: Int): String?

    /** A command or an edit to allow, a plan to go ahead with, a folder to trust: with the agent's own answers. What only its
     * Terminal answers has none. */
    data class Allow(override val item: ChatItem) : ChatAsk {
        private val choices = item.objects("choices")
        val main: JSONObject? = choices.firstOrNull { it.optBoolean("main") }
            ?: choices.firstOrNull { !it.optBoolean("no") && !it.optBoolean("standing") }
        val no: JSONObject? = choices.firstOrNull { it.optBoolean("no") }
        /** Every answer beside those two: the standing ones, and a second no ("Don’t Allow and Stop"). */
        val others: List<JSONObject> = choices.filter { it !== main && it !== no }
        /** Whether words can go with its no: the trust question and a sign-in take none, and where only the Terminal answers there is no no. */
        val takesWords: Boolean get() = no != null && !item.json.optBoolean("trust") && !item.json.has("signs")

        override fun takes(at: Int): String? = item.id.takeIf { takesWords }
    }

    /** A question with choices, or several of them, each asked in its turn. */
    data class Question(override val item: ChatItem) : ChatAsk {
        val all: List<JSONObject> = item.objects("questions")
        /** Whether an answer takes words beside the choice it is, and files (0.51). */
        val notes: Boolean = item.json.optBoolean("notes")
        /** What makes it the same one: it goes on under another id. */
        val print: String by lazy(LazyThreadSafetyMode.NONE) { questionPrint(item.json) ?: item.id }

        /** Which of its questions is in front. */
        fun at(draft: QuestionDraft): Int = draft.at.coerceIn(0, all.lastIndex)
        fun front(draft: QuestionDraft): JSONObject = all[at(draft)]

        /** The first of its questions, from the one in front on and round again, that nothing was given for in [draft] and that was not passed over. */
        fun left(draft: QuestionDraft): Int? {
            val from = at(draft)
            return (1 until all.size).map { (from + it) % all.size }.firstOrNull { one -> all[one].optString("id").let { !draft.answers(it) && it !in draft.skipped } }
        }

        /** Whether the answer to the question in front sends what was given for all: none of the others is left, nor of those that come one card at a time. */
        fun last(draft: QuestionDraft): Boolean {
            val (number, count) = item.json.optInt("number") to item.json.optInt("count")
            return if (all.size == 1 && number > 0 && count > 0) number >= count else left(draft) == null
        }

        /** Words of one's own for one of its questions are no answer to the next. */
        override fun takes(at: Int): String? = "$print $at".takeIf { all.getOrNull(at)?.optBoolean("own") == true }
    }

    /** What a server the agent works with asks to know (0.51): a form to fill in, or without any field a yes or no. */
    data class Form(override val item: ChatItem) : ChatAsk {
        val server: String = named(item)
        val title: String = visible(item.title.trim(), breaks = false)
        val fields: List<FormField> = item.objects("fields").map(::FormField).filter { it.id.isNotEmpty() }
        /** What makes it the same one, whatever its id. */
        val print: String by lazy(LazyThreadSafetyMode.NONE) { "$server\n${item.title}\n${item.json.optJSONArray("fields") ?: ""}" }

        override fun takes(at: Int): String? = null
    }

    /** A page such a server asks to be opened (0.51), or that of the agent's own sign-in, with a code to type there (0.57). */
    data class Link(override val item: ChatItem) : ChatAsk {
        val server: String = named(item)
        val title: String = visible(item.title.trim(), breaks = false)
        /** That code; none of a server's page. An app from before has it in the title. */
        val types: String? = item.json.optString("types").takeIf { it.isNotBlank() && item.json.has("signs") }?.let { visible(it.trim(), breaks = false) }
        val url: String = item.json.optString("url")
        /** Where it leads; none where that is no page of the web. */
        val site: WebAddress? = WebAddress.parse(url, typed = false)

        override fun takes(at: Int): String? = null
    }

    /** Keys the agent asks for (0.52): what is typed for them goes to its computer alone, and is no part of the chat. The code of its own sign-in is typed on the same card (0.57). */
    data class Secret(override val item: ChatItem) : ChatAsk {
        /** It is that code: it goes to the agent's sign-in, and nothing keeps it. */
        val signs: Boolean = item.json.has("signs")
        val title: String = visible(item.title.trim(), breaks = false)
        val why: String = visible(item.json.optString("why").trim(), breaks = false)
        /** Where such a key is to be had; none where that is no page of the web. */
        val site: WebAddress? = item.json.optString("url").takeIf { it.isNotEmpty() }?.let { WebAddress.parse(it, typed = false) }
        val fields: List<KeyField> = item.objects("fields").map(::KeyField).filter { it.id.isNotEmpty() }

        override fun takes(at: Int): String? = null
    }

    companion object {
        /** The answers to a [Form] and a [Link] that are no values; the first is also the no to a [Secret]. */
        const val DECLINE = "decline"
        const val DONE = "done"

        private fun named(item: ChatItem) = visible(item.json.optString("server").trim(), breaks = false)
    }
}

/** The card over the field that takes the words written there now. */
internal data class Taking(
    /** What they are kept by ([ChatAsk.takes]). */
    val key: String,
    /** They go with its no; else they are the answer itself. */
    val no: Boolean,
    /** Files that are chosen with them, or alone, are for it as well. */
    val files: Boolean = false,
    /** Its answer is on its way: what is written meanwhile goes nowhere, and is there with the rest should that come back. */
    val away: Boolean = false)

/** The cards that wait for an answer, the oldest first: those the chat's state names, as their items are now. */
internal fun openAsks(asks: List<String>, items: List<ChatItem>): List<ChatItem> =
    asks.mapNotNull { id -> items.firstOrNull { it.id == id && it.state == "open" } }

/** What [item] asks. One that asks to choose and names nothing to choose from is no question: nothing here could answer it. */
internal fun askOf(item: ChatItem): ChatAsk = when (item.json.optString("of")) {
    "choose" -> if (item.objects("questions").isNotEmpty()) ChatAsk.Question(item) else ChatAsk.Allow(item)
    "form" -> ChatAsk.Form(item)
    "link" -> ChatAsk.Link(item)
    "secret" -> ChatAsk.Secret(item)
    else -> ChatAsk.Allow(item)
}

/** The card a chat shows: of all that wait ([open]) the oldest, whatever its kind. Where none does, the question in sight ([was])
 * stays there while it lingers ([lingering] is its id), and one that never was in sight does not come into it. */
internal fun askedCard(open: List<ChatItem>, was: ChatAsk? = null, lingering: String? = null): ChatAsk? =
    open.firstOrNull()?.let(::askOf) ?: was?.takeIf { it.item.id == lingering }

/** The card that what stands in the field is for, once [now] is written where [was] stood: the one that stood over the empty field as
 * the words were begun ([takes]), and no other after it. Words begun before a card came are a message of their own, and never its
 * answer. */
internal fun wordsFor(card: String?, was: String, now: String, takes: String?): String? = when {
    now.isBlank() -> null
    was.isBlank() -> takes
    else -> card
}

/** Whether a card has not stood long enough for a press that meets it to be meant for it: a finger already on its way was for what stood
 * there before, the pair over the field or the card before this one. */
internal fun tooSoon(stood: Long): Boolean = stood < 400
