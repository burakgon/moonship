package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.AnswerPair
import com.bgnresearch.moonship.kit.AskPlane
import com.bgnresearch.moonship.kit.MainAnswer
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PlainAnswer
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Status
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.fades
import com.bgnresearch.moonship.kit.grown
import com.bgnresearch.moonship.kit.lowWindow
import com.bgnresearch.moonship.kit.tells
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import org.json.JSONObject

internal fun ChatItem.objects(name: String): List<JSONObject> =
    json.optJSONArray(name)?.let { a -> (0 until a.length()).mapNotNull { a.optJSONObject(it) } }.orEmpty()

/** What a keyboard's keys do for the card over an empty field. The card in sight says so while it is there. */
internal class CardKeys {
    class Does(
        /** Return answers a question. */
        val enter: (() -> Unit)? = null,
        /** With Ctrl or ⌘ it allows. */
        val command: (() -> Unit)? = null,
        /** ← and → go to the question before, and on again. */
        val back: (() -> Unit)? = null,
        val forth: (() -> Unit)? = null,
        /** Esc folds a question to a line, whatever stands in the field, and opens it. */
        val fold: (() -> Unit)? = null)

    var does: (() -> Does)? = null
    val enter get() = does?.invoke()?.enter
    val command get() = does?.invoke()?.command
    val back get() = does?.invoke()?.back
    val forth get() = does?.invoke()?.forth
    val fold get() = does?.invoke()?.fold
}

/** A card that comes while words stand in the field takes no press for a moment and a half: whoever writes did not mean it. And none while
 * an answer to it is on its way. */
@Composable
internal fun settled(room: ChatRoom, card: ChatItem): Boolean {
    val asks = room.asks
    var ready by remember { mutableStateOf(room.draft.isBlank() || asks.stood >= WRITING) }
    LaunchedEffect(Unit) {
        if (!ready) {
            delay((WRITING - asks.stood).coerceAtLeast(1))
            ready = true
        }
    }
    return ready && card.id !in asks.answering
}

private const val WRITING = 1_500L

/** How high what is asked may stand before it scrolls: [lines] at the size the person reads in, and never more than a third of the window ([share]), for
 * its answers stand under it. In a low window they stand beside it, and it is as high as the plane lets it. */
@Composable
internal fun most(lines: Dp, share: Float = 1 / 3f): Dp {
    val density = LocalDensity.current
    val window = with(density) { LocalWindowInfo.current.containerSize.height.toDp() }
    val high = lines * density.fontScale
    return if (lowWindow) high else minOf(high, maxOf(96.dp, window * share))
}

/** Who asks. */
@Composable
internal fun asker(room: ChatRoom): String = room.hello?.name?.ifEmpty { null } ?: t(R.string.card_agent)

/** What a card is called over what it is about. A [title] that is longer than the plane's head holds is read whole at the beginning of what
 * scrolls under it, and the head says who asks. */
@Composable
internal fun headOf(agent: String, title: String, folded: Boolean): String =
    if (folded || title.length <= LONG_TITLE) title else t(R.string.card_asks, agent)

/** More letters than a plane's head holds. */
internal const val LONG_TITLE = 110

/** What an agent asks to be allowed, over the field: what it is about, whole, and the agent's own answers. What is written under it in the
 * field goes along with its no as what to do instead.
 *
 * Nothing of what is asked is hidden: it wraps, never ends in an ellipsis, and shows its control and bidirectional characters as what they
 * are; of several folders each keeps its beginning and its end. Allow counts once the end of it has been in view; until then a press brings that in. */
@Composable
internal fun AllowCard(room: ChatRoom, ask: ChatAsk.Allow, folded: Boolean, keys: CardKeys, modifier: Modifier, unfold: () -> Unit) {
    val asks = room.asks
    val card = ask.item
    val json = card.json
    val ready = settled(room, card)
    val asked = remember(json) { Asked.of(json) }
    val whose = remember(json) { AskedFor.of(json) }
    LaunchedEffect(asks.cut) { if (asks.cut && !asks.missed) asks.fetch() }
    val list = rememberLazyListState()
    val end = remember { BringIntoViewRequester() }
    val scope = rememberCoroutineScope()
    suspend fun toItsEnd() {
        list.animateScrollToItem((list.layoutInfo.totalItemsCount - 1).coerceAtLeast(0))
        end.bringIntoView()
        asks.saw(card)
    }
    val agent = asker(room)
    val title = visible(when {
        asked.folder != null -> t(R.string.card_trust, agent, asked.folder)
        asked.file != null -> t(R.string.card_edit, asked.file)
        asked.gone != null -> t(R.string.card_delete, asked.gone)
        else -> said(card.title).ifEmpty { t(R.string.chat_allow_title) }
    }, breaks = false)
    val head = headOf(agent, title, folded)
    val body = head != title && !folded || asked.any
    fun allow(id: String) {
        if (!ready || !asks.takesPress) return
        when (asks.press(body)) {
            AllowPress.Fetch -> asks.fetch()
            AllowPress.Show -> scope.launch { toItsEnd() }
            AllowPress.Send -> asks.answer(card, id)
        }
    }
    // A no is one at once. Only words written for this card go with it: others stay in the field.
    fun refuse(id: String) { if (ready && asks.takesPress) asks.deny(card, id) }
    val main = ask.main
    val no = ask.no
    val plan = asked.plan
    val steps = if (plan) room.stepsPlanned(json) else 0
    // The notes on its plan that wait: they go with any answer, and what they are for is another plan. With any, its no leads.
    val notes = if (no == null) 0 else asks.plans.waiting(card)
    val noted = if (notes == 0) null else pluralStringResource(R.plurals.plan_keep_planning, notes, notes)
    Keyed(keys, CardKeys.Does(command = when {
        folded -> null
        no != null && noted != null -> ({ refuse(no.optString("id")) })
        else -> main?.let { { allow(it.optString("id")) } }
    }))
    val alone = main == null && no == null && ask.others.isEmpty()
    // The rest of it is on its way.
    val coming = asks.cut && !asks.missed
    // A window as low as a phone on its side has no height for a plan's answers above each other.
    val stacked = plan && !lowWindow
    fun other(choice: JSONObject) = if (choice.optBoolean("no")) refuse(choice.optString("id")) else allow(choice.optString("id"))
    AskPlane(Status.Question, head, modifier, if (folded) "card-folded" else "allow-${card.id}",
        trailing = listOfNotNull(when {
            steps > 0 -> pluralStringResource(R.plurals.card_steps, steps, steps)
            asked.change -> lineWords(asked.added, asked.removed)
            else -> null
        }, cardOf(room, card)).joinToString(" · ").ifEmpty { null }, folded = folded, unfold = unfold, spoken = if (head == title && asked.folder == null) t(R.string.card_asks_what, agent, title) else null, scrolls = false, answers = {
            Refused(asks.notTaken[card.id], card.id)
            if (asks.missed) CardNote(t(R.string.card_not_fetched), Modifier.testTag("allow-missed-${card.id}"))
            else if (json.optBoolean("cut") && !asks.cut) CardNote(t(R.string.chat_cut_whole))
            if (notes > 0) NotesGo(notes)
            when {
                // One press each way, one above the other: the blue one first, and to keep planning last, but where there are notes for that.
                stacked -> {
                    if (no != null && noted != null) MainAnswer(noted, tag = "deny-${card.id}", enabled = ready) { refuse(no.optString("id")) }
                    if (main != null) {
                        if (noted == null) MainAnswer(name(main), tag = "allow-main-${card.id}", enabled = ready, busy = coming) { allow(main.optString("id")) }
                        else PlainAnswer(name(main), tag = "allow-main-${card.id}", enabled = ready) { allow(main.optString("id")) }
                    }
                    for (choice in ask.others) PlainAnswer(name(choice), tag = "standing-${choice.optString("id")}", enabled = ready) { other(choice) }
                    if (no != null && noted == null) PlainAnswer(name(no), tag = "deny-${card.id}", enabled = ready) { refuse(no.optString("id")) }
                }
                main != null && no != null && noted != null -> AnswerPair(name(main), noted, { allow(main.optString("id")) }, { refuse(no.optString("id")) },
                    plainEnabled = ready, mainEnabled = ready, plainTag = "allow-main-${card.id}", mainTag = "deny-${card.id}")
                main != null && no != null -> AnswerPair(name(no), name(main), { refuse(no.optString("id")) }, { allow(main.optString("id")) },
                    plainEnabled = ready, mainEnabled = ready, busy = coming, plainTag = "deny-${card.id}", mainTag = "allow-main-${card.id}")
                main != null -> MainAnswer(name(main), tag = "allow-main-${card.id}", enabled = ready, busy = coming) { allow(main.optString("id")) }
                no != null -> PlainAnswer(name(no), tag = "deny-${card.id}", enabled = ready) { refuse(no.optString("id")) }
            }
            if (!plan) for (choice in ask.others) StandingAnswer(name(choice), "standing-${choice.optString("id")}", ready) { other(choice) }
            else if (!stacked) for (two in ask.others.chunked(2)) Row(horizontalArrangement = Arrangement.spacedBy(Measure.gap)) {
                for (choice in two) PlainAnswer(name(choice), Modifier.weight(1f), "standing-${choice.optString("id")}", enabled = ready) { other(choice) }
            }
            // Some of what is asked in the agent's own Terminal is only answered there; and once an answer did not go, it can be.
            if (alone || asks.notTaken[card.id] != null) ToTerminal(room, card, main = alone)
        }, content = if (!body && whose == null) null else ({
            if (whose != null) AskedForLine(room, whose)
            if (body) AskedBody(asked, title.takeIf { head != it }, list, end, card.id, { scope.launch { toItsEnd() } }) { asks.saw(card) }
        }))
}

/** How many notes on its plan go with an answer, over its answers. */
@Composable
private fun NotesGo(count: Int) = Row(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}.testTag("ask-notes"), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
    Glyph(G.MessageSquareText, tint = ink.muted, size = 16.dp.grown())
    NameText(pluralStringResource(R.plurals.plan_notes_go, count, count), Modifier.weight(1f), ink.muted, Type.second)
}

/** What the keys do here for as long as this stands. */
@Composable
internal fun Keyed(keys: CardKeys, does: CardKeys.Does) {
    val now by rememberUpdatedState(does)
    DisposableEffect(keys) {
        val own = { now }
        keys.does = own
        onDispose { if (keys.does === own) keys.does = null }
    }
}

/** An answer's name in the phone's language; an agent's own as it words it. */
@Composable
private fun name(choice: JSONObject): String = visible(said(choice.optString("name")), breaks = false)

/** An answer that holds from now on ("Always allow cargo bench"): words under the two that count once. */
@Composable
internal fun StandingAnswer(words: String, tag: String, enabled: Boolean, press: () -> Unit) {
    Box(Modifier.fillMaxWidth().heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.corner))
        .clickable(enabled, role = Role.Button, onClick = press).testTag(tag).padding(horizontal = Measure.gap, vertical = 6.dp), contentAlignment = Alignment.Center) {
        NameText(words, color = if (enabled) ink.muted else ink.quiet, style = Type.second, align = TextAlign.Center)
    }
}

/** Why an answer did not go, over the buttons it was given with. */
@Composable
internal fun Refused(why: String?, card: String) {
    if (why == null) return
    CardNote(when (why) {
        QuestionKeeper.LINGERS -> t(R.string.chat_question_lingers)
        ChatPlans.TOO_MUCH -> t(R.string.plan_too_much)
        else -> said(why)
    }, Modifier.testTag("refused-$card"))
}

@Composable
private fun CardNote(words: String, modifier: Modifier = Modifier) =
    NameText(words, modifier.fillMaxWidth().tells(words), color = ink.warning, style = Type.second)

/** The way to where a card can be answered, if its agent asks in a Terminal of its own. */
@Composable
internal fun ToTerminal(room: ChatRoom, card: ChatItem, main: Boolean) {
    if (card.json.optJSONObject("action")?.optString("id") != ChatRoom.TERMINAL) return
    if (main) MainAnswer(t(R.string.chat_show_terminal), tag = "ask-terminal-${card.id}", onClick = room::showTerminal)
    else PlainAnswer(t(R.string.chat_show_terminal), tag = "ask-terminal-${card.id}", onClick = room::showTerminal)
}

/** A line of what is asked. One that is very long comes in pieces, the later ones [more] of it. */
internal class AskedLine(val text: String, val tone: Tone = Tone.Same, val more: Boolean = false)

/** The lines of a change, and the [file] it is made to where that is only one, which is there afterwards too. */
internal class AskedChange(val lines: List<AskedLine>, val file: String?)

/** What an approval is about, as it is drawn: read once from the card. */
internal class Asked(
    /** The one file a change is made to: the title names it. */
    val file: String?,
    /** What a change takes away whole, where it does nothing else and the card is about just that: the title names it, and asks to delete it. */
    val gone: String?,
    /** The last part of the folder an agent asks to be trusted in, where that is one. */
    val folder: String?,
    /** Several folders it asks about at once, whole: each stands on a line of its own. */
    val folders: List<String>,
    val what: String?, val lines: List<AskedLine>, val change: Boolean, val why: String?, val partial: String?,
    /** It asks whether to start on a plan: it names the text it asks about. One of an older program does not, and is told by its no, which keeps planning. */
    val plan: Boolean) {
    val added = lines.count { it.tone == Tone.Added && !it.more }
    val removed = lines.count { it.tone == Tone.Removed && !it.more }
    /** What of its reason is read before what is asked: what that is for. What else it says, as that a command runs outside the sandbox, stands [under] it, right before
     * the answers, and so does all of a long one, as a tool's own words about itself. With nothing between them all of it is one. */
    val over: String? = why?.substringBefore('\n')?.takeIf { lines.isNotEmpty() && it.isNotBlank() && it.length <= LONG_REASON }
    val under: String? = if (over == null) why else why?.substringAfter('\n', "")?.ifBlank { null }
    /** There is more to read than its title. */
    val any get() = what != null || folders.isNotEmpty() || lines.isNotEmpty() || why != null || partial != null

    companion object {
        /** More letters than are read before a command that is to be in sight with them. */
        private const val LONG_REASON = 300

        fun of(json: JSONObject): Asked {
            fun words(name: String) = (json.opt(name) as? String)?.ifEmpty { null }
            val change = words("diff")?.let { changeOf(visible(it, breaks = false)) }
            val file = change?.file
            val what = words("what")
            // A change of which not all is here yet names less than it is about.
            val named = change?.lines.orEmpty().filter { it.tone == Tone.File || it.tone == Tone.Gone }
            val gone = named.joinToString(", ") { it.text }.takeIf { names -> named.isNotEmpty() && named.all { it.tone == Tone.Gone } && names == what?.let { visible(it, breaks = false) } }
            val choices = json.optJSONArray("choices")
            val folders = trustedIn(json)
            return Asked(file, gone, folders.singleOrNull()?.let(::lastPart)?.ifEmpty { null }, folders.takeIf { it.size > 1 }.orEmpty(),
                what?.takeUnless { gone != null || file != null && file in it || folders.size > 1 },
                inPieces(change?.lines ?: words("code")?.let { codeLines(given(json, it)) }.orEmpty()), change != null, AskedFor.why(json), words("partial"),
                json.opt("plan") is String || (0 until (choices?.length() ?: 0)).any { at -> choices?.optJSONObject(at)?.let { it.optBoolean("no") && it.optString("name") == "Keep Planning" } == true })
        }
    }
}

/** The folders the question of trust is about, whole: where they are several each by itself (`folders`), else what it is about. None of any other card. */
internal fun trustedIn(card: JSONObject): List<String> {
    if (!card.optBoolean("trust")) return emptyList()
    val several = card.optJSONArray("folders")?.let { all -> (0 until all.length()).mapNotNull { at -> (all.opt(at) as? String)?.ifEmpty { null } } }.orEmpty()
    return if (several.size > 1) several else listOfNotNull((card.opt("what") as? String)?.ifEmpty { null })
}

private fun lastPart(folder: String) = folder.trimEnd('/').substringAfterLast('/')

/** The last part of each of [folders], as a line names them: "orbit", "web and server". */
internal fun called(folders: List<String>): Say = Say.all(listed(folders.map { visible(lastPart(it), breaks = false) }, folders.size))

/** The sentence that a question about [folders] leaves: "Trusted orbit", "Not trusted: web and server". */
internal fun trusted(folders: List<String>, denied: Boolean): Say =
    Say.of(if (denied) R.string.chat_not_trusted else if (folders.size > 1) R.string.chat_trusted_folders else R.string.chat_trusted, called(folders))

/** The lines of a command or of a tool's input. What ends with a break has no line after it. */
private fun codeLines(code: String) = code.removeSuffix("\n").split('\n').map { AskedLine(it) }

/** The change that [diff] tells. The name of a file stands over its lines, but where there is only one: then the title names it. */
internal fun changeOf(diff: String): AskedChange {
    val lines = changeLines(diff)
    val names = lines.filter { it.tone == Tone.File || it.tone == Tone.Gone }
    val file = names.map { it.text }.distinct().singleOrNull()?.takeIf { names.none { it.tone == Tone.Gone } }
    return AskedChange((if (file == null) lines else lines - names.toSet()).map { AskedLine(it.text, it.tone) }, file)
}

/** No line is laid out at more than so many letters at once: a tool's input may be one line of megabytes. */
private const val LONG_LINE = 2_000

private fun inPieces(lines: List<AskedLine>): List<AskedLine> = if (lines.none { it.text.length > LONG_LINE }) lines else lines.flatMap { line ->
    val pieces = ArrayList<AskedLine>()
    var from = 0
    do {
        var to = minOf(from + LONG_LINE, line.text.length)
        if (to < line.text.length && line.text[to - 1].isHighSurrogate()) to--
        pieces += AskedLine(line.text.substring(from, to), line.tone, more = from > 0)
        from = to
    } while (from < line.text.length)
    pieces
}

/** The steps of the plan an approval asks about, as they are numbered in its words. */
private fun ChatRoom.stepsPlanned(ask: JSONObject): Int {
    val planned = (ask.opt("plan") as? String)?.let { plan -> items.firstOrNull { it.id == plan } }
        ?: ask.optString("step").ifEmpty { null }?.let { step -> items.firstOrNull { it.id == "planned-$step" } }
        ?: items.lastOrNull { it.id.startsWith("planned-") }
    return planned?.text.orEmpty().lineSequence().count { NUMBERED.containsMatchIn(it) }
}

private val NUMBERED = Regex("^ *\\d+[.)]")

/** What is asked, whole, as high as it is up to some seven lines, and what it is for over them: then it scrolls, and says how many lines are out of sight below. A
 * press on that goes [on] to its end. [seen] once that was in view. */
@Composable
private fun AskedBody(asked: Asked, title: String?, list: LazyListState, end: BringIntoViewRequester, card: String, on: () -> Unit, seen: () -> Unit) {
    val before = (if (title != null) 1 else 0) + (if (asked.what != null) 1 else 0) + (if (asked.over != null) 1 else 0) + asked.folders.size
    // How many lines begin from each one on.
    val from = remember(asked) { IntArray(asked.lines.size + 1).also { all -> for (at in asked.lines.indices.reversed()) all[at] = all[at + 1] + if (asked.lines[at].more) 0 else 1 } }
    val below by remember(asked, before, list) { derivedStateOf {
        list.layoutInfo.visibleItemsInfo.lastOrNull()?.let { from[(it.index + 1 - before).coerceIn(0, asked.lines.size)] } ?: 0
    } }
    // Another text may come in the place of this one, the whole of what was cut: its end is seen once it is laid out.
    var ends by remember { mutableStateOf(false) }
    val sees by rememberUpdatedState(seen)
    LaunchedEffect(asked) {
        repeat(2) { withFrameNanos {} }
        snapshotFlow { ends }.first { it }
        sees()
    }
    Box(Modifier.fillMaxWidth()) {
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = most(if (asked.over == null) 160.dp else 208.dp)).fades(16.dp, vertical = true, { if (list.canScrollBackward) 0f else 1f },
            { if (list.canScrollForward) 0f else 1f }).testTag("allow-code-$card"), list) {
            if (title != null) item("title") { NameText(title, Modifier.padding(bottom = Measure.gap)) }
            if (asked.what != null) item("what") {
                NameText(visible(asked.what, breaks = false), Modifier.padding(bottom = if (asked.lines.isEmpty()) 0.dp else 6.dp), color = ink.muted, style = Type.code)
            }
            if (asked.over != null) item("over") {
                NameText(visible(saidLines(asked.over), breaks = false), Modifier.padding(bottom = Measure.gap).testTag("allow-reason-$card"), color = ink.muted, style = Type.second)
            }
            // The end of a folder says which it is: a long one is cut in its middle, and read out whole. Large words have no such line, and are whole.
            for ((at, folder) in asked.folders.withIndex()) item("folder-$at") {
                Text(visible(folder, breaks = false), Modifier.padding(top = if (at == 0) 0.dp else 6.dp).testTag("allow-folder-$at"), color = ink.text, style = Type.code,
                    maxLines = if (largeText) Int.MAX_VALUE else 1, overflow = TextOverflow.MiddleEllipsis)
            }
            items(asked.lines.size) { at -> CodeLine(asked.lines[at], asked.change, first = at == 0, last = at == asked.lines.lastIndex) }
            if (asked.under != null) item("why") {
                NameText(visible(saidLines(asked.under), breaks = false), Modifier.padding(top = if (before + asked.lines.size > 0) Measure.gap else 0.dp), color = ink.muted, style = Type.second)
            }
            if (asked.partial != null) item("partial") { NameText(said(asked.partial), Modifier.padding(top = Measure.gap), color = ink.warning, style = Type.second) }
            item("end") {
                DisposableEffect(Unit) { onDispose { ends = false } }
                Box(Modifier.fillMaxWidth().height(1.dp).bringIntoViewRequester(end).onGloballyPositioned { ends = it.boundsInWindow().height > 0f })
            }
        }
        if (below > 0) Row(Modifier.align(Alignment.BottomCenter).minimumInteractiveComponentSize().clip(RoundedCornerShape(16.dp)).background(Plane.raised)
            .border(1.dp, Plane.line, RoundedCornerShape(16.dp)).clickable(role = Role.Button, onClick = on).testTag("allow-more-$card").padding(horizontal = 12.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(pluralStringResource(R.plurals.chat_more_lines, below, below), color = ink.text, style = Type.second)
            Glyph(G.ChevronDown, tint = ink.muted, size = 14.dp.grown())
        }
    }
}

/** A line of a command as it is given; one of a change with its sign in a column of its own, on the colour of what it adds or takes away. */
@Composable
private fun CodeLine(line: AskedLine, change: Boolean, first: Boolean, last: Boolean) {
    val tint = when (line.tone) { Tone.Added -> ink.good; Tone.Removed -> ink.danger; else -> null }
    val top = if (first) 10.dp else 0.dp
    val low = if (last) 10.dp else 0.dp
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(top, top, low, low)).background(Plane.field).background(tint?.copy(alpha = .11f) ?: Color.Transparent)
        .padding(start = if (change) 8.dp else 10.dp, end = 10.dp, top = if (first) 6.dp else 2.dp, bottom = if (last) 6.dp else 2.dp)
        .semantics(mergeDescendants = true) {}) {
        if (change) Text(if (line.more) "" else when (line.tone) { Tone.Added -> "+"; Tone.Removed -> "−"; else -> "" }, Modifier.width(14.dp.grown()), color = tint ?: ink.muted,
            style = Type.code, maxLines = 1, softWrap = false)
        Text(line.text.ifEmpty { " " }, Modifier.weight(1f), color = if (line.tone == Tone.Same || tint != null) ink.text else ink.muted, style = Type.code)
    }
}

/** What an approval is for, as it is: its own line breaks as ␊. Those of a tool's input as JSON are its layout, and
 * those of one read from the agent's screen (`"drawn":true`) are the screen's: neither is part of what is given. */
internal fun given(card: JSONObject, code: String): String =
    visible(code, breaks = !card.optBoolean("drawn") && !code.trimStart().let { it.startsWith("{") || it.startsWith("[") })

/** What a program will be given, as it is: line breaks as ␊ (and a break), other control characters as their pictures,
 * bidirectional and invisible marks as ‹U+202E›. [breaks] false keeps a line break as a plain break. */
internal fun visible(text: String, breaks: Boolean): String = buildString {
    for (c in text) when {
        c == '\n' -> append(if (breaks) "␊\n" else "\n")
        c == '\r' -> append('␍')
        c.code < 0x20 -> append((0x2400 + c.code).toChar())
        c.code == 0x7f -> append('␡')
        c.code in 0x80..0x9f || c in "\u061c\u200b\u200c\u200d\u200e\u200f\u2060\ufeff" || c.code in 0x202a..0x202e || c.code in 0x2066..0x2069 ->
            append("‹U+%04X›".format(c.code))
        else -> append(c)
    }
}
