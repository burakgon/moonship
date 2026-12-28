package com.bgnresearch.moonship.bridge

import java.io.ByteArrayOutputStream
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** What a sub-agent was given, said and did, told as a conversation of its own over the [line] of the one it works for: a [ChatLine] that is opened over this reads it as any other. Nothing can
 * be said in it. Its items are those in the [step] that began it; before them stands what it was given, and after them its report, where its own last words are not that. */
class ChatInside(private val line: ChatLine, val step: String, private val scope: CoroutineScope,
    /** The step as it is known now, wherever from. */
    private val known: () -> ChatItem?) {
    private var hear: ((ByteArray) -> Unit)? = null
    private var end: ((LinkException) -> Unit)? = null
    private var work = SupervisorJob()
    private var n = 0L
    private var begun = false
    /** Those told, as its conversation has them. */
    private val held = LinkedHashMap<String, ChatItem>()
    /** All before the first of them is here, too. */
    private var whole = false
    /** The step with all of what it was given and came back with: as it is told, both are cut. */
    private var full: ChatItem? = null
    private var made = emptyMap<String, String>()
    private var state = ""

    /** The step, with all that was read of it. */
    val shown: ChatItem? get() = known() ?: full

    /** What a Bridge's chat is for a conversation. */
    fun open(opening: ByteArray, receive: (ByteArray) -> Unit, end: (LinkException) -> Unit): ChatPipe {
        if (!line.ready) throw LinkException(Failure.Offline)
        close()
        hear = receive
        this.end = end
        work = SupervisorJob()
        val mine = work
        val asked = opening.decodeToString().split('\n').filter { it.isNotBlank() }.drop(1)
        does { begin(mine) { asked.forEach(::hears) } }
        val inbox = ByteArrayOutputStream()
        return object : ChatPipe {
            override fun write(bytes: ByteArray): Boolean {
                if (work !== mine) return false
                for (byte in bytes) if (byte == '\n'.code.toByte()) {
                    val request = inbox.toString(Charsets.UTF_8.name())
                    inbox.reset()
                    hears(request)
                } else inbox.write(byte.toInt())
                return true
            }
            override fun close() { if (work === mine) this@ChatInside.close() }
        }
    }

    private fun close() {
        work.cancel()
        hear = null
        end = null
        begun = false
        held.clear()
        made = emptyMap()
        state = ""
        whole = false
        n = 0
    }

    private fun does(block: suspend () -> Unit): Job = scope.launch(work) { block() }

    private fun tell(json: JSONObject) { hear?.invoke((json.toString() + "\n").encodeToByteArray()) }

    private suspend fun begin(mine: Job, then: () -> Unit) {
        val page = try {
            full = try { ChatItem.of(line.ask(JSONObject().put("do", "item").put("id", step), again = false).getJSONObject("item")) } catch (_: ChatRefusal) { full }
            line.ask(page(200, null), again = false)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (refused: ChatRefusal) {
            val gone = end
            tell(JSONObject().put("error", refused.words))
            close()
            gone?.invoke(LinkException(Failure.Remote, refused.words))
            return
        } catch (_: LinkException) {
            // Its conversation is on its way back, and so is this then.
            return
        }
        if (work !== mine) return
        val hello = JSONObject(line.hello?.json?.toString() ?: return)
        for (no in listOf("find", "pulls", "from", "clock")) hello.remove(no)
        line.hello?.ahead?.let { hello.put("clock", System.currentTimeMillis() + it) }
        val items = page.optJSONArray("items").objects().map(::ours)
        whole = page.opt("more") != true
        hello.put("hello", 1).put("chat", line.hello?.chat + "/" + step).put("epoch", line.epoch + "/" + step + "/" + mine.hashCode())
            .put("part", JSONObject().put("more", !whole).apply { if (!whole) items.minOfOrNull { it.at }?.let { put("from", it) } })
        for (item in items) held[item.id] = item
        begun = true
        val first = line(items.map { it.json }).put("first", true).put("ready", true)
        tell(hello)
        tell(first)
        then()
    }

    private fun page(count: Int, before: String?) = JSONObject().put("do", "page").put("in", step).put("count", count.coerceIn(1, 200)).apply { if (before != null) put("before", before) }

    /** As it is told here: a conversation of one sub-agent has no turns. */
    private fun ours(item: ChatItem): ChatItem {
        val json = JSONObject(item.json.toString())
        json.remove("in")
        json.remove("turn")
        if (item.text.isNotEmpty()) json.put("text", item.text)
        if (item.out.isNotEmpty()) json.put("out", item.out)
        return ChatItem.of(json)
    }
    private fun ours(json: JSONObject) = ours(ChatItem.of(json))

    /** [set], with what is made of the step now and how it stands, as far as either is another than was told. */
    private fun line(set: List<JSONObject>): JSONObject {
        val all = set.toMutableList()
        val now = make()
        for ((id, json) in now) if (made[id] != json.toString()) all += json
        val gone = made.keys - now.keys
        made = now.mapValues { it.value.toString() }
        val told = JSONObject().put("n", ++n)
        if (all.isNotEmpty()) told.put("set", JSONArray(all))
        if (gone.isNotEmpty()) told.put("gone", JSONArray(gone.toList()))
        val stands = stands()
        if (state != stands.toString()) {
            state = stands.toString()
            told.put("state", stands)
        }
        return told
    }

    private fun stands(): JSONObject {
        val step = shown
        val works = step?.state == "doing"
        val asks = line.state?.asks.orEmpty().filter { line.item(it)?.within == this.step }
        val told = JSONObject().put("phase", if (!works) "quiet" else if (asks.isEmpty()) "working" else "asking")
        line.state?.folder?.let { told.put("folder", it) }
        if (works) told.put("turn", JSONObject().put("began", step?.json?.optLong("began") ?: 0))
        if (works && asks.isEmpty()) {
            val does = step?.json?.optJSONObject("does")
            told.put("now", JSONObject().put("text", does?.written("text")?.ifEmpty { null } ?: "Working")
                .put("since", does?.tally("since") ?: step?.json?.tally("began")).putOpt("item", held.values.lastOrNull { it.kind == "step" && it.state == "doing" }?.id))
        }
        return told
    }

    /** What it was given, and what it came back with. */
    private fun make(): Map<String, JSONObject> {
        val now = shown ?: return emptyMap()
        val all = LinkedHashMap<String, JSONObject>()
        val own = held.values.sortedBy { it.at }
        val task = (full ?: now).json.optJSONObject("agent")?.written("task", 1 shl 20)?.trim().orEmpty()
        if (whole && task.isNotEmpty() && own.none { it.kind == "user" && it.text.trim() == task })
            all["$step-given"] = JSONObject().put("id", "$step-given").put("kind", "user").put("at", (own.firstOrNull()?.at ?: now.at).coerceAtMost(now.at) - 1e-7).put("text", task).put("by", line.hello?.name)
        if (now.state == "doing" || now.state == "waits" || now.state == "stopped") return all
        val end = maxOf(own.lastOrNull()?.at ?: now.at, now.at) + 1e-7
        val said = own.lastOrNull { it.kind == "text" }?.text?.trim().orEmpty()
        val out = full?.takeIf { it.state == now.state }?.out?.ifEmpty { null } ?: now.out
        val report = out.trim().ifEmpty { if (said.isEmpty()) now.json.written("came") else "" }
        if (now.state == "failed") {
            val why = now.json.written("why").ifEmpty { report }
            if (why.isNotEmpty()) all["$step-end"] = JSONObject().put("id", "$step-end").put("kind", "note").put("at", end).put("tone", "bad").put("text", why)
        } else if (report.isNotEmpty() && !said.endsWith(report)) all["$step-end"] = JSONObject().put("id", "$step-end").put("kind", "text").put("at", end).put("text", report)
        return all
    }

    /** Its conversation told [items], and took away [gone]: those in the step are told here, and how that stands now. */
    fun told(items: Collection<ChatItem>, gone: Set<String> = emptySet()) {
        if (!begun) return
        val came = items.filter { it.within == step }.map(::ours)
        for (item in came) held[item.id] = item
        val away = gone.filter { held.remove(it) != null }
        // As it ended all of its report is asked for: it is told with its first lines.
        val now = known()
        if (now != null && now.state != "doing" && full?.state == "doing") does {
            full = try { ChatItem.of(line.ask(JSONObject().put("do", "item").put("id", step), again = false).getJSONObject("item")) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { now }
            if (begun) tell(line(emptyList()))
        }
        val told = line(came.map { it.json })
        if (away.isNotEmpty()) told.put("gone", JSONArray(told.optJSONArray("gone").strings() + away))
        if (told.length() > 1) tell(told)
    }

    /** More came of something that lies in the step and in no part of its conversation; whether it is one of these. */
    fun grew(grow: JSONObject): Boolean {
        val item = held[grow.optString("id")] ?: return false
        val out = !grow.has("text") && grow.has("out")
        val had = if (out) item.out else item.text
        if (had.length != grow.optInt("from", -1)) {
            does { line.whole(item.id) }
            return true
        }
        val more = grow.optString(if (out) "out" else "text")
        held[item.id] = if (out) item.grown(out = had + more) else item.grown(text = had + more)
        tell(JSONObject().put("n", ++n).put("grow", grow))
        return true
    }

    private fun hears(request: String) {
        val asked = try { JSONObject(request) } catch (_: org.json.JSONException) { return }
        val key = asked.optString("key").ifEmpty { return }
        val what = asked.optString("do")
        fun refuse(words: String, offer: String? = null) = tell(JSONObject().put("re", key).put("error", words).putOpt("offer", offer))
        if (what !in READS) return refuse("Read only.")
        does {
            try {
                val request = if (what == "page") page(asked.optInt("count", 40), asked.optString("before").ifEmpty { null }) else JSONObject(asked.toString()).apply { remove("key"); remove("for") }
                val answer = JSONObject(line.ask(request, again = false).toString()).put("re", key)
                if (what == "page") {
                    val items = answer.optJSONArray("items").objects().map(::ours)
                    for (item in items) if (item.id !in held) held[item.id] = item
                    answer.put("items", JSONArray(items.map { it.json }))
                    whole = answer.opt("more") != true
                } else answer.optJSONObject("item")?.let { answer.put("item", ours(it).json) }
                tell(answer)
                if (what == "page" && whole) line(emptyList()).let { if (it.length() > 1) tell(it) }
            } catch (cancelled: CancellationException) { throw cancelled } catch (refused: ChatRefusal) { refuse(refused.words, refused.offer) } catch (_: LinkException) {}
        }
    }

    private companion object {
        /** What only reads. */
        val READS = setOf("page", "item", "picture", "paths", "visual")
    }
}
