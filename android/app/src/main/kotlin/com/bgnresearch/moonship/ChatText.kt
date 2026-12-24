package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The sizes of a chat on a phone (CONTRACT §5): text 16/24, code 13/19. */
internal object ChatSizes {
    val text = 16.sp
    val line = 24.sp
    val code = 13.sp
    val codeLine = 19.sp
}

/** Spans as one string to draw: code on a quiet ground, links pressable. */
@Composable
internal fun spans(spans: List<MdSpan>, link: (String) -> Unit): AnnotatedString {
    val palette = ink
    val open by rememberUpdatedState(link)
    return remember(spans, palette) {
        val built = buildAnnotatedString {
            for (span in spans) {
                val style = SpanStyle(
                    fontWeight = if (span.bold) FontWeight.SemiBold else null,
                    fontStyle = if (span.italic) FontStyle.Italic else null,
                    textDecoration = if (span.strike) TextDecoration.LineThrough else null,
                    fontFamily = if (span.code) FontFamily.Monospace else null,
                    fontSize = if (span.code) 14.sp else androidx.compose.ui.unit.TextUnit.Unspecified,
                )
                val start = length
                val target = span.link
                if (!target.isNullOrEmpty()) {
                    val linked = TextLinkStyles(style = style.merge(SpanStyle(color = palette.tint)))
                    withLink(LinkAnnotation.Clickable(target, linked) { open(target) }) { append(span.text) }
                } else if (target != null) {
                    // A link still being written: drawn as a link, nothing to press yet.
                    withStyle(style.merge(SpanStyle(color = palette.tint))) { append(span.text) }
                } else withStyle(style) { append(span.text) }
                if (span.code) addStringAnnotation(CODE, "", start, length)
            }
        }
        // Room beside code: the spaces next to it grow a little, so its tile does not touch the words (copied text stays).
        AnnotatedString.Builder(built).apply {
            for (code in built.getStringAnnotations(CODE, 0, built.length)) {
                if (code.start > 0 && built[code.start - 1] == ' ') addStyle(CODE_ROOM, code.start - 1, code.start)
                if (code.end < built.length && built[code.end] == ' ') addStyle(CODE_ROOM, code.end, code.end + 1)
            }
        }.toAnnotatedString()
    }
}

private const val CODE = "code"
private val CODE_ROOM = SpanStyle(letterSpacing = androidx.compose.ui.unit.TextUnit(0.35f, androidx.compose.ui.unit.TextUnitType.Em))

/** Text whose code lies on rounded tiles with room beside it, as on the desktop, in a sentence and in a table. */
@Composable
internal fun MdText(
    text: AnnotatedString, modifier: Modifier = Modifier, style: TextStyle, color: Color = ink.text, textAlign: TextAlign? = null,
) {
    val codes = remember(text) { text.getStringAnnotations(CODE, 0, text.length) }
    if (codes.isEmpty()) return Text(text, modifier, color = color, style = style, textAlign = textAlign)
    var laid by remember { androidx.compose.runtime.mutableStateOf<TextLayoutResult?>(null) }
    val tile = ink.text.copy(alpha = if (ink.dark) .12f else .07f)
    Text(text, modifier.drawBehind {
        val layout = laid ?: return@drawBehind
        val pad = 3.dp.toPx()
        for (code in codes) {
            if (code.end <= code.start || code.end > layout.layoutInput.text.length) continue
            for (line in layout.getLineForOffset(code.start)..layout.getLineForOffset(code.end - 1)) {
                val from = maxOf(code.start, layout.getLineStart(line))
                val to = minOf(code.end, layout.getLineEnd(line, visibleEnd = true))
                if (to <= from) continue
                val a = layout.getHorizontalPosition(from, true)
                val b = layout.getHorizontalPosition(to, true)
                val top = layout.getLineTop(line)
                val inset = (layout.getLineBottom(line) - top) * .13f
                drawRoundRect(tile, Offset(minOf(a, b) - pad, top + inset),
                    Size(kotlin.math.abs(b - a) + pad * 2, layout.getLineBottom(line) - top - inset * 2),
                    CornerRadius(5.dp.toPx()))
            }
        }
    }, color = color, style = style, textAlign = textAlign, onTextLayout = { laid = it })
}

/** A fence's language as the desktop names it; one it does not know stays as written. */
internal fun languageName(lang: String): String = when (lang.lowercase()) {
    "" -> ""
    "rs", "rust" -> "Rust"
    "sh", "bash", "shell", "zsh", "console" -> "Shell"
    "py", "python" -> "Python"
    "js", "javascript" -> "JavaScript"
    "ts", "typescript" -> "TypeScript"
    "tsx" -> "TSX"
    "swift" -> "Swift"
    "kt", "kotlin" -> "Kotlin"
    "go" -> "Go"
    "json" -> "JSON"
    "yaml", "yml" -> "YAML"
    "toml" -> "TOML"
    "md", "markdown" -> "Markdown"
    "diff", "patch" -> "Diff"
    "html" -> "HTML"
    "css" -> "CSS"
    "sql" -> "SQL"
    else -> lang
}

/** A chat's Markdown, block by block (the shared rules in [ChatMarkdown]); of a plan, with their [places] in its text. */
@Composable
internal fun ChatMarkdownView(
    blocks: List<MdBlock>,
    link: (String) -> Unit,
    modifier: Modifier = Modifier,
    color: Color = ink.text,
    places: List<MdPlace> = emptyList(),
) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        blocks.forEachIndexed { at, block ->
            val place = places.getOrNull(at)
            // One that holds others leaves it to them.
            if (place == null || block is MdBlock.Quote || block is MdBlock.Listing) Block(block, link, color, place)
            else PlanBlock(place.lines) { Block(block, link, color) }
        }
    }
}

@Composable
private fun Block(block: MdBlock, link: (String) -> Unit, color: Color, place: MdPlace? = null) {
    when (block) {
        is MdBlock.Paragraph -> MdText(spans(block.spans, link), style = TextStyle(fontSize = ChatSizes.text, lineHeight = ChatSizes.line), color = color)
        is MdBlock.Heading -> MdText(
            spans(block.spans, link), Modifier.padding(top = 4.dp).semantics { heading() }, color = color,
            style = TextStyle(fontSize = when (block.level) { 1 -> 21.sp; 2 -> 19.sp; else -> 17.sp }, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold),
        )
        is MdBlock.Code -> CodeBlock(block)
        is MdBlock.Quote -> {
            // Its bar is drawn once its words stand: a table among them cannot say beforehand how high it will be.
            val bar = ink.text.copy(alpha = .16f)
            ChatMarkdownView(block.blocks, link, Modifier.drawBehind {
                val wide = 3.dp.toPx()
                drawRoundRect(bar, Offset(if (layoutDirection == LayoutDirection.Ltr) 0f else size.width - wide, 0f), Size(wide, size.height), CornerRadius(2.dp.toPx()))
            }.padding(start = 15.dp), ink.muted, place?.blocks.orEmpty())
        }
        is MdBlock.Listing -> Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            val style = TextStyle(fontSize = ChatSizes.text, lineHeight = ChatSizes.line)
            // As wide as the last number, so that the words of all stand in line.
            val last = if (block.ordered) rememberTextMeasurer().measure("${block.start + block.items.size - 1}.", style).size.width else 0
            val wide = maxOf(16.dp, with(LocalDensity.current) { last.toDp() }) + 6.dp
            block.items.forEachIndexed { index, item ->
                Row {
                    val mark = when {
                        item.check != null -> if (item.check) "☑" else "☐"
                        block.ordered -> "${block.start + index}."
                        else -> "•"
                    }
                    Text(mark, Modifier.widthIn(min = wide).padding(end = 6.dp), color = if (item.check == true) ink.good else ink.muted,
                        style = style, textAlign = TextAlign.End)
                    ChatMarkdownView(item.blocks, link, Modifier.weight(1f), color, place?.items?.getOrNull(index)?.blocks.orEmpty())
                }
            }
        }
        MdBlock.Rule -> HorizontalDivider(Modifier.padding(vertical = 6.dp), color = ink.hairline)
        is MdBlock.Table -> ChatTable(block, link)
    }
}

@Composable
private fun CodeBlock(block: MdBlock.Code) {
    // On a phone the block moves sideways like a table and never wraps.
    val codeScroll = rememberScrollState()
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(ink.text.copy(alpha = .06f))) {
        Row(Modifier.fillMaxWidth().padding(start = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(languageName(block.lang).ifEmpty { " " }, Modifier.weight(1f), color = ink.muted, fontSize = 12.5.sp)
            ChatCopyButton(block.text, label = t(R.string.agent_copy_code))
        }
        Text(
            block.text,
            Modifier.fillMaxWidth().fadingEdges(codeScroll).horizontalScroll(codeScroll).padding(start = 14.dp, end = 14.dp, bottom = 13.dp),
            fontFamily = FontFamily.Monospace, fontSize = ChatSizes.code, lineHeight = ChatSizes.codeLine, softWrap = false, color = ink.text,
        )
    }
}

/** Between the columns of a table. */
private val TABLE_GAP = 20.dp
/** The longest word a column must hold whole: a path counts as one word, up to this much (CONTRACT §5, a phone). */
private val TABLE_WORD = 180.dp

/** No column narrower than its longest word; what is left over goes to the columns by the length of their text.
 * A table that then needs more than the column has moves sideways alone, its edge fading where more follows. */
@Composable
private fun ChatTable(table: MdBlock.Table, link: (String) -> Unit) {
    val columns = table.head.size
    val all = listOf(table.head) + table.rows
    val texts = all.map { cells -> List(columns) { c -> spans(cells.getOrNull(c).orEmpty(), link) } }
    val measurer = androidx.compose.ui.text.rememberTextMeasurer(cacheSize = 0)
    val density = androidx.compose.ui.platform.LocalDensity.current
    val plain = TextStyle(fontSize = 15.sp, lineHeight = 21.sp)
    val bold = plain.copy(fontWeight = FontWeight.SemiBold)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val room = constraints.maxWidth
        val widths = remember(texts, room, density) {
            with(density) { tableWidths(texts, room, TABLE_GAP.roundToPx(), TABLE_WORD.roundToPx()) { text, head, whole ->
                measurer.measure(text, if (head) bold else plain, softWrap = !whole, maxLines = if (whole) 1 else Int.MAX_VALUE,
                    constraints = androidx.compose.ui.unit.Constraints()).size.width
            }.map { it.toDp() } }
        }
        val total = widths.fold(0.dp) { sum, w -> sum + w } + TABLE_GAP * (columns - 1)
        val scroll = rememberScrollState()
        Box(Modifier.fadingEdges(scroll).horizontalScroll(scroll)) {
            Column(Modifier.width(total)) {
                texts.forEachIndexed { index, cells ->
                    Row(Modifier.padding(vertical = 2.dp), horizontalArrangement = Arrangement.spacedBy(TABLE_GAP)) {
                        for (c in 0 until columns) MdText(
                            cells[c], Modifier.width(widths[c]).padding(vertical = 8.dp),
                            style = if (index == 0) bold else plain, color = ink.text,
                            textAlign = when (table.align.getOrNull(c)) { "right" -> TextAlign.End; "center" -> TextAlign.Center; else -> TextAlign.Start },
                        )
                    }
                    if (index < all.lastIndex) HorizontalDivider(Modifier.width(total), color = ink.hairline)
                }
            }
        }
    }
}

/** Column widths in pixels for [room]: each at least its longest word (at most [word]), at most its longest line,
 * the rest shared by the length of the columns' text. [measure] gives a text's width, whole on one line or not. */
internal fun tableWidths(
    rows: List<List<AnnotatedString>>, room: Int, gap: Int, word: Int,
    measure: (AnnotatedString, head: Boolean, whole: Boolean) -> Int,
): List<Int> {
    val columns = rows.firstOrNull()?.size ?: return emptyList()
    val least = IntArray(columns)
    val most = IntArray(columns)
    val weight = DoubleArray(columns)
    rows.forEachIndexed { r, cells ->
        for (c in 0 until columns) {
            val text = cells[c]
            if (text.isEmpty()) continue
            val head = r == 0
            most[c] = maxOf(most[c], measure(text, head, true) + 1)
            weight[c] += text.length.toDouble()
            var longest = 0
            Regex("\\S+").findAll(text.text).forEach { m ->
                longest = maxOf(longest, measure(text.subSequence(m.range.first, m.range.last + 1), head, true) + 1)
            }
            least[c] = maxOf(least[c], minOf(longest, word))
        }
    }
    val widths = IntArray(columns) { maxOf(least[it], 1) }
    var left = room - gap * (columns - 1) - widths.sum()
    // What is left over goes by the length of the text, to the columns whose lines are still broken.
    while (left > 0) {
        val open = (0 until columns).filter { widths[it] < most[it] }
        if (open.isEmpty()) break
        val sum = open.sumOf { maxOf(weight[it], 1.0) }
        var given = 0
        for (c in open) {
            val share = maxOf(1, (left * maxOf(weight[c], 1.0) / sum).toInt())
            val add = minOf(share, most[c] - widths[c], left - given)
            widths[c] += add
            given += add
            if (given >= left) break
        }
        if (given == 0) break
        left -= given
    }
    return widths.toList()
}

/** The edges of something that moves sideways fade where more of it follows. */
internal fun Modifier.fadingEdges(scroll: androidx.compose.foundation.ScrollState, edge: androidx.compose.ui.unit.Dp = 28.dp): Modifier = this
    .graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }
    .drawWithContent {
        drawContent()
        val e = edge.toPx().coerceAtMost(size.width / 3)
        if (scroll.canScrollBackward) drawRect(
            androidx.compose.ui.graphics.Brush.horizontalGradient(listOf(Color.Transparent, Color.Black), startX = 0f, endX = e),
            size = Size(e, size.height), blendMode = androidx.compose.ui.graphics.BlendMode.DstIn)
        if (scroll.canScrollForward) drawRect(
            androidx.compose.ui.graphics.Brush.horizontalGradient(listOf(Color.Black, Color.Transparent), startX = size.width - e, endX = size.width),
            topLeft = Offset(size.width - e, 0f),
            size = Size(e, size.height), blendMode = androidx.compose.ui.graphics.BlendMode.DstIn)
    }
