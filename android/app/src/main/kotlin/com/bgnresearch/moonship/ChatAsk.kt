package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatItem
import org.json.JSONObject

/** The card at a chat's foot: what the agent asks the person, one at a time. Its kind says where it stands and what answers
 * it, and is the item's own each time: what is asked in an agent's Terminal can turn from one kind into the other under one
 * id. */
internal sealed interface ChatAsk {
    val item: ChatItem

    /** A command or an edit to allow, a plan to go ahead with, a folder to trust: over the field, with the agent's own
     * answers. What only its Terminal answers has none. */
    data class Allow(override val item: ChatItem) : ChatAsk {
        private val choices = item.objects("choices")
        val main: JSONObject? = choices.firstOrNull { it.optBoolean("main") }
            ?: choices.firstOrNull { !it.optBoolean("no") && !it.optBoolean("standing") }
        val no: JSONObject? = choices.firstOrNull { it.optBoolean("no") }
        /** Every answer beside those two: the standing ones, and a second no ("Don’t Allow and Stop"). */
        val others: List<JSONObject> = choices.filter { it !== main && it !== no }
        /** Whether words can take the place of its no: the trust question takes none, and where only the Terminal answers
         * there is no no. */
        val takesWords: Boolean get() = no != null && !item.json.optBoolean("trust")
    }

    /** A question with choices: in the field's place, with a row for words of one's own. */
    data class Question(override val item: ChatItem) : ChatAsk
}

/** The cards that wait for an answer, the oldest first: those the chat's state names, as their items are now. */
internal fun openAsks(asks: List<String>, items: List<ChatItem>): List<ChatItem> =
    asks.mapNotNull { id -> items.firstOrNull { it.id == id && it.state == "open" } }

/** The card a chat shows: of all that wait ([open]) the oldest, whatever its kind. Where none does, the question in sight ([was])
 * stays there while it lingers ([lingering] is its id), and one that never was in sight does not come into it. */
internal fun askedCard(open: List<ChatItem>, was: ChatAsk? = null, lingering: String? = null): ChatAsk? {
    val item = open.firstOrNull() ?: return was?.takeIf { it.item.id == lingering }
    // One that asks to choose and names nothing to choose from never takes the field's place: it would give nothing for it.
    return if (item.json.optString("of") == "choose" && item.objects("questions").isNotEmpty()) ChatAsk.Question(item)
        else ChatAsk.Allow(item)
}

/** The approval that what stands in the field is for, once [now] is written where [was] stood: the one that stood over the
 * empty field as the words were begun ([asked]), and no other after it. Words begun before a card came are a message of
 * their own, and never its answer. */
internal fun wordsFor(card: String?, was: String, now: String, asked: ChatAsk?): String? = when {
    now.isBlank() -> null
    was.isBlank() -> (asked as? ChatAsk.Allow)?.takeIf { it.takesWords }?.item?.id
    else -> card
}

/** The no that words written for card [id] go with, while that card stands. */
internal fun ChatAsk?.noFor(id: String?): JSONObject? =
    (this as? ChatAsk.Allow)?.takeIf { it.takesWords && it.item.id == id }?.no

/** Whether a press on a card is still for the one before it: this one came [after] milliseconds after an answer given here, as
 * the next, and has stood for [stood]. The second of two taps is for the card the first was on. */
internal fun forTheLast(after: Long?, stood: Long): Boolean = after != null && after < 3_000 && stood < 400
