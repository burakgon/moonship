package com.bgnresearch.moonship

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatLine
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.kit.FindField
import com.bgnresearch.moonship.kit.Found
import com.bgnresearch.moonship.kit.LocalEnd
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.SearchField
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.tagged
import com.bgnresearch.moonship.kit.toEnd
import java.text.Normalizer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/** What says some words in a chat, or the [messages] of the person's own: its program looks through all of the conversation, of which this phone holds a part alone (0.49); where that does not
 * answer, that part is looked through here. As it comes to one of them the chat [goes] there, and nowhere where there is none. */
@Stable
internal class ChatFinding(private val line: ChatLine, private val scope: CoroutineScope, private val messages: Boolean = false, private val goes: (One?, String) -> Unit = { _, _ -> }) {
    /** An item that has them: the [line] they are in, how many [times] it has them, the [turn] it is in, and when a message was [said]. */
    data class One(val id: String, val line: String, val turn: String?, val times: Int, val said: Long?)

    val words = TextFieldState()
    val sought: String get() = words.text.toString().trim()
    /** The newest first, as far as they were told. */
    var found by mutableStateOf(emptyList<One>())
        private set
    /** The one that the chat went to. */
    private var at by mutableStateOf<Int?>(null)
    /** There may be older ones than those: they are asked for before this. */
    private var before by mutableStateOf<String?>(null)
    /** The computer is asked, or it did not say. */
    var asks by mutableStateOf(messages)
        private set
    var failed by mutableStateOf(false)
        private set
    /** What was found is only of what this phone has: the computer is asked once it is there again. */
    var partly by mutableStateOf(false)
        private set
    /** What was looked for last. */
    private var looked by mutableStateOf<String?>(null)
    private var asking: Job? = null

    /** Which of the matches is shown, the first of its item, and how many there are. None while nobody knows. */
    val count: Found?
        get() {
            if (failed || sought != looked || asks && at == null) return null
            val at = at?.takeIf { it in found.indices } ?: return Found(0, 0)
            return Found(found.subList(0, at).sumOf { it.times } + 1, found.sumOf { it.times }, more = before != null || partly && line.more, line = found[at].line)
        }

    /** Other words stand there: they are looked for a moment after the last letter. */
    fun typed() { if (sought != looked) look(if (looked == null) 0 else REST) }

    fun look(after: Long = 0) {
        asking?.cancel()
        looked = sought
        failed = false
        partly = false
        at = null
        asks = messages || sought.isNotEmpty()
        if (!asks) {
            found = emptyList()
            before = null
            return go(0)
        }
        asking = scope.launch {
            delay(after)
            ask(anew = true)
            if (!messages) go(0)
        }
    }

    /** The match before the one shown, past those that were told the next of them, and from the first of all round to the last. */
    fun older() {
        if (asks) return
        val next = at?.let { it + 1 } ?: 0
        if (next < found.size || before == null) go(if (next < found.size) next else 0) else more { go(if (next < found.size) next else 0) }
    }

    fun newer() {
        val at = at ?: return
        go(if (at > 0) at - 1 else found.lastIndex)
    }

    /** Those before the last that was told. */
    fun more(then: () -> Unit = {}) {
        if (before == null || asks) return
        asks = true
        asking = scope.launch {
            ask(anew = false)
            if (!failed) then()
        }
    }

    /** Asks until some are told, or all is looked through: that is a part at a time. */
    private suspend fun ask(anew: Boolean) {
        val had = if (anew) emptyList() else found
        var all = had
        var next = before.takeUnless { anew }
        var lost = false
        for (part in 0 until PARTS) {
            if (!line.connected) {
                lost = true
                break
            }
            val request = JSONObject().put("do", "find").putOpt("words", sought.ifEmpty { null }).putOpt("of", if (messages) "user" else null).putOpt("before", next)
            val told = try { line.ask(request, again = false) }
                catch (cancelled: CancellationException) { throw cancelled }
                // What it was to look on from is gone meanwhile.
                catch (_: ChatRefusal) { JSONObject() }
                catch (_: Exception) { null }
            if (told == null) {
                lost = true
                break
            }
            all = all + told.optJSONArray("found").objects().mapNotNull(::of)
            next = told.text("before").ifEmpty { null }
            if (all.size > had.size || next == null) break
        }
        if (lost && anew) all = here()
        found = all
        before = next.takeUnless { lost && anew }
        partly = lost && anew && all.isNotEmpty()
        failed = lost && !partly
        asks = false
    }

    /** What this phone has of it that says the words, the newest first. */
    private fun here(): List<One> {
        val all = line.items
        // A message was said as the turn after it began.
        var began: Long? = null
        return (all.lastIndex downTo 0).mapNotNull { at ->
            val item = all[at]
            if (item.kind == "turn") began = item.json.optLong("began").takeIf { it > 0 }
            if (messages && !item.own) return@mapNotNull null
            val text = if (item.kind == "step") listOfNotNull(item.about, item.acted.ifEmpty { null }).joinToString("\n") else item.plainWords
            val places = text.places(sought)
            if (text.isBlank() || places.isEmpty() && sought.isNotEmpty()) return@mapNotNull null
            val from = places.firstOrNull()?.min ?: text.indexOfFirst { !it.isWhitespace() }
            val end = text.indexOf('\n', from).let { if (it < 0) text.length else it }
            One(item.id, text.substring(text.lastIndexOf('\n', from) + 1, end).trim().take(LINE), item.turn, maxOf(places.size, 1), began.takeIf { item.own && item.turn == null })
        }
    }

    private fun of(told: JSONObject): One? = One(told.text("id").ifEmpty { return null }, told.text("line"), told.text("turn").ifEmpty { null }, told.optInt("times", 1).coerceAtLeast(1),
        told.optLong("said").takeIf { it > 0 })

    private fun go(to: Int) {
        val one = found.getOrNull(to)
        at = one?.let { to }
        goes(one, sought)
    }

    fun end() { asking?.cancel() }

    companion object {
        const val REST = 250L
        /** So much of a line is shown of what says them. */
        private const val LINE = 200
        /** The program looks through a part at a time, and as often as this it is asked for the next. */
        private const val PARTS = 30
    }
}

/** Where the list goes once that [row] is there: what a press led to, which a ring tells. [middle]: it stands in the middle of the view, at the words that light up in it; else it begins at the top.
 * [under]: nobody pressed anything, the row is where somebody reads and stands again where it did, so much of it under the lower edge. */
internal data class Jump(val row: String, val middle: Boolean = false, val under: Int? = null)

/** That a jump led to a [row], each its own. */
internal class Landed(val row: String)

/** The [words] that light up in a [row]: what was looked for, and is there. */
internal data class Lights(val row: String, val words: String)

/** The item whose row it is; none of a row of several, or of what belongs to a turn. */
internal val ChatRow.whole: String? get() = when (this) {
    is ChatRow.Said -> item.id
    is ChatRow.Words -> item.id
    is ChatRow.Thought -> item.id
    is ChatRow.Step -> item.id
    is ChatRow.Listed -> item.id
    is ChatRow.Answered -> item.id
    is ChatRow.Note -> item.id
    is ChatRow.Other -> item.id
    else -> null
}

/** What has to be open so that [item] has a row of its own: the sub-agents' steps it was done in; the line that holds it, or the outermost of those, among what went well beside it or the sub-agents it
 * was begun with; and its [turn], where that folded it away. [itself]: it is open, too. */
internal fun toSee(item: ChatItem, items: List<ChatItem>, opened: Map<String, Boolean>, shows: String, left: Map<String, Int> = emptyMap(), turn: String? = item.turn,
    itself: Boolean = true): Set<String> {
    val within = ArrayList(listOf(item))
    while (true) within += items.firstOrNull { it.id == within.last().within && it !in within } ?: break
    val own = within.last()
    val open = linkedSetOf(stripKey(own.id))
    if (itself) open += item.id
    for (step in within.drop(1)) open += step.id
    val of = setOf(own.id)
    while (true) {
        val rows = chatRows(items, opened + open.associateWith { true }, working = false, shows, left = left)
        if (rows.any { it.whole == item.id }) return open
        if (!open.add(rows.firstNotNullOfOrNull { it.folds(of) } ?: turn ?: return open)) return open
    }
}

// How letters are taken for one another, as the program does that looks for them (`letters.rs`): great and small ones, one that was typed without a mark for any, one with a mark for that
// alone. Every i is the same one.
private fun small(c: Char) = if (c == 'İ') 'i' else c.lowercaseChar()
private fun meant(typed: Char, c: Char): Boolean {
    val (want, found) = small(typed) to small(c)
    if (want == found) return true
    if (want.code >= 128) return typed == 'ı' && c == 'I'
    return found.code >= 128 && want == if (found == 'ı') 'i' else Normalizer.normalize(found.toString(), Normalizer.Form.NFD).first()
}

/** Where [words] stand in this text. */
internal fun String.places(words: String): List<TextRange> {
    val found = ArrayList<TextRange>()
    var at = 0
    while (words.isNotEmpty() && at + words.length <= length) {
        var same = 0
        while (same < words.length && meant(words[same], this[at + same])) same++
        if (same == words.length) found += TextRange(at, at + same)
        at += if (same == words.length) same else 1
    }
    return found
}

/** What is looked for in the row that is drawn, where that is the one found; else nothing. */
internal val LocalSought = compositionLocalOf { "" }

/** The ground of the words that were looked for, as of a match in a Terminal. */
internal val FOUND_TINT = Color(0xFFFF9500).copy(alpha = .47f)

/** The words of a line in which what is looked for lights up. */
@Composable
internal fun lit(words: String): AnnotatedString {
    val sought = LocalSought.current
    return remember(words, sought) { buildAnnotatedString {
        append(words)
        for (place in words.places(sought)) addStyle(SpanStyle(background = FOUND_TINT), place.min, place.max)
    } }
}

/** The quiet ring about where a jump led, for the eye to find it: it stands for a second and goes then. It is inside the edge of a plane with that [corner], and around what has none. */
@Composable
internal fun Modifier.rings(room: ChatRoom, row: String, corner: Dp? = null): Modifier {
    val landed = room.landed?.takeIf { it.row == row } ?: return this
    val alpha = remember(landed) { Animatable(1f) }
    LaunchedEffect(landed) {
        delay(1_000)
        alpha.animateTo(0f, tween(900))
        if (room.landed === landed) room.landed = null
    }
    val tint = ink.tint
    return drawWithContent {
        drawContent()
        val line = 2.dp.toPx()
        val (beside, over) = if (corner != null) -line / 2 to -line / 2 else 8.dp.toPx() to 4.dp.toPx()
        drawRoundRect(tint, Offset(-beside, -over), Size(size.width + beside * 2, size.height + over * 2), CornerRadius((corner ?: 10.dp).toPx()), Stroke(line), alpha.value * .65f)
    }
}

/** Find in what [session] shows: in the whole of its chat, where its program looks through that, else in its Terminal. */
internal fun Computer.find(session: Session) {
    val room = chatShown(session)?.takeIf { it.hello?.find == true || it.finding != null }
    if (room != null) room.find() else session.openFind()
}

/** Looks for what is typed, and once more for what the computer did not say, when its chat is there again. */
@Composable
private fun Follows(finding: ChatFinding, room: ChatRoom) {
    LaunchedEffect(finding) { snapshotFlow { finding.sought }.collect { finding.typed() } }
    LaunchedEffect(finding, room.ready, finding.failed || finding.partly) {
        if (!room.ready || !finding.failed && !finding.partly) return@LaunchedEffect
        delay(ChatFinding.REST)
        finding.look()
    }
}

/** The bar of what is looked for in a chat, in the place of its field and as high: Up goes to the older ones. */
@Composable
internal fun ChatFindRow(room: ChatRoom, finding: ChatFinding) {
    Follows(finding, room)
    Box(Modifier.fillMaxWidth().height(Measure.foot), contentAlignment = Alignment.Center) {
        FindField(finding.words, t(R.string.chat_find), finding.count.takeUnless { room.turns.goes }, { if (it < 0) finding.older() else finding.newer() }, room::endFind,
            Modifier.widthIn(max = Measure.page).padding(horizontal = Measure.margin), tag = "chat-find", upwards = true)
    }
}

/** The person's own messages in the chat, the newest first, over all of it; a press leads back to one, however long ago it was. Beside the chat ([leave] none) the list stays. */
@Composable
internal fun AboutMessages(room: ChatRoom, leave: (() -> Unit)?, back: () -> Unit) {
    val scope = rememberCoroutineScope()
    val finding = remember(room) { ChatFinding(room.line, scope, messages = true) }
    val shows = prefs.chatSteps
    Follows(finding, room)
    DisposableEffect(finding) { onDispose(finding::end) }
    Column(Modifier.fillMaxSize().tagged("about-messages-page")) {
        PageHead(t(R.string.about_messages), back = back, tag = "about-inside")
        SearchField(finding.words, t(R.string.space_find), "messages-find")
        val found = finding.found
        if (found.isEmpty()) {
            val place = if (finding.failed || !room.there) PlaceState.Failed else if (finding.asks) PlaceState.Reading else PlaceState.Empty
            return@Column PlaceState(place, "", tag = "messages-place", retry = { finding.look() }, failed = t(R.string.net_why_silent),
                empty = if (finding.sought.isEmpty()) PlaceWords(t(R.string.about_messages_none), icon = G.MessagesSquare) else PlaceWords(t(R.string.no_results), icon = G.Search))
        }
        val list = rememberLazyListState()
        val says = engineSays()
        val keyboard = LocalSoftwareKeyboardController.current
        LaunchedEffect(list) { list.interactionSource.interactions.collect { if (it is DragInteraction.Start) keyboard?.hide() } }
        // The next of them come before the last of those told is in sight.
        val near by remember(list, found) { derivedStateOf { (list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) >= found.size - 8 } }
        LaunchedEffect(near, found) { if (near) finding.more() }
        LazyColumn(Modifier.fillMaxSize().toEnd().tagged("messages-list"), list, PaddingValues(bottom = Measure.margin + LocalEnd.current), horizontalAlignment = Alignment.CenterHorizontally) {
            items(found, key = { it.id }) { one ->
                RuledRow(Modifier.widthIn(max = Measure.page).clickable(role = Role.Button) {
                    if (leave != null) back()
                    leave?.invoke()
                    room.go(one, "", shows)
                }.tagged("message-${one.id}")) {
                    Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                        NameText(visibleText(if (one.line in WORDLESS) says(one.line) else one.line), maxLines = 2)
                        if (one.said != null) Text(saidWhen(room, one.said), color = ink.muted, style = Type.second)
                    }
                }
            }
            if (finding.asks) item("more") { Box(Modifier.fillMaxWidth().padding(14.dp), contentAlignment = Alignment.Center) { TurningRing(size = 18.dp) } }
        }
    }
}

/** What the computer says of a message that has pictures and no words. */
private val WORDLESS = setOf("A picture", "Pictures")
