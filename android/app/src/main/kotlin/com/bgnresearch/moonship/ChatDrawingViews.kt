package com.bgnresearch.moonship

import android.graphics.Bitmap
import androidx.annotation.StringRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.ImageBitmapConfig
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.Type
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.util.UUID
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.roundToInt

/** What has the diagrams and the formulas in a chat's words drawn. Where there is none they stand as they were written. */
internal class ChatDraws(
    val drawings: ChatDrawings,
    /** Keeps what is read in its place as they take theirs. */
    val hold: ListHold?,
    /** Shows a diagram large. */
    val look: (ChatDrawing) -> Unit,
)

internal val LocalDraws = staticCompositionLocalOf<ChatDraws?> { null }

/** Where something of an answer is drawn: what it is, and its text. */
internal data class DrawnPlace(val what: ChatDrawing.What, val text: String)

/** All that is drawn in an answer. */
internal data class AnswerDrawings(
    val draws: ChatDraws,
    private val ones: Map<DrawnPlace, ChatDrawing>,
    /** How wide the words are there, in pixels. */
    val wide: Int,
    /** How much smaller all of it is than its words ask for. */
    val share: Float,
) {
    fun one(what: ChatDrawing.What, text: String) = ones[DrawnPlace(what, text)]
}

internal val LocalAnswer = compositionLocalOf<AnswerDrawings?> { null }

/** The words of something in an answer that stand further in than its own. */
@Composable
internal fun Inwards(by: Int, content: @Composable () -> Unit) {
    val answer = LocalAnswer.current
    if (answer == null) content() else CompositionLocalProvider(LocalAnswer provides answer.copy(wide = max(1, answer.wide - by)), content)
}

/** The widest a formula in a table is, in dp. */
private const val WIDEST = 420f

/** An answer that has something to be drawn at these [places] of its [words]. */
@Composable
internal fun DrawnAnswer(draws: ChatDraws, places: List<DrawnPlace>, modifier: Modifier, words: @Composable () -> Unit) {
    val ones = remember(draws, places) { places.distinct().associateWith { draws.drawings.one(it.what, it.text) } }
    val colors = drawingColors()
    val drawn = ones.mapValues { it.value.drawn }
    // Each change of what is drawn comes by here: what was let go of is drawn again while it is in sight, and all of it in other colours.
    SideEffect { for (one in ones.values) draws.drawings.ask(one, colors) }
    BoxWithConstraints(modifier) {
        val density = LocalDensity.current
        val wide = constraints.maxWidth
        val share = remember(places, drawn, wide, density) {
            with(density) { drawingShare(places.mapNotNull { place -> drawn[place]?.let { place.what to it } }, wide / this.density, ChatSizes.text.toDp().value,
                ChatSizes.heading(1).toDp().value, this.density) }
        }
        CompositionLocalProvider(LocalAnswer provides AnswerDrawings(draws, ones, wide, share), words)
    }
}

/** How much smaller the [places] of an answer are drawn than its words ask for: each of them counts, with the most room it may take there. The [column], its
 * [text] and its largest [heading] are in dp, of so many pixels ([density]). */
internal fun drawingShare(places: List<Pair<ChatDrawing.What, Drawing>>, column: Float, text: Float, heading: Float, density: Float): Float {
    var room = 0f
    for ((what, one) in places) room += when (what) {
        ChatDrawing.What.Diagram -> one.fit(text, column).let { one.wide * it * one.high * it }
        ChatDrawing.What.Block -> one.fit(text).let { one.wide * it * one.high * it }
        // As in the largest heading; and its line is as high as it is, however narrow that is.
        ChatDrawing.What.Line -> one.fit(heading, max(column, WIDEST)).let { max(one.wide, one.high) * it * one.high * it }
    }
    return Drawing.share(room * density * density)
}

/** The colours of what is drawn in a chat: on the card that a block of code has. */
@Composable
internal fun drawingColors(): ChatDrawing.Colors {
    val palette = ink
    val ground = chatGround()
    return remember(palette, ground) {
        ChatDrawing.Colors(palette.dark, palette.text.copy(alpha = CARD).compositeOver(ground).rgb, palette.text.rgb, Brand.blue(palette.dark).rgb)
    }
}

private val Color.rgb get() = toArgb() and 0xffffff

// Formulas among words.

/** The formulas of a text that are drawn, each with the room it has among its words. */
internal class TextFormulas(private val places: Map<String, Place>) {
    class Place(
        /** None while what is in it was let go of: its room stays until it is drawn again. */
        val picture: ImageBitmap?, val wide: Int, val high: Int,
        /** How much of it stands over the line of the words. */
        val over: Float, val room: Placeholder,
    )

    /** What each of them says. */
    val names get() = places.keys
    val inline: Map<String, InlineTextContent> = places.mapValues { InlineTextContent(it.value.room) {} }

    /** The room of each in a [text]. */
    fun rooms(text: AnnotatedString): List<AnnotatedString.Range<Placeholder>> =
        text.formulas.mapNotNull { one -> places[one.item]?.let { AnnotatedString.Range(it.room, one.start, one.end) } }

    /** Paints them where a text has room for them, on the lines of its words and in their [color]. */
    fun paint(scope: DrawScope, laid: TextLayoutResult, color: Color) = laid.layoutInput.text.formulas.forEachIndexed { at, one ->
        val place = places[one.item] ?: return@forEachIndexed
        val room = laid.placeholderRects.getOrNull(at) ?: return@forEachIndexed
        val picture = place.picture ?: return@forEachIndexed
        val line = laid.getLineBaseline(laid.getLineForOffset(one.start))
        scope.picture(picture, IntOffset(room.left.roundToInt(), (line - place.over).roundToInt()), IntSize(place.wide, place.high), color)
    }
}

/** Marks a formula of a text that is drawn there; its item is what it says. */
internal const val FORMULA = "formula"
private val AnnotatedString.formulas get() = getStringAnnotations(FORMULA, 0, length)

/** What a text says where its formulas are drawn: each without the signs it is written between. */
internal fun AnnotatedString.saidFormulas(): String = buildString {
    var at = 0
    for (one in formulas) {
        append(this@saidFormulas, at, one.start).append(one.item)
        at = one.end
    }
    append(this@saidFormulas, at, this@saidFormulas.length)
}

/** The formulas in [spans] that are drawn, as large as words of this [style] and none wider than [room], in pixels; none where nothing is. */
@Composable
internal fun textFormulas(spans: List<MdSpan>, style: TextStyle, room: Int): TextFormulas? {
    val answer = LocalAnswer.current ?: return null
    val names = remember(spans) { spans.mapNotNullTo(LinkedHashSet()) { it.formula } }
    val drawn = names.mapNotNull { name -> answer.one(ChatDrawing.What.Line, name)?.let { one -> one.drawn?.let { one to it } } }
    if (drawn.isEmpty()) return null
    val density = LocalDensity.current
    val measurer = rememberTextMeasurer(1)
    return remember(answer, drawn, style, room, density) {
        val letter = measurer.measure("x", style.copy(lineHeight = TextUnit.Unspecified))
        val ascent = letter.firstBaseline
        // How much further a line reaches over the words than under them.
        val more = ascent - (letter.size.height - ascent)
        val (size, points) = with(density) { style.fontSize.toPx() to style.fontSize.toDp().value }
        // Not a pixel more than it says, as the text rounds up.
        fun ems(pixels: Float) = ((pixels - .01f) / size).em
        TextFormulas(drawn.mapNotNull { (one, drawing) ->
            val by = drawing.fit(points, room / density.density) * answer.share * density.density
            val wide = ceil(drawing.wide * by).toInt().coerceAtLeast(1)
            val high = ceil(drawing.high * by).toInt().coerceAtLeast(1)
            val over = drawing.base * high / drawing.high
            // The text makes room about the middle of a line, as much over it as under: what the formula needs on either side of it, twice.
            val both = 2 * ceil(max(over - more / 2, high - over + more / 2)) + 2
            val (across, down) = Drawing.pixels(wide, high)
            val picture = answer.draws.drawings.picture(one, across, down)
            // One there is no memory for stands as it was written.
            if (picture == null && drawing.weight > 0) null
            else one.text to TextFormulas.Place(picture, wide, high, over, Placeholder(ems(wide.toFloat()), ems(both), PlaceholderVerticalAlign.TextCenter))
        }.toMap())
    }
}

/** The widest a formula in a table is, in pixels. */
@Composable
internal fun widestFormula(): Int = with(LocalDensity.current) { WIDEST.dp.roundToPx() }

/** Paints a [picture] at a place: one that has no colours of its own in the [color] of the words. */
private fun DrawScope.picture(picture: ImageBitmap, at: IntOffset, size: IntSize, color: Color) =
    drawImage(picture, dstOffset = at, dstSize = size, colorFilter = if (picture.config == ImageBitmapConfig.Alpha8) ColorFilter.tint(color) else null,
        filterQuality = FilterQuality.Medium)

// By themselves.

/** What of a block is drawn, place by place. */
internal val MdBlock.places: List<DrawnPlace>
    get() = when (this) {
        is MdBlock.Paragraph -> spans.places
        is MdBlock.Heading -> spans.places
        is MdBlock.Table -> (head + rows.flatten()).flatMap { it.places }
        is MdBlock.Formula -> listOf(DrawnPlace(ChatDrawing.What.Block, text))
        // Drawn once its fence is closed.
        is MdBlock.Code -> if (open) emptyList() else when (lang.lowercase()) {
            "mermaid" -> listOf(DrawnPlace(ChatDrawing.What.Diagram, text))
            "math" -> listOf(DrawnPlace(ChatDrawing.What.Block, text))
            else -> emptyList()
        }
        is MdBlock.Folded -> title.places + blocks.flatMap { it.places }
        is MdBlock.Quote, is MdBlock.Callout, is MdBlock.Listing, is MdBlock.Notes -> inside.flatMap { (_, block) -> block.places }
        MdBlock.Rule, is MdBlock.Page, is MdBlock.Pictures -> emptyList()
    }

private val List<MdSpan>.places get() = mapNotNull { span -> span.formula?.let { DrawnPlace(ChatDrawing.What.Line, it) } }

/** A block of code that stands for something drawn, or as its text: a diagram, a formula. */
@Composable
internal fun DrawnCode(block: MdBlock.Code, spot: ChatSpot?, link: (String) -> Unit) {
    val answer = LocalAnswer.current
    val place = block.places.firstOrNull()
    val one = place?.let { answer?.one(it.what, it.text) }
    when {
        answer == null || one == null -> CodeBlock(block, spot, link)
        one.what == ChatDrawing.What.Diagram -> ChatDiagram(answer, one, spot)
        else -> ChatFormula(answer, one, spot) { CodeBlock(MdBlock.Code("math", block.text), spot, link, one, answer.draws.drawings) }
    }
}

/** A formula on lines of its own, or its text. */
@Composable
internal fun DrawnFormula(block: MdBlock.Formula, spot: ChatSpot?, words: @Composable () -> Unit) {
    val answer = LocalAnswer.current
    val one = answer?.one(ChatDrawing.What.Block, block.text)
    if (one == null) return words()
    ChatFormula(answer, one, spot) {
        words()
        one.why?.let { WhyNotDrawn(it, one, answer.draws.drawings, Modifier.padding(top = 4.dp)) }
    }
}

/** A diagram in the colours of its chat, on the card that a block of code has: at most as wide, and large with a press on it. Its text stands there until it is
 * drawn, where it cannot be, and with Show Text. */
@Composable
private fun ChatDiagram(answer: AnswerDrawings, one: ChatDrawing, spot: ChatSpot?) = Box(Modifier.heldBy(answer.draws.hold)) {
    val drawn = one.drawn
    if (drawn == null || one.asText) return@Box CodeBlock(MdBlock.Code("mermaid", one.text), spot, {}, one, answer.draws.drawings)
    val name = drawingName(drawn.kind)
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(ink.text.copy(alpha = CARD)).markable(spot, null)) {
        DiagramHead(name, one) { answer.draws.look(one) }
        val density = LocalDensity.current
        val (wide, high) = with(density) {
            // It is as wide as the card at most: that is what a share is of.
            val room = max(1, answer.wide - 28.dp.roundToPx())
            val by = drawn.fit(ChatSizes.text.toDp().value, room / this.density) * answer.share * this.density
            ceil(drawn.wide * by).toInt().coerceIn(1, room) to ceil(drawn.high * by).toInt().coerceAtLeast(1)
        }
        val (across, down) = Drawing.pixels(wide, high)
        // The one it has stays until the next is painted.
        var picture by remember(one) { mutableStateOf(answer.draws.drawings.kept(one, across, down)) }
        LaunchedEffect(drawn, across, down) { answer.draws.drawings.painted(one, across, down)?.let { picture = it } }
        val label = "$name, ${one.text}"
        val words = ink.text
        Box(Modifier.fillMaxWidth().clickable(role = Role.Button, onClickLabel = t(R.string.drawing_large)) { answer.draws.look(one) }
            .semantics { contentDescription = label }.testTag("chat-diagram").padding(start = 14.dp, top = 2.dp, end = 14.dp, bottom = 14.dp),
            contentAlignment = Alignment.Center) {
            Canvas(with(density) { Modifier.size(wide.toDp(), high.toDp()) }) { picture?.let { picture(it, IntOffset.Zero, IntSize(wide, high), words) } }
        }
    }
}

@Composable
private fun DiagramHead(name: String, one: ChatDrawing, look: () -> Unit) {
    // What it is, its picture says as well.
    CardHead({ CardTitle(name, Modifier.semantics { hideFromAccessibility() }) }) {
        AnswerButton(G.FileText, t(R.string.drawing_text), t(R.string.drawing_text), Modifier.testTag("chat-diagram-text")) { one.asText = true }
        AnswerButton(G.Expand, t(R.string.drawing_large), t(R.string.drawing_large), Modifier.testTag("chat-diagram-large"), press = look)
        ChatCopyButton(one.text, Modifier.testTag("chat-diagram-copy"))
    }
}

/** What a card in an answer has, in the words of its head. */
@Composable
internal fun CardTitle(name: String, modifier: Modifier = Modifier) = Text(name, modifier, color = ink.muted, fontSize = 12.5.sp, lineHeight = 16.sp)

/** What a card in an answer has, and what can be done with it: in words where all of them have room beside its [title], else by their signs. */
@Composable
internal fun CardHead(title: @Composable () -> Unit, modifier: Modifier = Modifier, buttons: @Composable () -> Unit) =
    Layout(listOf(title, buttons), modifier.fillMaxWidth().padding(start = 14.dp)) { (names, buttons), constraints ->
        val wide = constraints.maxWidth
        val title = names.first()
        val worded = title.maxIntrinsicWidth(Constraints.Infinity) + buttons.sumOf { it.maxIntrinsicWidth(Constraints.Infinity) } <= wide
        val all = buttons.map { it.measure(if (worded) Constraints() else Constraints(maxWidth = Measure.target.roundToPx())) }
        var x = wide - all.sumOf { it.width }
        val own = title.measure(Constraints(maxWidth = x.coerceAtLeast(0)))
        // A finger has more of each button than this.
        val high = max(40.dp.roundToPx(), own.height)
        layout(wide, high) {
            own.placeRelative(0, (high - own.height) / 2)
            for (button in all) {
                button.placeRelative(x, (high - button.height) / 2)
                x += button.width
            }
        }
    }

/** A formula in the middle of its lines, or the [words] it is written in. One wider than the chat moves sideways, as code does. */
@Composable
private fun ChatFormula(answer: AnswerDrawings, one: ChatDrawing, spot: ChatSpot?, words: @Composable () -> Unit) = Column(Modifier.heldBy(answer.draws.hold)) {
    val drawn = one.drawn ?: return@Column words()
    val density = LocalDensity.current
    val by = with(density) { drawn.fit(ChatSizes.text.toDp().value) * answer.share * this.density }
    val wide = ceil(drawn.wide * by).toInt().coerceAtLeast(1)
    val high = ceil(drawn.high * by).toInt().coerceAtLeast(1)
    val picture = remember(answer.draws, one, drawn, wide, high) {
        val (across, down) = Drawing.pixels(wide, high)
        answer.draws.drawings.picture(one, across, down)
    }
    if (picture == null && drawn.weight > 0) return@Column words()
    val copy = with(density) { FORMULA_COPY.roundToPx() }
    val scroll = rememberScrollState()
    val tint = ink.text
    Box(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        // In the middle of all of it where its button has room beside it there, else of what that leaves.
        Box(Modifier.fillMaxWidth().padding(end = if (wide + 2 * copy <= answer.wide) 0.dp else FORMULA_COPY)
            .markable(spot, null).then(if (wide + copy <= answer.wide) Modifier else Modifier.fadingEdges(scroll).horizontalScroll(scroll))
            .semantics { contentDescription = one.text; role = Role.Image }.testTag("chat-formula"), contentAlignment = Alignment.Center) {
            Canvas(with(density) { Modifier.size(wide.toDp(), high.toDp()) }) { picture?.let { picture(it, IntOffset.Zero, IntSize(wide, high), tint) } }
        }
        // Its sign ends with the lines of the words; it makes this one no higher.
        Box(Modifier.matchParentSize().wrapContentSize(Alignment.CenterEnd, unbounded = true).offset(x = 11.5.dp)) {
            ChatCopyButton(one.text, tint = ink.quiet)
        }
    }
}

private val FORMULA_COPY = 36.dp

/** Why something is not drawn, and Try Again where that may help. */
@Composable
internal fun WhyNotDrawn(why: NotDrawn, one: ChatDrawing, drawings: ChatDrawings, modifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(why.words(), Modifier.weight(1f, fill = false).testTag("chat-not-drawn"), color = ink.muted, style = Type.second)
        if (why == NotDrawn.Failed || why == NotDrawn.Slow) WordButton(t(R.string.chat_try_again), "chat-draw-again", Modifier.padding(start = 14.dp)) { drawings.tryAgain(one) }
    }
}

@Composable
private fun NotDrawn.words(): String = when (this) {
    is NotDrawn.Line -> when {
        at == null -> t(R.string.drawing_not_diagram)
        said.isEmpty() -> t(R.string.drawing_not_line, at)
        else -> t(R.string.drawing_not_said, at, said(said))
    }
    NotDrawn.Kind -> t(R.string.drawing_not_kind)
    NotDrawn.Large -> t(R.string.drawing_not_size)
    NotDrawn.Formula -> t(R.string.drawing_not_formula)
    NotDrawn.Slow -> t(R.string.drawing_not_time)
    NotDrawn.Failed -> t(R.string.drawing_not)
}

/** What a diagram is. */
@Composable
internal fun drawingName(kind: String?): String = t(drawingKind(kind))

@StringRes
internal fun drawingKind(kind: String?): Int = when (kind) {
    "flowchart" -> R.string.drawing_flowchart
    "sequence" -> R.string.drawing_sequence
    "class" -> R.string.drawing_class
    "state" -> R.string.drawing_state
    "er" -> R.string.drawing_entity
    "gantt" -> R.string.drawing_gantt
    "pie" -> R.string.drawing_pie
    "gitGraph" -> R.string.drawing_git
    "mindmap" -> R.string.drawing_mindmap
    "timeline" -> R.string.drawing_timeline
    "journey" -> R.string.drawing_journey
    "quadrantChart" -> R.string.drawing_quadrant
    "xychart" -> R.string.drawing_xy
    "requirement" -> R.string.drawing_requirement
    "c4" -> R.string.drawing_c4
    "sankey" -> R.string.drawing_sankey
    "block" -> R.string.drawing_block
    "packet" -> R.string.drawing_packet
    "kanban" -> R.string.drawing_kanban
    "architecture" -> R.string.drawing_architecture
    "radar" -> R.string.drawing_radar
    "treemap" -> R.string.drawing_treemap
    else -> R.string.drawing_diagram
}

/** How much of the words' colour the card of what is drawn, or of code, has. */
internal const val CARD = .06f

/** A diagram large, over the app, on a card in the colours it has in its chat: closer with two fingers or two taps, down to close, Copy and Share. */
@Composable
internal fun ChatDrawingLook(one: ChatDrawing, close: () -> Unit) {
    val context = LocalContext.current
    val name = drawingName(one.drawn?.kind)
    val drawn = one.drawn
    var picture by remember { mutableStateOf<ImageBitmap?>(null) }
    /** The same to be shared, in a place of its own that goes with this. */
    var file by remember { mutableStateOf<File?>(null) }
    val folder = remember { File(ChatShelf.root(context), UUID.randomUUID().toString()) }
    LaunchedEffect(drawn) {
        val ground = one.colors?.paper
        if (drawn == null || drawn.weight == 0 || ground == null) return@LaunchedEffect
        val made = withContext(Dispatchers.Default) { DrawingPainter.large(drawn, ground) } ?: return@LaunchedEffect
        picture = made.asImageBitmap()
        file = withContext(Dispatchers.IO) {
            folder.mkdirs()
            try {
                File(folder, "$name.png").apply { outputStream().use { made.compress(Bitmap.CompressFormat.PNG, 100, it) } }
            } catch (_: IOException) { null }
        }
    }
    DisposableEffect(folder) { onDispose { folder.deleteRecursively() } }
    var bars by remember { mutableStateOf(true) }
    var closer by remember { mutableStateOf(false) }
    LookFrame(closer, close, bar = { if (bars) LookBar(name, null, file, close) }) {
        LookZoom(picture, "$name, ${one.text}", "look-diagram", file, closer = { closer = it }, tapped = { bars = !bars })
    }
}
