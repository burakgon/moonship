package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.ChatRefusal
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONException
import org.json.JSONObject

/** Why a page does not stand in the answer that shows it. */
internal enum class NoPage { Gone, Large, Unread, Older }

/** A page that answers of a conversation show, by the name of its file: the same wherever they show it. */
@Stable
internal class ShownPage(val file: String) {
    /** As it came last. */
    var page by mutableStateOf<VisualPage?>(null)
        internal set
    /** Why there is none. */
    var why by mutableStateOf<NoPage?>(null)
        internal set
    /** The same in the words of its computer, where that has some. */
    var said by mutableStateOf<String?>(null)
        internal set
}

/** The pages of a conversation, as far as they are on this phone. One is asked for as an answer that shows it comes near what is in sight, with which one is here already, so that nothing
 * comes twice; what came stays with the conversation's own copy ([Kept]), sealed as that is. So it stands there at once, and with its computer away. */
@Stable
internal class ChatVisualShelf(private val scope: CoroutineScope, private val kept: Kept?, private val now: () -> Long = SystemClock::elapsedRealtime, /** How long after another one that is not there
     * yet is asked for again, in ms. */ private val later: List<Long> = listOf(1_500, 4_000, 10_000), private val ask: suspend (JSONObject) -> JSONObject) {
    /** Where what belongs to the pages of one conversation stays on this phone ([ChatCopies]), each by a name. */
    interface Kept {
        suspend fun page(name: String): ByteArray?
        suspend fun keepPage(name: String, page: ByteArray)
    }

    private class One(val shown: ShownPage) {
        /** The answers that show it near what is in sight; whether each is still written. */
        val near = HashMap<String, Boolean>()
        /** Those that asked for it, and when it was asked for last. */
        val asked = HashSet<String>()
        var at = Long.MIN_VALUE
        var used = 0L
        var job: Job? = null
        /** What this phone has kept of it was looked for. */
        var looked = false
    }

    private val all = HashMap<String, One>()
    /** Whether its program knows pages; nothing as long as it did not say. */
    private var knows: Boolean? = null
    private var highs = LinkedHashMap<String, Int>()
    private var began: Job? = null
    private var writes: Job? = null
    private val seats = HashMap<String, PageSeat>()

    fun of(file: String): ShownPage = one(file).shown
    private fun one(file: String) = all.getOrPut(file) { One(ShownPage(file)) }

    /** Where the page [at] this place of an [answer] stands: the same as often as its row comes back into sight. */
    fun seat(answer: String, at: Int, file: String): PageSeat = seats.getOrPut("$answer $at $file") { PageSeat() }

    /** What stays of the conversation's pages in all is read: how high each is, so that its row has that height from the first. */
    fun begins(): Job = began ?: scope.launch {
        val told = kept?.page(HIGH)?.let { try { JSONObject(it.decodeToString()) } catch (_: JSONException) { null } } ?: return@launch
        // What was measured meanwhile is newer.
        highs = LinkedHashMap<String, Int>().apply { for (key in told.keys()) put(key, told.optInt(key)); putAll(highs) }
    }.also { began = it }

    /** The [answer] that shows it comes near what is in sight; it is still [written]. */
    fun comes(file: String, answer: String, written: Boolean) {
        val one = one(file)
        one.near[answer] = written
        one.used = now()
        if (one.job?.isActive == true || one.shown.page != null && answer in one.asked && now() - one.at < REST) return
        load(one)
    }

    /** It is not near any more. */
    fun goes(file: String, answer: String) {
        val one = all[file] ?: return
        one.near -= answer
        one.used = now()
        if (one.near.isEmpty()) trim()
    }

    /** Once more, as a person says. */
    fun again(file: String) {
        val one = one(file)
        one.job?.cancel()
        one.shown.why = null
        one.shown.said = null
        load(one)
    }

    /** Its program says whether it [knows] pages. */
    fun told(knows: Boolean?) {
        if (knows == this.knows) return
        this.knows = knows
        if (knows != null) for (one in all.values) if (one.near.isNotEmpty() && one.job?.isActive != true) load(one)
    }

    /** Another conversation, or another process of its agent: what was asked is asked anew, and [another] one's pages are none of this. */
    fun anew(another: Boolean) {
        for (one in all.values) {
            one.job?.cancel()
            one.asked.clear()
            if (another) {
                one.shown.page = null
                one.shown.why = null
                one.looked = false
            }
        }
        if (another) {
            // What is known of the one before is nothing to keep with this.
            writes?.cancel()
            highs = LinkedHashMap()
            seats.clear()
            began = null
        }
        for (one in all.values) if (one.near.isNotEmpty()) load(one)
    }

    /** How high the page [file] was where it was so [wide] and its letters so large, both as it stood there last; else how high it was elsewhere. */
    fun high(file: String, wide: Int, letters: Int): Int? = highs["$file $wide $letters"] ?: highs.entries.lastOrNull { it.key.startsWith("$file ") }?.value

    fun stands(file: String, wide: Int, letters: Int, high: Int) {
        val key = "$file $wide $letters"
        if (highs.put(key, high) == high) return
        while (highs.size > HIGHS) highs.remove(highs.keys.first())
        if (kept == null || writes?.isActive == true) return
        writes = scope.launch {
            delay(1_500)
            kept.keepPage(HIGH, JSONObject(highs as Map<*, *>).toString().encodeToByteArray())
        }
    }

    private fun load(one: One) {
        one.asked += one.near.keys
        one.at = now()
        one.job = scope.launch {
            begins().join()
            if (one.shown.page == null && !one.looked) {
                one.looked = true
                kept?.page(one.shown.file)?.let { bytes -> withContext(Dispatchers.Default) { unpacked(bytes) } }?.let { one.shown.page = it }
            }
            // It is asked once its program says that it knows what that is.
            when (knows) {
                null -> Unit
                false -> if (one.shown.page == null) one.shown.why = NoPage.Older
                true -> ask(one)
            }
        }
    }

    private suspend fun ask(one: One) {
        var tries = 0
        while (true) {
            val (page, why, said) = fetch(one)
            if (page != null) {
                val before = one.shown.page
                one.shown.page = page
                one.shown.why = null
                one.shown.said = null
                if (page !== before) kept?.let { it.keepPage(one.shown.file, withContext(Dispatchers.Default) { packed(page) }) }
                return
            }
            // Its line may come before its file, while its agent is at it.
            if (why == NoPage.Gone && one.near.values.any { it } && tries < later.size) delay(later[tries++])
            else {
                // The one that is here goes on standing: where its file was removed, or grew too large, that is all there is of it.
                if (one.shown.page == null) {
                    one.shown.said = said
                    one.shown.why = why
                }
                return
            }
        }
    }

    private suspend fun fetch(one: One): Triple<VisualPage?, NoPage?, String?> {
        val here = one.shown.page
        val html = StringBuilder()
        var stamp = ""
        var from: Long? = null
        try {
            while (true) {
                val asks = JSONObject().put("do", "visual").put("file", one.shown.file)
                if (from != null) asks.put("stamp", stamp).put("from", from) else if (here != null) asks.put("have", here.stamp)
                val told = ask(asks).optJSONObject("visual") ?: return Triple(null, NoPage.Unread, null)
                if (told.opt("same") == true && here != null) return Triple(here, null, null)
                val why = told.text("why")
                if (why.isNotEmpty()) return Triple(null, when (why) { "large" -> NoPage.Large; "not-text", "outside" -> NoPage.Unread; else -> NoPage.Gone }, null)
                val part = told.opt("html") as? String ?: return Triple(null, NoPage.Unread, null)
                // It was changed meanwhile: this is its beginning as it is now.
                if (told.text("stamp") != stamp) {
                    stamp = told.text("stamp")
                    html.setLength(0)
                }
                html.append(part)
                if (html.length > LARGEST) return Triple(null, NoPage.Large, null)
                val next = (told.opt("next") as? Number)?.toLong()
                if (next == null) return Triple(VisualPage(stamp, html.toString(), told.optBoolean("runs", true), told.optBoolean("sealed"), told.text("path").ifEmpty { null }), null, null)
                if (part.isEmpty()) return Triple(null, NoPage.Unread, null)
                from = next
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (refusal: ChatRefusal) {
            return Triple(null, NoPage.Unread, refusal.words.ifEmpty { null })
        } catch (_: Exception) {
            return Triple(null, NoPage.Unread, null)
        }
    }

    /** Those of the longest ago leave the memory where all of them take too much: they come back from where they are kept. */
    private fun trim() {
        var room = HELD
        for (one in all.values.sortedByDescending { if (it.near.isEmpty()) it.used else Long.MAX_VALUE }) {
            room -= one.shown.page?.html?.length ?: continue
            if (room >= 0 || one.near.isNotEmpty() || one.job?.isActive == true) continue
            one.shown.page = null
            one.looked = false
            one.asked.clear()
        }
    }

    companion object {
        /** So long one that comes back into sight is not asked for again. */
        const val REST = 20_000L
        /** No page is as long: that is none. */
        const val LARGEST = 40 shl 20
        /** So many letters of pages are held in memory, and more only of those near what is in sight. */
        const val HELD = 24 shl 20
        const val HIGHS = 300
        /** A name that no page has. */
        const val HIGH = ".high"

        /** A page as it is kept: a line that says what it is, and its document. */
        fun packed(page: VisualPage): ByteArray =
            (JSONObject().put("stamp", page.stamp).put("runs", page.runs).put("sealed", page.sealed).putOpt("path", page.path).toString() + "\n" + page.html).encodeToByteArray()

        fun unpacked(bytes: ByteArray): VisualPage? = try {
            val all = bytes.decodeToString()
            val end = all.indexOf('\n')
            val says = JSONObject(all.substring(0, end))
            VisualPage(says.getString("stamp"), all.substring(end + 1), says.optBoolean("runs", true), says.optBoolean("sealed"), says.text("path").ifEmpty { null })
        } catch (_: Exception) { null }
    }
}
