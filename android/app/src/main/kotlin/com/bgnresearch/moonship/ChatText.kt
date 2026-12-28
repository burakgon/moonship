package com.bgnresearch.moonship

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.BaselineShift
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextIndent
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.bgnresearch.moonship.kit.Brand
import kotlin.math.ceil

/** The sizes of a chat on a phone (CONTRACT §5): text 16/24, code 13/19. */
internal object ChatSizes {
    val text = 16.sp
    val line = 24.sp
    val code = 13.sp
    val codeLine = 19.sp
    /** The words of an answer as a person set them on this phone: the size alone is that of what is round them. */
    @Composable
    fun words(size: TextUnit = text, high: TextUnit = line, weight: FontWeight? = null): TextStyle = prefs.chatReading.let { TextStyle(fontSize = size, lineHeight = high * it.lines.of, fontWeight = weight, fontFamily = it.face) }
    fun heading(level: Int) = when (level) { 1 -> 21.sp; 2 -> 19.sp; else -> 17.sp }
}

/** What stands as code and names a file here can be pressed. Nothing can where this is none: there is no project to look in, or a press there is for
 * something else. */
internal val LocalCodeFiles = compositionLocalOf<CodeFiles?> { null }

/** What a press on a link of the chat does, for what stands outside of its list. */
internal val LocalChatLink = compositionLocalOf<(String) -> Unit> { {} }

/** Spans as one string to draw: code on a quiet ground, links pressable, and room for each formula that is [drawn]. */
@Composable
internal fun spans(spans: List<MdSpan>, link: (String) -> Unit, drawn: Set<String> = emptySet()): AnnotatedString {
    val palette = ink
    val open by rememberUpdatedState(link)
    val files = LocalCodeFiles.current
    return remember(spans, palette, drawn, files) {
        var formulas = 0
        val built = buildAnnotatedString {
            for (span in spans) {
                if (span.formula in drawn && formulas++ < MOST_FORMULAS) {
                    val start = length
                    appendInlineContent(checkNotNull(span.formula), span.text)
                    addStringAnnotation(FORMULA, checkNotNull(span.formula), start, length)
                    continue
                }
                val style = SpanStyle(
                    fontWeight = if (span.bold) FontWeight.SemiBold else null,
                    fontStyle = if (span.italic) FontStyle.Italic else null,
                    textDecoration = listOfNotNull(TextDecoration.LineThrough.takeIf { span.strike }, TextDecoration.Underline.takeIf { span.under }).let { if (it.isEmpty()) null else TextDecoration.combine(it) },
                    fontFamily = if (span.code) FontFamily.Monospace else null,
                    fontSize = if (span.sub || span.sup || span.note) .72.em else if (span.small) .85.em else if (span.code) 14.sp else androidx.compose.ui.unit.TextUnit.Unspecified,
                    baselineShift = if (span.sup || span.note) BaselineShift(.42f) else if (span.sub) BaselineShift(-.16f) else null,
                    background = if (span.mark) palette.warning.copy(alpha = .28f) else Color.Unspecified,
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
                // It looks as all code does: that a file has this name, only the computer knows.
                if (span.code && target == null && files?.names(span.text) == true) addStringAnnotation(FILE, span.text, start, length)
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

/** The formulas that are drawn in one text; those after them stand as they were written. Each is a piece of the page of its own. */
private const val MOST_FORMULAS = 1_500

private const val CODE = "code"
private const val FILE = "file"
private val CODE_ROOM = SpanStyle(letterSpacing = androidx.compose.ui.unit.TextUnit(0.35f, androidx.compose.ui.unit.TextUnitType.Em))

/** Where the text [from] a letter [to] another stands, line by line: by its letters, as a place at the end of a line is that of the next one's beginning
 * where the line breaks within a word ("../" and under it "server/README.md"). */
internal fun TextLayoutResult.boxes(from: Int, to: Int): List<Rect> {
    if (to <= from || to > layoutInput.text.length) return emptyList()
    return (getLineForOffset(from)..getLineForOffset(to - 1)).mapNotNull { line ->
        val start = maxOf(from, getLineStart(line))
        val end = minOf(to, getLineEnd(line, visibleEnd = true))
        if (end <= start) return@mapNotNull null
        val first = getBoundingBox(start)
        val last = getBoundingBox(end - 1)
        Rect(minOf(first.left, last.left), getLineTop(line), maxOf(first.right, last.right), getLineBottom(line))
    }
}

/** Whether a press on one of these letters leads somewhere. */
internal fun AnnotatedString.leads(from: Int, to: Int) = hasLinkAnnotations(from, to) || getStringAnnotations(FILE, from, to).isNotEmpty()

/** Where the first of these letters that leads somewhere does. */
internal fun AnnotatedString.target(from: Int, to: Int): String? =
    getLinkAnnotations(from, to).firstNotNullOfOrNull { (it.item as? LinkAnnotation.Clickable)?.tag?.takeIf { to -> !to.startsWith('#') } } ?: getStringAnnotations(FILE, from, to).firstOrNull()?.item

/** The room beside code on its tile. */
private val TILE = 3.dp

/** A press on one of the [files] in a text opens it, and TalkBack offers the same for the whole text. A long press marks its words as anywhere else, and a
 * finger or a mouse that moves on is the text's or the list's. */
@Composable
private fun Modifier.opens(files: List<AnnotatedString.Range<String>>, laid: () -> TextLayoutResult?, open: (String) -> Unit): Modifier {
    if (files.isEmpty()) return this
    val press by rememberUpdatedState(open)
    val said = files.map { it.item }.distinct().map { it to t(R.string.chat_open_file, visibleText(it)) }
    return pointerInput(files) {
        fun at(place: Offset) = laid()?.let { text ->
            files.firstOrNull { file -> text.boxes(file.start, file.end).any { place.y >= it.top && place.y < it.bottom && place.x in it.left - TILE.toPx()..it.right + TILE.toPx() } }
        }
        awaitEachGesture {
            // Before the text has it, which takes a mouse's press for the beginning of what is marked. One that stopped the list is the list's already.
            val file = at(awaitFirstDown(pass = PointerEventPass.Initial).position) ?: return@awaitEachGesture
            val up = withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) {
                awaitPointerEvent(PointerEventPass.Final)
                waitForUpOrCancellation()
            } ?: return@awaitEachGesture
            if (at(up.position) !== file) return@awaitEachGesture
            up.consume()
            press(file.item)
        }
    }.semantics { customActions = said.map { (file, words) -> CustomAccessibilityAction(words) { press(file); true } } }
}

/** Text whose code lies on rounded tiles with room beside it, as on the desktop, in a sentence and in a table, and whose [formulas] are drawn on its lines.
 * Code that names a file is [open]ed by a press. In a chat it is marked at its [spot]; [sideways]: the box moves so that it is in. */
@Composable
internal fun MdText(
    text: AnnotatedString, open: (String) -> Unit, modifier: Modifier = Modifier, style: TextStyle, color: Color = ink.text, textAlign: TextAlign? = null, formulas: TextFormulas? = null,
    spot: ChatSpot? = null, sideways: ScrollState? = null,
) {
    val codes = remember(text) { text.getStringAnnotations(CODE, 0, text.length) }
    val lines = remember { TextLines() }
    if (codes.isEmpty() && formulas == null)
        return Text(text, modifier.markable(spot, lines, sideways), color = color, style = style, textAlign = textAlign, onTextLayout = lines)
    val tile = ink.text.copy(alpha = if (ink.dark) .12f else .07f)
    // It is said by what its formulas say.
    val said = if (formulas == null) Modifier else remember(text) { text.saidFormulas() }.let { words -> Modifier.semantics { contentDescription = words } }
    val files = remember(text) { text.getStringAnnotations(FILE, 0, text.length) }
    Text(text, modifier.then(said).opens(files, { lines.laid }, open).drawBehind {
        val layout = lines.laid ?: return@drawBehind
        val pad = TILE.toPx()
        for (code in codes) for (box in layout.boxes(code.start, code.end)) {
            val inset = box.height * .13f
            drawRoundRect(tile, Offset(box.left - pad, box.top + inset), Size(box.width + pad * 2, box.height - inset * 2), CornerRadius(5.dp.toPx()))
        }
        formulas?.paint(this, layout, color)
    }.markable(spot, lines, sideways), color = color, style = if (formulas == null) style else style.copy(lineHeightStyle = TALLER), textAlign = textAlign,
        inlineContent = formulas?.inline ?: emptyMap(), onTextLayout = lines)
}

/** Lines as high as their text has them, and higher where a formula in one is. */
private val TALLER = LineHeightStyle(LineHeightStyle.Default.alignment, LineHeightStyle.Default.trim, LineHeightStyle.Mode.PerLine)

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

/** A chat's Markdown, block by block (the shared rules in [ChatMarkdown]), with its diagrams and formulas drawn where a chat has that done; of a plan, with
 * the [places] of its blocks in its text. In a chat's list each text of it can be marked, at a place in this [spot]. */
@Composable
internal fun ChatMarkdownView(
    blocks: List<MdBlock>,
    link: (String) -> Unit,
    modifier: Modifier = Modifier,
    color: Color = ink.text,
    places: List<MdPlace> = emptyList(),
    spot: ChatSpot? = null,
) {
    val draws = LocalDraws.current
    val notes = remember(blocks) { blocks.filterIsInstance<MdBlock.Notes>().flatMap { it.notes }.associateBy { it.name.lowercase() } }
    var note by remember { mutableStateOf<MdBlock.Note?>(null) }
    val outer = link
    @Suppress("NAME_SHADOWING")
    val link = if (notes.isEmpty()) outer else { to: String -> if (to.startsWith(MdNotes.TO)) note = notes[to.removePrefix(MdNotes.TO).lowercase()] else outer(to) }
    note?.let { NoteSaid(it, outer) { note = null } }
    val drawn = remember(blocks, draws == null) { if (draws == null) emptyList() else blocks.flatMap { it.places } }
    if (draws == null || drawn.isEmpty()) Blocks(blocks, link, modifier, color, places, spot)
    else DrawnAnswer(draws, drawn, modifier) { Blocks(blocks, link, Modifier.fillMaxWidth(), color, places, spot) }
}

/** The places of what they say are those of [ChatPiece.of]. */
@Composable
private fun Blocks(blocks: List<MdBlock>, link: (String) -> Unit, modifier: Modifier, color: Color, places: List<MdPlace>, spot: ChatSpot?) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        blocks.forEachIndexed { at, block ->
            val place = places.getOrNull(at)
            val here = spot?.plus(at)
            // One that holds others leaves it to them.
            if (place == null || block is MdBlock.Quote || block is MdBlock.Listing || block is MdBlock.Callout || block is MdBlock.Folded || block is MdBlock.Notes) Block(block, link, color, here, place)
            else PlanBlock(place.lines) { Block(block, link, color, here) }
        }
    }
}

/** The words of a paragraph or of a heading. */
@Composable
private fun SpansText(spans: List<MdSpan>, link: (String) -> Unit, style: TextStyle, color: Color, spot: ChatSpot?, modifier: Modifier = Modifier) {
    val answer = LocalAnswer.current
    if (answer == null || spans.none { it.formula != null }) return MdText(spans(spans, link), link, modifier, style, color, spot = spot)
    val formulas = textFormulas(spans, style, answer.wide)
    // What is held is the same before and after they are drawn; the text in it is not.
    Box(Modifier.heldBy(answer.draws.hold)) { MdText(spans(spans, link, formulas?.names.orEmpty()), link, modifier, style, color, formulas = formulas, spot = spot) }
}

@Composable
private fun Block(block: MdBlock, link: (String) -> Unit, color: Color, spot: ChatSpot?, place: MdPlace? = null) {
    when (block) {
        is MdBlock.Paragraph -> SpansText(block.spans, link, ChatSizes.words(), color, spot)
        is MdBlock.Heading -> SpansText(block.spans, link, ChatSizes.words(ChatSizes.heading(block.level), 26.sp, FontWeight.SemiBold),
            color, spot, Modifier.padding(top = 4.dp).semantics { heading() })
        is MdBlock.Code -> DrawnCode(block, spot, link)
        is MdBlock.Formula -> DrawnFormula(block, spot) {
            val lines = remember { TextLines() }
            Text(block.written, Modifier.markable(spot, lines), color = color, style = ChatSizes.words(), onTextLayout = lines)
        }
        is MdBlock.Quote -> {
            // Its bar is drawn once its words stand: a table among them cannot say beforehand how high it will be.
            Inwards(with(LocalDensity.current) { 15.dp.roundToPx() }) { Blocks(block.blocks, link, Modifier.barred(ink.text.copy(alpha = .16f)), ink.muted, place?.blocks.orEmpty(), spot) }
        }
        is MdBlock.Callout -> RemarkBlock(block.of) {
            Inwards(with(LocalDensity.current) { 15.dp.roundToPx() }) { Blocks(block.blocks, link, Modifier.fillMaxWidth(), color, place?.blocks.orEmpty(), spot) }
        }
        is MdBlock.Folded -> FoldedBlock(block, spot, { words ->
            SpansText(block.title, link, ChatSizes.words(weight = FontWeight.SemiBold), color, spot?.plus(0), words)
        }) { Inwards(with(LocalDensity.current) { 22.dp.roundToPx() }) { Blocks(block.blocks, link, Modifier.fillMaxWidth(), color, place?.blocks.orEmpty(), spot?.plus(1)) } }
        is MdBlock.Notes -> NotesFoot(block.notes) { at ->
            Inwards(with(LocalDensity.current) { 24.dp.roundToPx() }) { Blocks(block.notes[at].blocks, link, Modifier.fillMaxWidth(), ink.muted, place?.items?.getOrNull(at)?.blocks.orEmpty(), spot?.plus(at)) }
        }
        is MdBlock.Listing -> Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            val style = ChatSizes.words()
            // As wide as the last number, or a box, so that the words of all stand in line.
            val widest = block.items.map { it.mark }.filter { it.isNotEmpty() } + listOfNotNull(if (block.ordered) "${block.start + block.items.size - 1}." else null, if (block.items.any { it.check != null }) "☐" else null)
            val measurer = rememberTextMeasurer()
            val last = widest.maxOfOrNull { measurer.measure(it, style).size.width } ?: 0
            val wide = maxOf(16.dp, with(LocalDensity.current) { last.toDp() }) + 6.dp
            val inwards = with(LocalDensity.current) { ceil(wide.toPx()).toInt() }
            block.items.forEachIndexed { index, item ->
                Row {
                    // On the line of the first words, which a formula among them makes higher.
                    val line = if (item.blocks.firstOrNull() is MdBlock.Paragraph) Modifier.alignByBaseline() else Modifier
                    val mark = when {
                        item.mark.isNotEmpty() -> item.mark
                        item.check != null -> if (item.check) "☑" else "☐"
                        block.ordered -> "${block.start + index}."
                        else -> "•"
                    }
                    Text(mark, line.widthIn(min = wide).padding(end = 6.dp), color = if (item.check == true) ink.good else ink.muted,
                        style = style, textAlign = TextAlign.End)
                    val words = line.weight(1f)
                    Inwards(inwards) { Blocks(item.blocks, link, words, color, place?.items?.getOrNull(index)?.blocks.orEmpty(), spot?.plus(index)) }
                }
            }
        }
        MdBlock.Rule -> HorizontalDivider(Modifier.padding(vertical = 6.dp), color = ink.hairline)
        is MdBlock.Table -> ChatTable(block, link, color, spot)
        is MdBlock.Page -> AnswerPage(block.page, block.at)
        is MdBlock.Pictures -> ShownPictures(block.shown)
    }
}

/** Code in its card, in the colours of its language: a line that is too long goes on under itself, two letters in. Of what is or was to be drawn ([one]) it is the text: with the way
 * back to its picture, or with why there is none. */
@Composable
internal fun CodeBlock(block: MdBlock.Code, spot: ChatSpot?, link: (String) -> Unit, one: ChatDrawing? = null, drawings: ChatDrawings? = null) {
    val lines = remember { TextLines() }
    val palette = ink
    val code = remember(block, palette) { colored(block, palette) }
    val shows = if (one == null) codePage(block, spot) else null
    var seen by rememberSaveable(spot?.let { "${it.row} ${it.path}" }) { mutableStateOf(false) }
    val reading = prefs.chatReading
    // As a person chose for this one, else as for all.
    var own by rememberSaveable(spot?.let { "${it.row} ${it.path} wraps" }) { mutableStateOf<Boolean?>(null) }
    val wraps = own ?: reading.wraps
    val stays = remember { HeadStays() }
    val list = LocalDraws.current?.hold
    val sideways = rememberScrollState()
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(ink.text.copy(alpha = CARD)).onGloballyPositioned { stays.moved(it, list?.place) }) {
        CardHead({ CodeTitle(block, link) }, Modifier.staysAtTop(stays, ink.text.copy(alpha = CARD).compositeOver(chatGround()))) {
            if (one?.drawn != null) AnswerButton(G.Image, t(R.string.drawing_show), t(R.string.drawing_show), Modifier.testTag("chat-diagram-show")) { one.asText = false }
            if (shows != null) {
                val word = t(if (seen) R.string.code_source else R.string.code_preview)
                AnswerButton(if (seen) G.FileCode else G.Eye, word, word, Modifier.testTag("code-preview")) { seen = !seen }
            }
            // Where every line has room there is nothing to choose.
            if (stays.wide || sideways.maxValue in 1 until Int.MAX_VALUE) AnswerButton(G.TextWrap, "", t(if (wraps) R.string.code_no_wrap else R.string.code_wrap), Modifier.testTag("code-wrap"), tint = if (wraps) ink.muted else Brand.word) { own = !wraps }
            ChatCopyButton(block.text, label = t(R.string.agent_copy_code))
        }
        if (shows != null && seen) return@Column CodePreview(shows)
        val laid = { it: TextLayoutResult ->
            lines(it)
            if (wraps) stays.wide = it.lineCount > code.text.count { letter -> letter == '\n' } + 1
        }
        Text(code, (if (wraps) Modifier.fillMaxWidth() else Modifier.fadingEdges(sideways).horizontalScroll(sideways)).padding(start = 14.dp, end = 14.dp, bottom = 13.dp).markable(spot, lines, sideways.takeIf { !wraps }),
            color = ink.text, style = codeText(reading, wraps), softWrap = wraps, onTextLayout = laid)
        val why = one?.why
        if (why != null && drawings != null) WhyNotDrawn(why, one, drawings, Modifier.padding(start = 14.dp, end = 14.dp, bottom = 13.dp))
    }
}

/** Code as it is set. A letter of its is as wide as every other. */
private fun codeText(reading: ChatReading, wraps: Boolean): TextStyle = TextStyle(fontFamily = FontFamily.Monospace, fontSize = ChatSizes.code * reading.code.of, lineHeight = ChatSizes.codeLine * reading.code.of * reading.lines.of,
    letterSpacing = 0.sp, textIndent = if (wraps) TextIndent(restLine = ChatSizes.code * reading.code.of * 1.2f) else null, lineBreak = LineBreak.Simple)

/** The head of a card that is higher than the chat stays at its upper edge as long as what is under it goes by. */
@Stable
internal class HeadStays {
    /** How far the card lies over the upper edge, and how high it is. */
    private var over by mutableFloatStateOf(0f)
    private var high by mutableIntStateOf(0)
    /** A line of it is wider than the card. */
    var wide by mutableStateOf(false)

    fun moved(card: LayoutCoordinates, list: LayoutCoordinates?) {
        over = if (list == null || !list.isAttached || !card.isAttached) 0f else -list.localPositionOf(card, Offset.Zero).y
        high = card.size.height
    }

    /** By how much a head of [own] pixels is moved down: never past the end of its card. */
    fun by(own: Float) = shift(over, high.toFloat(), own)

    companion object {
        fun shift(over: Float, card: Float, own: Float) = over.coerceIn(0f, (card - own * 2).coerceAtLeast(0f))
    }
}

private fun Modifier.staysAtTop(stays: HeadStays, ground: Color) = zIndex(1f).graphicsLayer { translationY = stays.by(size.height) }.drawBehind { if (stays.by(size.height) > 0f) drawRect(ground) }

/** Between the columns of a table. */
internal val TABLE_GAP = 20.dp
/** The longest word a column must hold whole: a path counts as one word, up to this much (CONTRACT §5, a phone). */
internal val TABLE_WORD = 180.dp
private val TABLE_TEXT = TextStyle(fontSize = 15.sp, lineHeight = 21.sp)
internal val TABLE_HEAD = TABLE_TEXT.copy(fontWeight = FontWeight.SemiBold)

/** How wide a table is at the least: no column narrower than its longest word, at most [word]. [measure] gives a word's width. */
internal fun tableLeast(table: MdBlock.Table, gap: Int, word: Int, measure: (String) -> Int): Int = table.head.indices.sumOf { column ->
    (listOf(table.head) + table.rows).maxOf { cells -> cells.getOrNull(column).orEmpty().said.split(' ', '\n').maxOf { if (it.isEmpty()) 0 else minOf(measure(it), word) } }
} + gap * (table.head.size - 1).coerceAtLeast(0)

/** No column narrower than its longest word; what is left over goes to the columns by the length of their text.
 * A table that then needs more than the column has moves sideways alone, its edge fading where more follows. */
@Composable
private fun ChatTable(table: MdBlock.Table, link: (String) -> Unit, color: Color, spot: ChatSpot?) {
    val columns = table.head.size
    val all = listOf(table.head) + table.rows
    val plain = ChatSizes.words(TABLE_TEXT.fontSize, TABLE_TEXT.lineHeight)
    val bold = plain.copy(fontWeight = FontWeight.SemiBold)
    val said = remember(table) { all.flatMap { cells -> cells.flatten() } }
    val formulas = textFormulas(said, plain, widestFormula())
    val texts = all.map { cells -> List(columns) { c -> spans(cells.getOrNull(c).orEmpty(), link, formulas?.names.orEmpty()) } }
    val measurer = androidx.compose.ui.text.rememberTextMeasurer(cacheSize = 0)
    val density = androidx.compose.ui.platform.LocalDensity.current
    val hold = LocalAnswer.current?.takeIf { said.any { span -> span.formula != null } }?.draws?.hold
    BoxWithConstraints(Modifier.fillMaxWidth().heldBy(hold)) {
        val room = constraints.maxWidth
        val widths = remember(texts, formulas, room, density, plain) {
            with(density) { tableWidths(texts, room, TABLE_GAP.roundToPx(), TABLE_WORD.roundToPx()) { text, head, whole ->
                measurer.measure(text, if (head) bold else plain, softWrap = !whole, maxLines = if (whole) 1 else Int.MAX_VALUE,
                    placeholders = formulas?.rooms(text).orEmpty(), constraints = androidx.compose.ui.unit.Constraints()).size.width
            }.map { it.toDp() } }
        }
        val total = widths.fold(0.dp) { sum, w -> sum + w } + TABLE_GAP * (columns - 1)
        val scroll = rememberScrollState()
        Column(Modifier.width(minOf(total, maxWidth)), horizontalAlignment = Alignment.End) {
            Box(Modifier.fadingEdges(scroll).horizontalScroll(scroll)) {
                Column(Modifier.width(total)) {
                    texts.forEachIndexed { index, cells ->
                        Row(Modifier.padding(vertical = 2.dp), horizontalArrangement = Arrangement.spacedBy(TABLE_GAP)) {
                            for (c in 0 until columns) MdText(
                                cells[c], link, Modifier.alignByBaseline().width(widths[c]).padding(vertical = 8.dp),
                                style = if (index == 0) bold else plain, color = color,
                                textAlign = when (table.align.getOrNull(c)) { "right" -> TextAlign.End; "center" -> TextAlign.Center; else -> TextAlign.Start },
                                formulas = formulas?.takeIf { cells[c].hasStringAnnotations(FORMULA, 0, cells[c].length) }, spot = spot?.plus(index)?.plus(c), sideways = scroll,
                            )
                        }
                        if (index < all.lastIndex) HorizontalDivider(Modifier.width(total), color = ink.hairline)
                    }
                }
            }
            TableCopy(table)
        }
    }
}

/** Column widths in pixels for [room]: each at least its longest word (at most [word], but a formula that is drawn whole), at most its longest line,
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
            for (part in words(text)) least[c] = maxOf(least[c], (measure(part, head, true) + 1).let { if (part.hasStringAnnotations(FORMULA, 0, part.length)) it else minOf(it, word) })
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

/** The words of a text one by one. A formula that is drawn is a part of one, whatever it is written with. */
private fun words(text: AnnotatedString): List<AnnotatedString> {
    val formulas = text.getStringAnnotations(FORMULA, 0, text.length)
    val words = ArrayList<AnnotatedString>()
    var from = 0
    var at = 0
    var next = 0
    while (at <= text.length) {
        if (next < formulas.size && at == formulas[next].start) {
            at = maxOf(formulas[next++].end, at + 1)
            continue
        }
        if (at == text.length || text[at].isWhitespace()) {
            if (at > from) words.add(text.subSequence(from, at))
            from = at + 1
        }
        at++
    }
    return words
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
