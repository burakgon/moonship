package com.bgnresearch.moonship

import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.text.input.TextFieldBuffer
import com.bgnresearch.moonship.bridge.ChatItem
import org.json.JSONObject

/** What words that were copied out of a chat have with them, for the chat they are pasted into: what they quote, and their files. The clipboard has the words alone, for every other app; the rest
 * is remembered here for as long as it holds those. */
internal class FieldOver(
    /** As the clipboard has them, and those that are pasted where the rest comes along: without what a message quotes. */
    val words: String, val own: String,
    val quotes: List<JSONObject> = emptyList(),
    /** Files on the computer of their chat, and those that stand on this phone. */
    val files: List<JSONObject> = emptyList(), val attached: List<ChatFile> = emptyList(),
    /** That computer by its id, and what it is called. */
    val computer: String, val place: String,
    private val stamp: Long,
) {
    private fun stands(app: Context) = stampOf(app) == stamp

    companion object {
        private var last: FieldOver? = null

        /** Nothing is read by this, so that nobody is told of a paste. */
        private fun stampOf(app: Context): Long = app.getSystemService(ClipboardManager::class.java)?.primaryClipDescription?.timestamp ?: 0

        /** What was copied last, where that is what the clipboard holds still, and [words] are it. */
        fun of(words: CharSequence, app: Context): FieldOver? = last?.takeIf { words.contentEquals(it.words) && it.stands(app) }

        /** The words that a [change] of a field put in at once were these. */
        fun pasted(change: TextFieldBuffer, app: Context): FieldOver? {
            val over = last ?: return null
            val end = change.selection.max
            val start = end - over.words.length
            val was = change.originalSelection
            if (over.words.length < 2 || start < 0 || change.length - change.originalText.length + was.max - was.min != over.words.length) return null
            return of(change.asCharSequence().subSequence(start, end), app)
        }

        /** Copies a message, which can be pasted whole into another chat. */
        fun copy(context: Context, item: ChatItem, host: Computer) {
            context.copy(item.text)
            val quoted = quotesOf(item.text)
            val quotes = quoted?.all.orEmpty().map { JSONObject().put("from", it.from).put("text", it.text).putOpt("code", it.code) }
            val files = item.json.optJSONArray("files").objects().filter { it.optString("path").isNotEmpty() }
            last = if (quotes.isEmpty() && files.isEmpty()) null
                else FieldOver(item.text, quoted?.own ?: item.text, quotes, files, computer = host.id, place = host.profile.name, stamp = stampOf(host.app))
        }

        /** Words of a chat's field were copied: all of them have with them what stands there. */
        fun copied(words: String, writing: ChatWriting, host: Computer) {
            val all = words.trim() == writing.draft.trim() && writing.editing == null && !writing.runs
            last = if (!all || writing.quotes.isEmpty() && writing.kept.isEmpty() && writing.files.isEmpty()) null
                else FieldOver(words, words, writing.quotes, writing.kept, writing.files.toList(), host.id, host.profile.name, stampOf(host.app))
        }
    }
}
