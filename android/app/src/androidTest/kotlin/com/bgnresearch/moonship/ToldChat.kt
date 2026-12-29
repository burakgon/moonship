package com.bgnresearch.moonship

import android.content.res.Configuration
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Base64
import androidx.activity.ComponentActivity
import androidx.activity.compose.LocalActivityResultRegistryOwner
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.MutableLongState
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.WindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.SemanticsNodeInteractionsProvider
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModelProvider
import com.bgnresearch.moonship.bridge.ChatPipe
import com.bgnresearch.moonship.bridge.Conversation
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.ProjectListing
import com.bgnresearch.moonship.kit.breaksWord
import java.util.Locale
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue

/** What only a connection tells of a computer. */
@Suppress("UNCHECKED_CAST")
internal fun <T> Computer.now(of: String, value: T) {
    (Computer::class.java.getDeclaredField("$of\$delegate").apply { isAccessible = true }.get(this) as MutableState<T>).value = value
}

/** A chat that needs no computer: the test tells what its program tells, and what is asked of it is answered at once, with a refusal where the test
 * names one. So each card can be looked at and pressed at a chat's own foot, in a window of any size. It is made and told on the main thread. */
internal class ToldChat(activity: ComponentActivity, vararg can: String,
    /** The chat this one began as a copy of, and as what: a fork, a side question. */
    from: JSONObject? = null,
    /** It goes on in its agent's own program in a Terminal. */
    follows: Boolean = false,
    /** Its agent, by the name Moonship has for it and by its own. */
    agent: Pair<String, String> = "claude" to "Claude Code",
    /** Of which its program is. */
    version: String = "0.29.0",
    /** Its computer: a copy of the conversation stays on the phone where that has it. */
    profile: Profile = Profile("told", Endpoint("192.0.2.1", "guest"), automatic = false),
    /** Each has a name of its own: what a chat was told and what was chosen in it stay on the phone, and are nothing of the next test's. */
    called: String = "told-" + UUID.randomUUID(),
    /** Its computer is not reached until it [isThere] or [returns]. */
    away: Boolean = false) {
    val host = Computer(activity.application as MoonshipApp, profile) { null }
    val room = ChatRoom(host, TERMINAL, called, follows)
    val session = Session(host, TERMINAL)
    val fleet = ViewModelProvider(activity)[Fleet::class.java]
    private val state = WorkspaceState(fleet, host)
    /** What was asked of it, in its order, but for what stands in the field. */
    val heard = mutableListOf<JSONObject>()
    fun heard(what: String) = heard.filter { it.getString("do") == what }
    /** What it refuses and with which words, by what is asked. */
    val refuses = HashMap<String, String>()
    /** What helps where it refuses, by what is asked. */
    val offers = HashMap<String, String>()
    /** What it answers beside its yes, by what is asked. */
    val knows = HashMap<String, (JSONObject) -> JSONObject>()
    /** What it has no answer to until [answers] is called, as an agent that is busy. */
    val waits = HashSet<String>()
    private val asked = mutableListOf<JSONObject>()
    /** What its agent tells of itself and of the conversation, by what is looked at. */
    val looks = HashMap<String, JSONObject>()
    private val can = can.toList()
    private val items = LinkedHashMap<String, JSONObject>()
    private val main = Handler(Looper.getMainLooper())
    private var tell: ((ByteArray) -> Unit)? = null
    private var end: (LinkException) -> Unit = {}
    private var n = 0
    private val hello = JSONObject().put("hello", 1).put("version", version).put("chat", "9f").put("agent", agent.first).put("name", agent.second).put("folder", "/orbit").putOpt("from", from)
        .put("find", version >= "0.49").put("visuals", version >= "0.52")
    /** The files of its folder, as its computer would tell them for an "@". */
    @Suppress("UNCHECKED_CAST")
    fun files(vararg paths: String) {
        val named = ChatRoom::class.java.getDeclaredField("named").apply { isAccessible = true }.get(room) as ReadOnce<NamedFiles>
        (ReadOnce::class.java.getDeclaredField("value\$delegate").apply { isAccessible = true }.get(named) as MutableState<NamedFiles?>).value = NamedFiles.of(paths.toList())
    }
    /** The conversations its computer keeps, as one told them that was asked. */
    @Suppress("UNCHECKED_CAST")
    fun talks(vararg rows: Conversation) {
        host.projects.take(ProjectListing(emptyList(), conversations = true))
        fun <T : Any> of(name: String) = ConversationBook::class.java.getDeclaredField("$name\$delegate").apply { isAccessible = true }.get(host.conversations) as T
        of<MutableState<List<Conversation>?>>("told").value = rows.toList()
        of<MutableLongState>("link").longValue = host.connectionId
        ConversationBook::class.java.getDeclaredField("readAt").apply { isAccessible = true }.setLong(host.conversations, SystemClock.elapsedRealtime())
    }
    /** Which part of the conversation it tells by itself, as its next line begins with it. */
    fun tellsPart(part: JSONObject) { hello.put("part", part) }

    init {
        // The foot of a chat whose computer is away shows the way to that. Only a connection makes a computer be there, and only the app in front of a person.
        now("phase", if (away) Phase.Stopped else Phase.Online)
        now("background", false)
        if (follows) now("sidebar", host.sidebar.copy(talks = mapOf(TERMINAL to room.chat))) else if (host.app.has(host.id)) now("sidebar", host.sidebar.copy(chats = mapOf(TERMINAL to room.chat)))
        if (!away) {
            begins("k")
            tells()
            isReady()
        }
    }

    /** Of a conversation it was not asked for by what changed since it tells the last items alone, as many as were asked for; what is further up only as pages of it. */
    var tellsLast = false
    private var last = 0

    /** Whether the phone asks for what changed since alone. */
    private fun begins(epoch: String, silent: Boolean = false): Boolean {
        var since = false
        room.kept.connects()
        room.line.last = room.wanted()
        room.line.connect { owed, receive, over ->
            tell = receive
            end = over
            val opening = JSONObject(owed.decodeToString().substringBefore('\n'))
            since = opening.optJSONObject("since")?.optString("epoch") == epoch
            last = opening.getInt("last")
            hear(owed)
            object : ChatPipe {
                override fun write(bytes: ByteArray): Boolean {
                    hear(bytes)
                    return true
                }
                override fun close() { tell = null }
            }
        }
        if (!silent) say(hello.put("epoch", epoch))
        return since
    }

    /** That this is all there is of it so far. */
    fun isReady() = say(numbered().put("ready", true))

    /** The connection to it is lost, until it [returns]. */
    fun leaves() {
        tell = null
        end(LinkException(Failure.Offline))
    }
    /** It is there again, with what was said [since]; all of it is told where the phone knows nothing of it any more. */
    fun returns(vararg since: JSONObject, asked: Boolean = false) {
        val knows = if (asked) false.also { say(hello.put("epoch", "k")) } else begins("k")
        since.forEach { items[it.getString("id")] = it }
        val told = if (knows) since.toList() else items.values.sortedBy { it.getDouble("at") }.let { if (tellsLast) it.takeLast(last) else it }
        if (told.isNotEmpty()) tells(*told.toTypedArray())
        isReady()
    }

    /** The conversation is that of the chat [before] the app was started anew. */
    fun goesOnFrom(before: ToldChat) { items.putAll(before.items) }
    /** The chat asks how it goes on: nothing is said to that yet. */
    fun isAsked() {
        room.kept.connects()
        room.line.connect { _, _, _ -> object : ChatPipe { override fun write(bytes: ByteArray) = true; override fun close() = Unit } }
    }

    /** The same, and it [returns] to that. */
    fun isAskedForTheLast() { begins("k", silent = true) }

    /** Its program began anew: nothing of the conversation is there until it is told again. */
    fun beginsAnew() {
        items.clear()
        begins("anew")
    }

    /** Its computer is away, or there again. */
    fun away(away: Boolean) = now("phase", if (away) Phase.Stopped else Phase.Online)

    private fun <T> now(of: String, value: T) = host.now(of, value)

    private fun say(json: JSONObject) { tell?.invoke((json.toString() + "\n").toByteArray()) }
    private fun numbered() = JSONObject().put("n", ++n)

    /** Tells [set], and the state it is in with them: [more] of it than what it can and asks. */
    fun tells(vararg set: JSONObject, more: JSONObject = JSONObject()) {
        for (item in set) items[item.getString("id")] = item
        if (set.isNotEmpty()) say(numbered().put("set", JSONArray(set.toList())))
        val open = items.values.filter { it.optString("kind") == "ask" && it.optString("state") == "open" }.map { it.getString("id") }
        val now = JSONObject().put("phase", if (open.isEmpty()) "quiet" else "asking").put("can", JSONArray(can)).put("queue", JSONArray()).put("asks", JSONArray(open))
        if (open.isNotEmpty()) now.put("turn", JSONObject().put("began", 1))
        for (name in more.keys()) now.put(name, more.get(name))
        say(numbered().put("state", now))
    }

    /** What stands in its field by now, as another client of it wrote. */
    fun drafts(draft: JSONObject) = say(numbered().put("draft", draft))

    /** More of the words of [id] came. */
    fun grows(id: String, text: String) = say(numbered().put("grow", JSONObject().put("id", id).put("from", checkNotNull(room.line.item(id)).text.length).put("text", text)))

    /** The item [id] is there no more. */
    fun gone(id: String) {
        items.remove(id)
        say(numbered().put("gone", JSONArray(listOf(id))))
    }

    /** There is no chat to be had, for the reason these [words] give: the line ends with them. */
    fun isRefused(words: String) {
        say(JSONObject().put("error", words))
        end(LinkException(Failure.Offline))
    }

    /** It asks [card], and nothing else any more. */
    fun asks(card: JSONObject) {
        val over = items.values.filter { it.optString("kind") == "ask" && it.optString("state") == "open" }.map { JSONObject(it.toString()).put("state", "gone") }
        tells(*over.toTypedArray(), card)
    }

    private fun hear(bytes: ByteArray) {
        for (text in bytes.decodeToString().lines()) if (text.isNotBlank()) JSONObject(text).takeIf { it.has("do") }?.let { request ->
            // As over a line: never before whoever asked has gone on.
            main.post { take(request) }
        }
    }

    private fun take(request: JSONObject) {
        val what = request.getString("do")
        if (what != "draft") heard += request
        if (what in waits) asked += request else answer(request)
    }

    /** Answers now what it was asked while it [waits]. */
    fun answers() {
        waits.clear()
        val all = asked.toList()
        asked.clear()
        all.forEach(::answer)
    }

    private fun answer(request: JSONObject) {
        val what = request.getString("do")
        val answer = JSONObject().put("re", request.getString("key"))
        val why = refuses[what]
        if (why != null) return say(answer.put("error", why).putOpt("offer", offers[what]))
        knows[what]?.invoke(request)?.let { told -> for (name in told.keys()) answer.put(name, told.get(name)) }
        when (what) {
            "answer" -> {
                val given = JSONObject().put("by", "Ada’s phone")
                for (name in listOf("choice", "answers", "words")) given.putOpt(name, request.opt(name))
                // What an agent asks that the chat's own began is none of its items.
                items[request.getString("ask")]?.let { tells(JSONObject(it.toString()).put("state", "answered").put("answer", given)) }
            }
            // Back to before the message: it goes with all that came after it, and its words are the answer.
            "rewind" -> {
                val message = items[request.getString("id")] ?: return say(answer.put("error", "There is no such message."))
                val gone = items.keys.dropWhile { it != message.getString("id") }
                items -= gone.toSet()
                say(numbered().put("gone", JSONArray(gone)))
                answer.put("text", message.getString("text"))
            }
            "commands" -> if (!answer.has("commands")) answer.put("commands", JSONArray())
            "page" -> if (tellsLast) {
                val before = items.values.sortedBy { it.getDouble("at") }.takeWhile { it.getString("id") != request.optString("before") }
                answer.put("items", JSONArray(before.takeLast(request.getInt("count")))).put("more", before.size > request.getInt("count"))
            }
            "picture" -> picture?.let { all ->
                val from = request.getInt("from")
                val part = all.copyOfRange(from, minOf(all.size, from + 192 * 1024))
                answer.put("type", "image/png").put("bytes", all.size).put("from", from).put("data", Base64.encodeToString(part, Base64.NO_WRAP))
            }
            "look", "new-agent" -> looks[request.optString("at", what)]?.let { told -> for (name in told.keys()) answer.put(name, told.get(name)) }
            "mcp" -> {
                val told = looks.getValue("mcp")
                val servers = told.getJSONArray("servers")
                val on = if (request.getString("act") == "off") "off" else "on"
                for (at in 0 until servers.length()) servers.getJSONObject(at).let { if (it.getString("name") == request.getString("server")) it.put("state", on) }
                for (name in told.keys()) answer.put(name, told.get(name))
            }
            "item" -> answer.put("item", wholes[request.getString("id")] ?: items[request.getString("id")] ?: return say(answer.put("error", "There is no such item.")))
        }
        say(answer.put("ok", true))
    }

    /** What each of its pictures is, once there are any: a PNG. */
    var picture: ByteArray? = null

    /** What it tells whole only to whoever asks for it: an item too long for a line comes cut. */
    val wholes = HashMap<String, JSONObject>()

    /** The chat as it stands in a window: its foot under an empty conversation, between what takes [over] of the window's height at the top and
     * [under] at its end. */
    @Composable
    fun Page(over: Dp, under: Dp) = CompositionLocalProvider(LocalFleet provides fleet) {
        Column(Modifier.fillMaxSize().background(chatGround())) {
            Box(Modifier.fillMaxWidth().height(over).testTag("over"))
            Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.TopCenter) {
                OverFoot(rememberLazyListState(), { true }, Modifier.widthIn(max = chatColumn).fillMaxSize(), { Column { ChatFoot(state, session, room) } }) { Box(Modifier.fillMaxSize()) }
            }
            Box(Modifier.fillMaxWidth().height(under).testTag("under"))
        }
    }

    /** What it asks as it waits over a field that is written in: its title alone. */
    @Composable
    fun Folded() = Box(Modifier.padding(12.dp)) {
        when (val ask = room.asks.card) {
            is ChatAsk.Allow -> AllowCard(room, ask, true, CardKeys(), Modifier) {}
            is ChatAsk.Question -> QuestionCard(room, ask, true, CardKeys(), Modifier) {}
            is ChatAsk.Form -> FormCard(room, ask, true, CardKeys(), Modifier) {}
            is ChatAsk.Link -> LinkCard(room, ask, true, CardKeys(), Modifier) {}
            is ChatAsk.Secret -> SecretCard(room, ask, true, CardKeys(), Modifier) {}
            null -> GoingOn(room, true, Modifier) {}
        }
    }

    /** The conversation: each of its rows under the one before it, as its page draws them. */
    @Composable
    fun Rows() = Column(Modifier.fillMaxSize().background(chatGround()).verticalScroll(rememberScrollState()).padding(horizontal = 18.dp)) {
        for (row in chatRows(room.items, room.opened, room.state?.working == true, asks = room.state?.phase == "asking")) key(row.key) { ChatRowView(room, session, state, row) {} }
    }

    /** All of it, as its tab has it: what it was told so far, for there it goes by its computer's connection, and here is none before it [isThere]. */
    @Composable
    fun Screen() = CompositionLocalProvider(LocalFleet provides fleet) { ChatScreen(state, session, room) }

    /** The sub-agent of it that is read, in its place. */
    @Composable
    fun Helper() = CompositionLocalProvider(LocalFleet provides fleet) { HelperColumn(fleet, session, room) }

    /** The same, or the page of an answer in its place that was opened over the whole screen. */
    @Composable
    fun Front() = CompositionLocalProvider(LocalFleet provides fleet) { when (val front = fleet.panel) { is PageLarge -> PageLargeScreen(fleet, front); else -> ChatScreen(state, session, room) } }

    /** Once its tab stands: the connection is there after all, and what is asked in it is heard. */
    @Suppress("UNCHECKED_CAST")
    fun isThere() {
        returns()
        (ChatRoom::class.java.getDeclaredField("connected\$delegate").apply { isAccessible = true }.get(room) as MutableState<Boolean>).value = true
    }

    /** What waits in it, as it stands under the conversation. */
    @Composable
    fun Waits() = LazyColumn(Modifier.fillMaxWidth().background(chatGround()).padding(horizontal = 18.dp), reverseLayout = true) { waits(room, room.waitRows(3)) }

    /** What stands in the place of a conversation in which there is nothing; [old]: with those of its agent that can be gone on with instead. */
    @Composable
    fun Nothing(old: Boolean = false) = Box(Modifier.fillMaxSize().background(chatGround())) { NothingSaid(room, session, fleet = fleet.takeIf { old }) }

    private companion object {
        const val TERMINAL = 7
    }
}

/** Where all of what carries [tag] stands: whole in the window, with nothing over it and nothing beyond an edge. */
internal fun SemanticsNodeInteractionsProvider.whole(tag: String): Rect {
    val node = onNodeWithTag(tag).fetchSemanticsNode()
    val all = Rect(node.positionInRoot, Size(node.size.width.toFloat(), node.size.height.toFloat()))
    val seen = node.boundsInRoot
    assertTrue("$tag is cut: $seen of $all", seen.height >= all.height - 1.5f && seen.width >= all.width - 1.5f)
    return all
}

/** Where [card] stands at the foot of a chat, as [ToldChat.Page] draws it: between the head and the field, which is clear of the system's bar, with each
 * of its [answers] whole in it and none on another. */
internal fun SemanticsNodeInteractionsProvider.stands(card: String, vararg answers: String): Rect {
    val asked = whole(card)
    val field = whole("chat-composer")
    assertTrue("$card $asked is over the field $field", asked.bottom <= field.top + 1)
    assertTrue("the field $field is over the system's bar", field.bottom <= whole("under").top + 1)
    assertTrue("$card $asked is under the head", asked.top >= whole("over").bottom - 1)
    val all = answers.associateWith { whole(it) }
    for ((name, at) in all) {
        assertTrue("$name $at in $card $asked", at.top >= asked.top && at.bottom <= asked.bottom + 1)
        for ((other, there) in all) if (other != name) assertFalse("$name $at on $other $there", at.deflate(1f).overlaps(there))
    }
    return asked
}

/** What [card] can be answered with, by the names these have for a test. */
internal fun SemanticsNodeInteractionsProvider.answersOf(card: String): List<String> =
    onAllNodes(hasClickAction() and hasAnyAncestor(hasTestTag(card))).fetchSemanticsNodes().mapNotNull { it.config.getOrNull(SemanticsProperties.TestTag) }
        .filter { tag -> listOf("allow-main-", "deny-", "standing-", "ask-terminal-", "question-", "chat-going-", "chat-signin-").any(tag::startsWith) }

/** Every text in what carries [tag], as it is laid, and the size of its place. */
private fun SemanticsNodeInteractionsProvider.laidIn(tag: String): List<Pair<TextLayoutResult, IntSize>> =
    onAllNodes((hasTestTag(tag) or hasAnyAncestor(hasTestTag(tag))) and SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult), useUnmergedTree = true)
        .fetchSemanticsNodes().filter { it.layoutInfo.isPlaced }.flatMap { node ->
            val laid = mutableListOf<TextLayoutResult>()
            val _ = node.config[SemanticsActions.GetTextLayoutResult].action?.invoke(laid)
            laid.map { it to node.size }
        }

/** The words in what carries [tag] that are not whole there: shortened, or higher or wider than the place they have. */
internal fun SemanticsNodeInteractionsProvider.cutIn(tag: String): List<String> = laidIn(tag).filter { (result, place) ->
    val lines = 0 until result.lineCount
    result.multiParagraph.didExceedMaxLines || lines.any { result.isLineEllipsized(it) } || result.multiParagraph.height > place.height + 1 ||
        lines.any { result.getLineRight(it) - result.getLineLeft(it) > place.width + 1 }
}.map { it.first.layoutInput.text.text }

/** Those of them in which a line ends inside a word. */
internal fun SemanticsNodeInteractionsProvider.brokenIn(tag: String): List<String> = laidIn(tag).map { it.first }
    .filter { result -> breaksWord(result.layoutInput.text.text, (0 until result.lineCount - 1).map { result.getLineEnd(it) }) }.map { it.layoutInput.text.text }

/** The first text that has [words] in it, by itself and not as a part of what stands around it; in what carries the tag [within], where that is named. */
internal fun SemanticsNodeInteractionsProvider.textWith(words: String, within: String? = null): SemanticsNodeInteraction {
    val text = hasText(words, substring = true) and SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult)
    return onAllNodes(if (within == null) text else text and hasAnyAncestor(hasTestTag(within)), useUnmergedTree = true)[0]
}

/** The lines of the text that has [words] in it. */
internal fun SemanticsNodeInteractionsProvider.linesOf(words: String, within: String? = null): TextLayoutResult {
    val laid = mutableListOf<TextLayoutResult>()
    assertTrue(textWith(words, within).fetchSemanticsNode().config[SemanticsActions.GetTextLayoutResult].action!!(laid))
    return laid.single()
}

/** Where the letters in the middle of [words] stand in their text. */
internal fun SemanticsNodeInteractionsProvider.placeOf(words: String, within: String? = null): Offset {
    val text = linesOf(words, within)
    return text.getBoundingBox(text.layoutInput.text.text.indexOf(words) + words.length / 2).center
}

/** [content] in a window of [width] by [height] with words [text] times as large as they are, however large the device's own window is: where that
 * is too small, all of it is drawn smaller. In [language], where that is not the device's. */
@Composable
internal fun InWindow(width: Dp, height: Dp, text: Float = 1f, language: String? = null, content: @Composable () -> Unit) {
    val now = LocalWindowInfo.current
    val pixel = minOf(LocalDensity.current.density, now.containerSize.width / width.value, now.containerSize.height / height.value)
    val window = object : WindowInfo by now {
        override val containerSize get() = IntSize((width.value * pixel).toInt(), (height.value * pixel).toInt())
    }
    val settings = Configuration(LocalConfiguration.current).apply {
        screenWidthDp = width.value.toInt()
        screenHeightDp = height.value.toInt()
        fontScale = text
        if (language != null) setLocale(Locale.forLanguageTag(language))
    }
    val own = LocalContext.current
    val context = remember(own, language) { if (language == null) own else own.createConfigurationContext(settings) }
    // What asks the device for a permission finds its screen through the context, which one of another language does not lead to.
    val asks = checkNotNull(LocalActivityResultRegistryOwner.current)
    CompositionLocalProvider(LocalContext provides context, LocalResources provides context.resources, LocalDensity provides Density(pixel, text),
        LocalWindowInfo provides window, LocalActivityResultRegistryOwner provides asks, LocalConfiguration provides settings) {
        Box(Modifier.size(width, height).testTag("window")) { content() }
    }
}

private fun ask(id: String, of: String, title: String) = JSONObject().put("id", id).put("kind", "ask").put("at", 4).put("state", "open").put("of", of).put("title", title)

/** The answers of an approval: its yes, [between] them the others, and its no. */
private fun answers(yes: String, no: String, between: Array<out JSONObject>) = JSONArray(listOf(JSONObject().put("id", "allow").put("name", yes).put("main", true)) + between +
    JSONObject().put("id", "deny").put("name", no).put("no", true))

/** A turn that is over: the conversation can go on from it with another agent. */
internal fun turn(id: String): JSONObject = JSONObject().put("id", id).put("kind", "turn").put("at", 3).put("end", "done").put("ms", 72_000)

/** What the agent said in [turn], and what it did there. */
internal fun words(id: String, turn: String, text: String): JSONObject = JSONObject().put("id", id).put("kind", "text").put("turn", turn).put("text", text)
internal fun step(id: String, turn: String, verb: String): JSONObject = JSONObject().put("id", id).put("kind", "step").put("turn", turn).put("verb", verb).put("title", verb)
    .put("what", "crates/moonship/src/pane.rs").put("state", "done")

/** What an agent asks to run: [lines] of a command, with [choices] beside its yes and its no. */
internal fun approval(id: String, lines: Int, vararg choices: JSONObject): JSONObject = ask(id, "allow", "Run this command?")
    .put("what", "in /srv/deploy").put("code", (1..lines).joinToString("\n") { "cp target/release/part-$it.bin /srv/deploy/releases/part-$it.bin" })
    .put("why", "To put the new build in place and restart it.").put("choices", answers("Allow", "Don’t Allow", choices))

internal fun standing(id: String, name: String): JSONObject = JSONObject().put("id", id).put("name", name).put("standing", true)

/** Whether to start on a plan, which itself stands in the conversation: a title and its answers, [yes] first. */
internal fun plan(id: String, yes: String, vararg choices: JSONObject): JSONObject = ask(id, "allow", "Start on this plan?").put("choices", answers(yes, "Keep Planning", choices))

/** What an agent wants to know: one question with [choices], each with a word about it. */
internal fun question(id: String, vararg choices: String): JSONObject = ask(id, "choose", "How should a hidden pane behave?").put("skip", "stop")
    .put("questions", JSONArray(listOf(JSONObject().put("id", "q1").put("title", "How should a hidden pane behave?")
        .put("choices", JSONArray(choices.map { JSONObject().put("id", it.lowercase().replace(' ', '-')).put("name", it).put("about", "What becomes of its memory") })))))
