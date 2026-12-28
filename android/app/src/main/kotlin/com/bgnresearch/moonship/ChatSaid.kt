package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.layout.HorizontalAlignmentLine
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.More
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.fades
import com.bgnresearch.moonship.kit.grown
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import kotlinx.coroutines.delay

// What there is to know of something that was said besides its words: what it quotes, when it was said, and that of a long one the first rows are enough.

/** One text that a message quotes: [from] where, and its language where it is [code]. */
internal class SaidQuote(val from: String, val text: String, val code: String?) {
    /** Its first line with words, as it reads: without the marks of its Markdown. */
    val first: String get() {
        val line = text.lineSequence().map { it.trim() }.firstOrNull { it.isNotEmpty() }.orEmpty()
        return if (code != null) line else line.trimStart('#', '>').trimStart().replace("**", "").replace("__", "").replace("`", "")
    }
}

/** What a message quotes before its [own] words. */
internal class SaidQuotes(val all: List<SaidQuote>, val own: String)

/** The quotes a message begins with, as a field sends them ([withQuotes]): blocks of lines begun with ">", where each is from in bold on its first. None where it
 * begins with no such one, or has nothing to say beside them. */
internal fun quotesOf(message: String): SaidQuotes? {
    if (!message.startsWith('>')) return null
    val from = ArrayList<String>()
    val texts = ArrayList<ArrayList<String>>()
    var at = 0
    var quoting = false
    while (at < message.length) {
        val end = message.indexOf('\n', at).let { if (it < 0) message.length else it }
        val line = message.substring(at, end)
        if (line.startsWith('>')) {
            val said = line.substring(1).removePrefix(" ")
            if (quoting) texts.last() += said
            else {
                if (said.length < 5 || !said.startsWith("**") || !said.endsWith("**")) return null
                from += said.substring(2, said.length - 2)
                texts += ArrayList<String>()
                quoting = true
            }
        } else if (line.isBlank()) quoting = false
        else break
        at = minOf(end + 1, message.length)
    }
    if (from.isEmpty() || at >= message.length) return null
    return SaidQuotes(from.mapIndexed { n, name ->
        val lines = texts[n].dropWhile { it.isEmpty() }.dropLastWhile { it.isEmpty() }
        val code = lines.firstOrNull()?.takeIf { lines.size > 1 && it.startsWith("```") && lines.last().startsWith("```") }?.trimStart('`')
        SaidQuote(name, (if (code == null) lines else lines.subList(1, lines.size - 1)).joinToString("\n"), code)
    }, message.substring(at))
}

/** The words of a message as its bubble has them: what it quotes stands over that, and what it calls by its name has that alone. */
internal val ChatItem.ownWords: String get() = namesAlone(quotesOf(text)?.own ?: text)

/** What is quoted to reply to something that was said: its first lines with words. */
internal fun replyTo(text: String): String {
    val lines = text.lineSequence().filter { it.isNotBlank() }.take(REPLY + 1).toList()
    return lines.take(REPLY).joinToString("\n") + if (lines.size > REPLY) "\n…" else ""
}

private const val REPLY = 4

/** Where one's own words are from, as a quote of them tells the agent. */
internal const val YOU = "You"

/** When something was said, in ms by its computer's clock, as its turn tells it: what began a turn as that did, what it came to as it ended. Of what was said in its middle
 * no time is known (an item's `at` is an order). */
internal fun saidAt(items: List<ChatItem>, item: ChatItem): Long? {
    val at = items.indexOfLast { it.id == item.id }
    if (at < 0) return null
    return when (item.kind) {
        "user" -> if (item.turn != null) null else items.listIterator(at + 1).asSequence().firstOrNull { it.kind != "user" }?.takeIf { it.kind == "turn" }?.began
        "text" -> items.lastOrNull { it.id == item.turn }?.let(::endedAt)
        else -> null
    }
}

/** When a turn ended. */
internal fun endedAt(turn: ChatItem): Long? = if (turn.json.has("end") && turn.json.has("ms")) turn.began?.plus(turn.json.optLong("ms")) else null

private val ChatItem.began: Long? get() = json.optLong("began").takeIf { it > 1_000_000_000_000 }

/** A moment, as short as it can be said: "14:05", [yesterday]'s "Yesterday 14:05", "20 Dec 14:05", and of another year its date alone. */
internal fun momentSaid(at: Long, now: Long, zone: TimeZone, locale: Locale, yesterday: String): String {
    fun date(pattern: String) = SimpleDateFormat(pattern, locale).apply { timeZone = zone }.format(Date(at))
    fun year(millis: Long) = calendar(millis, zone).get(Calendar.YEAR)
    val time = timeOfDay(at, zone)
    val days = daysSince(at, now, zone)
    return when {
        days <= 0 -> time
        days == 1L -> yesterday.format(time)
        year(at) == year(now) -> date("d MMM") + " " + time
        else -> date("d MMM yyyy")
    }
}

private fun calendar(millis: Long, zone: TimeZone) = Calendar.getInstance(zone, Locale.ROOT).apply { timeInMillis = millis }

/** How many days, by the calendar, lie between [at] and [now]: none on the same one. */
internal fun daysSince(at: Long, now: Long, zone: TimeZone): Long {
    fun day(of: Calendar) = Math.floorDiv(of.timeInMillis + of.get(Calendar.ZONE_OFFSET) + of.get(Calendar.DST_OFFSET), 86_400_000L)
    return day(calendar(now, zone)) - day(calendar(at, zone))
}

/** [at] by the clock of [room]'s computer, in words. A day that ends while it stands there makes yesterday of it. */
@Composable
internal fun saidWhen(room: ChatRoom, at: Long): String {
    val now by produceState(room.clock(), room) { while (true) { delay(60_000 - Math.floorMod(room.clock(), 60_000L)); value = room.clock() } }
    val yesterday = t(R.string.chat_yesterday)
    val locale = LocalConfiguration.current.locales[0]
    return momentSaid(at, now, TimeZone.getDefault(), locale, yesterday)
}

/** What a message quotes, in one quiet row: the sign of a reply, where the first is from, and its first line, cut where the row ends. */
@Composable
internal fun QuotedWords(quotes: List<SaidQuote>, modifier: Modifier = Modifier, end: @Composable () -> Unit = {}) {
    val first = quotes.first()
    val from = quotedFrom(first.from)
    val names = if (quotes.size > 1) t(R.string.remove_and_more, from, quotes.size - 1) else from
    val tint = ink.muted
    Row(modifier, Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        Glyph(G.Reply, tint = ink.quiet, size = 14.dp.grown())
        Text(buildAnnotatedString {
            withStyle(SpanStyle(tint, fontWeight = FontWeight.Medium)) { append(visibleText(names)) }
            first.first.takeIf { it.isNotEmpty() }?.let { append(" · " + visibleText(it.take(400))) }
        }, Modifier.weight(1f, fill = false), color = ink.quiet, style = Type.second, maxLines = 1, overflow = TextOverflow.Ellipsis)
        end()
    }
}

/** Where a quote is from. That it is one's own the agent is told in English. */
@Composable
internal fun quotedFrom(from: String): String = if (from == YOU) t(R.string.said_you) else from

/** The same over a message that was sent, at its right: a press opens all that it quotes, quiet, under that line. */
@Composable
internal fun QuotedLine(quotes: List<SaidQuote>, id: String, open: Boolean, most: Dp, link: (String) -> Unit, back: (SaidQuote) -> Unit, press: () -> Unit) {
    val state = folded(open)
    QuotedWords(quotes, Modifier.heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.corner)).clickable(role = Role.Button, onClick = press)
        .semantics(mergeDescendants = true) { stateDescription = state }.testTag("quoted-$id").padding(horizontal = 10.dp)) {
        Glyph(G.ChevronRight, Modifier.rotate(if (open) 90f else 0f), tint = ink.quiet, size = 14.dp.grown())
    }
    if (open) Column(Modifier.widthIn(max = most).padding(start = 10.dp, end = 10.dp, bottom = 10.dp).testTag("quotes-$id"), Arrangement.spacedBy(10.dp)) {
        val shows = t(R.string.quote_shows)
        quotes.forEachIndexed { at, quote ->
            ChatMarkdownView(remember(quote) {
                if (quote.code != null) listOf(MdBlock.Code(quote.code, quote.text)) else readCached(quote.text, false)
            }, link, Modifier.clip(RoundedCornerShape(Measure.corner)).clickable(onClickLabel = shows, role = Role.Button) { back(quote) }.testTag("quote-$id-$at"), color = ink.muted)
        }
    }
}

/** Letters and digits alone: what was marked has none of the marks its answer is written with, and breaks its lines elsewhere. */
private fun bare(words: String) = words.filter { it.isLetterOrDigit() }

/** Which of [items] has the words of [quote], the last of them; of code, and of a word or two that are in many, nobody can say. */
internal fun whereSaid(quote: SaidQuote, items: List<ChatItem>): ChatItem? {
    if (quote.code != null) return null
    val lines = quote.text.lineSequence().map { bare(it) }.filter { it.isNotEmpty() }.take(8).toList()
    if (lines.sumOf { it.length } < 4) return null
    return items.lastOrNull { item -> (item.kind == "user" || item.kind == "text") && item.text.isNotEmpty() && bare(item.text).let { said -> lines.all { it in said } } }
}

/** The file that a quote of lines names, and the first of these: "src/render.rs:12-30". */
internal fun whereWritten(quote: SaidQuote): Pair<String, Int>? {
    if (quote.code == null || quote.code == "diff") return null
    val at = quote.from.lastIndexOf(':')
    val line = quote.from.substring(at + 1).substringBefore('-').toIntOrNull()
    return if (at < 1 || line == null || quote.from.substring(0, at).isBlank()) null else quote.from.substring(0, at) to line
}

/** How the words of a message are set: as the answers are, for Material spaces letters wider by itself. */
internal val SAID = TextStyle(fontSize = ChatSizes.text, lineHeight = 22.sp, letterSpacing = 0.sp)

/** As much of [words] as folds: of a long message its first rows stand, and Show All. None where all of it does. It is known from the words and the room they have,
 * before they are laid out: a row that comes into view has the height it keeps. */
@Composable
internal fun foldedSaid(words: String, wide: Int): String? {
    // Whatever the letters are, so few of them have fewer rows.
    if (words.length < LONG * 8 && remember(words) { words.count { it == '\n' } } < LONG) return null
    val style = LocalTextStyle.current.merge(SAID)
    val density = LocalDensity.current
    val measurer = rememberTextMeasurer(cacheSize = 0)
    return remember(words, wide, density, style) {
        val first = firstRows(words)
        val long = first.length < words.length || measurer.measure(first, style, constraints = Constraints(maxWidth = wide.coerceAtLeast(1)), maxLines = LONG + 1).lineCount > LONG
        if (long) first else null
    }
}

/** Of a message the beginning in which as many rows are as it takes to be a long one, and never more letters than those can have. */
private fun firstRows(words: String): String {
    var end = 0
    repeat(LONG + 1) {
        val next = words.indexOf('\n', end)
        if (next < 0) return words.take((LONG + 1) * WIDEST)
        end = next + 1
    }
    return words.take(minOf(end - 1, (LONG + 1) * WIDEST))
}

/** A message of more rows than this folds, */
private const val LONG = 12
/** to so many. */
internal const val FOLDED = 8
/** No row has more letters. */
private const val WIDEST = 200

/** What a [part] of Moonship gave the agent, as the one that watches pull requests does: at the left, with whose it is over it, for it is no message of the person's. Of a long
 * one the first rows stand. A press on its line offers what a message does. */
@Composable
internal fun Given(room: ChatRoom, item: ChatItem, part: String, spot: ChatSpot?, link: (String) -> Unit) {
    var menu by remember(item.id) { mutableStateOf(false) }
    val whole = room.opened["said-${item.id}"] == true
    Column(Modifier.fillMaxWidth().padding(top = 8.dp).testTag("given-${item.id}")) {
        Box {
            WorkRow(Modifier, { Glyph(G.GitPullRequest, tint = Brand.blue, size = Work.mark.grown()) }, { menu = true }) {
                Text("Moonship · " + saidSender(part), color = ink.text, style = Work.name)
            }
            SaidMenu(room, item, menu, { menu = false })
        }
        val row = with(LocalDensity.current) { SAID.lineHeight.toDp() }
        FoldedRows(row * 4 + 12.dp, row * 3 + 6.dp, whole, Modifier.padding(start = Work.words), { ShowAll("said-all-${item.id}", whole, Modifier.offset(x = (-10).dp)) { room.opens("said-${item.id}", !whole, "u" + item.id) } }) {
            ChatMarkdownView(readCached(item.text, open = false), link, Modifier.fillMaxWidth(), spot = spot)
        }
    }
}

/** The task whose words these are, where a scheduled one gave them: its id and its name. One that was not sent is the person's to do something about, as any other message. */
internal val ChatItem.scheduled: Pair<String, String>? get() = json.optJSONObject("task")?.takeIf { kind == "user" && state !in setOf("failed", "unsure") }
    ?.let { task -> (task.opt("name") as? String)?.let { task.optString("id") to it } }

/** What a scheduled task gave the agent, in one line with whose it is: a press unfolds the words, and a finger that is held on it has the task. */
@Composable
internal fun ScheduledRow(room: ChatRoom, fleet: Fleet, item: ChatItem, link: (String) -> Unit) {
    val (id, _) = item.scheduled ?: return
    val open = room.opened["said-${item.id}"] == true
    var menu by remember(item.id) { mutableStateOf(false) }
    val context = LocalContext.current
    Column(Modifier.fillMaxWidth().padding(top = 18.dp, bottom = 8.dp)) {
        Box {
            WorkRow(Modifier.testTag("scheduled-${item.id}"), { Glyph(G.Clock3, tint = ink.muted, size = Work.mark.grown()) }, { room.opens("said-${item.id}", !open, "u" + item.id) }, folded(open),
                held = More(t(R.string.more)) { menu = true }) {
                Text(saidSender(sender(item).orEmpty()), Modifier.weight(1f), color = ink.muted, style = Work.name)
                Glyph(G.ChevronRight, Modifier.rotate(if (open) 90f else 0f), tint = ink.quiet, size = 14.dp.grown())
            }
            MenuPopup(menu, { menu = false }) {
                group {
                    if (id.isNotEmpty()) item(t(R.string.task_open), G.Clock3, "scheduled-open") { fleet.open(TaskPage(room.host, id)) }
                    item(t(R.string.copy), G.Copy, "scheduled-copy") { context.copy(item.text) }
                }
            }
        }
        if (open) ChatMarkdownView(readCached(item.text, open = false), link, Modifier.fillMaxWidth().padding(start = Work.words, top = 4.dp).testTag("scheduled-words-${item.id}"), color = ink.muted)
    }
}

/** Something that is higher than [long] stands with its first rows, [first] high, and goes out at their foot, until it is [whole]; under it [more], which opens it. */
@Composable
internal fun FoldedRows(long: Dp, first: Dp, whole: Boolean, modifier: Modifier, more: @Composable () -> Unit, content: @Composable () -> Unit) {
    var folds by remember { mutableStateOf(false) }
    Layout(listOf({
        Layout(content, Modifier.clipToBounds().fades(24.dp, vertical = true, { 1f }, { if (folds) 0f else 1f })) { rows, constraints ->
            val all = rows.first().measure(constraints.copy(minHeight = 0, maxHeight = Constraints.Infinity))
            folds = all.height > long.roundToPx() && !whole
            layout(all.width, if (folds) first.roundToPx() else all.height, mapOf(ALL_ROWS to all.height)) { all.placeRelative(0, 0) }
        }
    }, more), modifier) { (rows, under), constraints ->
        val own = Constraints(maxWidth = constraints.maxWidth)
        val shown = rows.first().measure(own)
        val button = if (shown[ALL_ROWS] > long.roundToPx()) under.first().measure(own) else null
        layout(constraints.maxWidth, shown.height + (button?.height ?: 0)) {
            shown.placeRelative(0, 0)
            button?.placeRelative(0, shown.height)
        }
    }
}

/** How high something is that stands folded. */
private val ALL_ROWS = HorizontalAlignmentLine { one, other -> maxOf(one, other) }

/** Under words that fold: all of them, or as many as before. */
@Composable
internal fun ShowAll(tag: String, whole: Boolean, modifier: Modifier = Modifier, press: () -> Unit) {
    val words = t(if (whole) R.string.queue_less else R.string.home_show_all)
    Box(modifier.heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.corner)).clickable(role = Role.Button, onClick = press).testTag(tag)
        .padding(horizontal = 10.dp), Alignment.Center) {
        Text(words, color = ink.muted, style = Type.second.copy(fontWeight = FontWeight.Medium))
    }
}
