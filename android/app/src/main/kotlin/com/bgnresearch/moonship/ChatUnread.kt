package com.bgnresearch.moonship

import androidx.compose.runtime.Stable
import androidx.compose.runtime.mutableStateSetOf
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import org.json.JSONObject

/** What the agent has and has not processed comes back into the field, as in its own program (0.55): a message that waits to be read, by a press on Edit under it or by ↑ in the empty
 * field; and with a stop all of these, into an empty field also the message that it had only begun to think about. */
@Stable
internal class ChatUnread(private val line: ChatLine, private val writing: ChatWriting, private val scope: CoroutineScope) {
    private val asked = mutableStateSetOf<String>()
    /** Those that leave the conversation by what was asked last, until that is answered: should the line break before, their words are nowhere but here. */
    private var coming = emptyList<ChatItem>()

    /** It is on its way back. */
    fun asks(item: ChatItem) = item.id in asked

    private fun can(word: String) = line.state?.can?.contains(word) == true
    private val ChatItem.own get() = kind == "user" && within == null && sender(this) == null

    /** Whether [item] comes back from the agent to be changed: one of the person's own, until its turn was stopped. */
    fun comesBack(item: ChatItem): Boolean = item.unread && item.own && line.ready && can("unsend") && line.items.none { it.id == item.turn && it.json.optString("end") == "stopped" }

    /** That one goes into the field once the agent let go of it; else the field says why not. */
    fun takeUp(item: ChatItem) {
        if (!line.ready || !asked.add(item.id)) return
        writing.problem = null
        coming = listOf(item)
        scope.launch {
            try { given(line.drop(item.id), item) }
            catch (cancelled: CancellationException) { throw cancelled }
            catch (refusal: ChatRefusal) {
                stays()
                writing.problem = refusal.words
            } catch (_: Exception) {}
            finally { asked -= item.id }
        }
    }

    /** The last message that waits, in the queue or with the agent, comes up to be changed; whether there is one. */
    fun takeUpLast(): Boolean {
        if (writing.editing != null || !line.ready) return false
        val queued = line.state?.queue.orEmpty().mapNotNull(line::item).lastOrNull { it.own && it.state == "waiting" && it.changing == null && it.awaits.isEmpty() }
        val unread = line.items.lastOrNull(::comesBack)
        // The one that was said last.
        if (queued != null && (unread == null || queued.at >= unread.at)) writing.change(queued) else takeUp(unread ?: return false)
        return true
    }

    /** What a stop asks for beside itself. */
    fun withStop(): String? {
        if (!can("recall")) return null
        val free = writing.clear && !writing.anew
        val last = line.items.lastOrNull { it.own }
        coming = line.items.filter { it.own && it.unread || free && it === last }
        return if (free) "all" else "unread"
    }

    /** The words and files that came with an [answer] stand before what is in the field; nothing where the agent had processed all of them. */
    fun given(answer: JSONObject, of: ChatItem? = null) {
        coming = emptyList()
        val text = answer.opt("text") as? String ?: of?.text.orEmpty()
        val files = answer.optJSONArray("files")?.objects() ?: of?.onComputer().orEmpty()
        if (text.isNotEmpty() || files.isNotEmpty()) writing.before(text, files, unlessThere = true)
    }

    /** It was refused: they are in the conversation still. */
    fun stays() { coming = emptyList() }

    /** The chat is there again. Those that it does not have any more were let go of as the line broke. */
    fun ready() {
        val gone = coming.filter { line.item(it.id) == null }
        coming = emptyList()
        for (one in gone.asReversed()) writing.before(one.text, one.onComputer(), unlessThere = true)
    }

    /** Another conversation goes on here. */
    fun forget() { coming = emptyList() }
}
