package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/** Notes on the lines of a plan that the agent asks to start on. They wait on this phone and go with the answer to it, a yes too. No word of one is lost and
 * none goes twice: a note is sent once the answer that has it counted, whichever device gave it; the others go into the field once the agent asks about their
 * plan no more, and the field says so. */
@Stable
internal class ChatPlans(private val line: ChatLine, private val keep: ChatKeep, private val writing: ChatWriting, private val scope: CoroutineScope,
    /** Whether an answer to a card is on its way. */
    private val away: (String) -> Boolean,
    private val clock: () -> Long) {
    /** What was being typed as the app ended waits with the others. */
    var book by mutableStateOf(keep.plans.resume())
        private set
    /** The note that is being written, and the field its words are written in: that is made here and not on the screen, so they are there again after a fold. */
    var noting by mutableStateOf<PlanNote?>(null)
        private set
    var field by mutableStateOf(TextFieldState())
        private set

    // What is known of the cards that notes wait for, where the conversation does not hold them or they ask no more.
    /** Since when a question is known not to be asked any more. */
    private val over = HashMap<String, Long>()
    /** Those that are not held here, as the chat told them: none where it has none. */
    private val cards = HashMap<String, JSONObject?>()
    private val looking = HashSet<String>()
    private var again: Job? = null

    init {
        writing.onFree = ::follow
    }

    private fun save(next: PlanBook) {
        if (next == book) return
        book = next
        keep.plans = next
    }

    /** The card that asks about [plan] now, by the text's own id. */
    private fun asking(plan: String, items: List<ChatItem> = line.items): ChatItem? =
        items.lastOrNull { it.kind == "ask" && it.state == "open" && it.plan == plan && it.objects("choices").any { one -> one.optBoolean("no") } }

    /** The same while the plan's lines take notes: no answer to it is on its way. The computer may be out of reach. */
    fun noted(plan: String, items: List<ChatItem> = line.items): ChatItem? = asking(plan, items)?.takeUnless { away(it.id) }

    /** How many wait to go with an answer to [card]. */
    fun waiting(card: ChatItem): Int = card.plan?.let(book::waiting)?.size ?: 0

    // Writing one.

    /** A press on [lines] of a [plan]. Of more than a note takes, the first. */
    fun note(lines: IntRange, plan: ChatItem) {
        val ask = noted(plan.id) ?: return
        val some = if (lines.last - lines.first < PlanNote.LINES) lines else lines.first..lines.first
        book.note(some, plan.id, plan.text, ask.id)?.let(::open)
    }

    fun edit(id: String) {
        book.editing(id)?.takeIf { noted(it.plan) != null }?.let(::open)
    }

    private fun open(note: PlanNote) {
        field = TextFieldState(note.text)
        change(note)
    }

    /** What stands in its field now, kept as it is written. */
    fun typed(words: String) {
        val note = noting?.takeIf { it.text != words } ?: return
        change(note.copy(text = words))
    }

    /** [line] of its plan's text, which is [saying] them, is pressed. False where the note would be on too many. */
    fun choose(line: Int, saying: String): Boolean {
        val note = noting ?: return true
        change(note.on(chosen(line, note.span), saying) ?: return false)
        return true
    }

    private fun change(note: PlanNote) {
        noting = note
        save(book.type(note))
    }

    /** The one that is written waits with the others. False where that is too much for one message: its words stay where they were typed. */
    fun keep(): Boolean {
        typed(field.text.toString())
        save(book.keep(noting ?: return true) ?: return false)
        noting = null
        return true
    }

    /** The person puts it away: what was typed is there again for its lines. */
    fun leave() {
        typed(field.text.toString())
        noting?.let { save(book.leave(it)) }
        noting = null
    }

    /** Deletes it; what is returned brings it back. */
    fun delete(id: String): () -> Unit {
        val note = book.notes.firstOrNull { it.id == id }
        save(book.delete(id))
        if (noting?.id == id) noting = null
        return {
            if (note != null) save(book.restore(note))
            follow()
        }
    }

    // The answer.

    /** What an answer to [card] takes along: the notes on its plan, then [words]. None where that is too much for one message. */
    fun message(card: ChatItem, words: String?): String? = PlanNote.message(card.plan?.let(book::waiting).orEmpty(), words.orEmpty())

    /** An answer to [ask] counted, with these [words]. */
    fun went(words: String, ask: String) = save(book.went(words, ask, System.currentTimeMillis()))

    // What came of them.

    /** What became of the notes whose plan the agent asks about no more. Nothing is known while the chat is not heard, and a waiting message that is changed in
     * the field would take their words along. */
    fun follow() {
        if (!line.ready || writing.editing != null) return
        val gone = HashSet<String>()
        var by: String? = null
        var wait: Long? = null
        for ((ask, plan) in book.asked) {
            if (away(ask)) continue
            val held = line.item(ask)
            // One older than what is held here is still told among those asked.
            if (held?.state == "open" || held == null && ask in line.state?.asks.orEmpty()) {
                over.remove(ask)
                continue
            }
            val card = markSaid(ask, plan)
            // The same plan, asked about by another card: it is written on there.
            val anew = asking(plan)
            if (anew != null) {
                save(book.follow(ask, anew.id))
                noting = noting?.let { if (it.ask == ask) it.copy(ask = anew.id) else it }
                continue
            }
            if (noting?.ask == ask) shut()
            save(book.end(ask))
            if (ask !in book.asked) continue
            if (held == null && ask !in cards) {
                look(ask)
                continue
            }
            val answer = card?.takeIf { it.optString("state") == "answered" }?.optJSONObject("answer")
            // Somebody chose, and no words are to come. Else it may be asked anew, or told as said, a moment later.
            if (answer?.opt("choice") !is String) {
                val left = over.getOrPut(ask, clock) + QuestionKeeper.LINGER - clock()
                if (left > 0) {
                    wait = minOf(left, wait ?: left)
                    continue
                }
            }
            gone += ask
            by = answer?.opt("by") as? String ?: by
        }
        if (gone.isNotEmpty()) toField(gone, by)
        again?.cancel()
        again = wait?.let { scope.launch { delay(it + 50); follow() } }
    }

    /** The note's sheet closes over it; what was typed in it is in the book. */
    private fun shut() {
        typed(field.text.toString())
        noting = null
    }

    /** Those of a question that were said are sent: its answer took them along, or a message has them. One before its plan has the same words for an earlier
     * plan. Its card, where that is known. */
    private fun markSaid(ask: String, plan: String): JSONObject? {
        val card = line.item(ask)?.json ?: cards[ask]
        (card?.optJSONObject("answer")?.opt("words") as? String)?.let { went(it, ask) }
        val since = line.items.indexOfLast { it.id == plan }.coerceAtLeast(0)
        for (at in since until line.items.size) line.items[at].let { if (it.kind == "user") went(it.text, ask) }
        return card
    }

    /** A card older than what is held here, as the chat has it. */
    private fun look(ask: String) {
        if (!looking.add(ask)) return
        val chat = line.hello?.chat
        scope.launch {
            val told = try { Result.success(line.ask(JSONObject().put("do", "item").put("id", ask)).optJSONObject("item")) }
                catch (cancelled: CancellationException) { throw cancelled }
                catch (_: ChatRefusal) { Result.success(null) }
                catch (lost: Exception) { Result.failure(lost) }
            if (line.hello?.chat != chat) return@launch
            looking.remove(ask)
            told.onSuccess {
                cards[ask] = it
                follow()
            }
        }
    }

    private fun toField(asks: Set<String>, by: String?) {
        val (rest, words) = book.giveUp(asks)
        save(rest)
        if (words.isBlank()) return
        writing.sharedText = joined(writing.sharedText, words)
        writing.note = if (by == null) FieldNote.Question else FieldNote.Answered(by)
    }

    /** The conversation is over, or its Terminal shows another: what was written on its plans and did not go is in the field, but for what an answer takes along
     * now. */
    fun end() {
        shut()
        val open = book.asked.filterKeys { !away(it) }
        for ((ask, plan) in open) {
            markSaid(ask, plan)
            save(book.end(ask))
        }
        toField(open.keys, null)
        rest()
        over.clear()
        cards.clear()
        looking.clear()
    }

    /** The connection is no more: what lingers is looked at again once the chat is there. */
    fun rest() {
        again?.cancel()
        again = null
    }

    companion object {
        /** Why an answer does not go with the notes on its plan. */
        const val TOO_MUCH = "That is too much for one message. Shorten a note or choose fewer lines."

        /** The lines that are chosen once [line] is pressed: from the one that was to another; and then anew. */
        fun chosen(line: Int, after: IntRange): IntRange = if (after.first == after.last) minOf(line, after.first)..maxOf(line, after.first) else line..line
    }
}

/** The plan that a card asks about, by the id of its text: a program of before names none. */
private val ChatItem.plan: String? get() = json.opt("plan") as? String
