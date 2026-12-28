package com.bgnresearch.moonship

import android.graphics.Paint
import android.graphics.Typeface
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.neverEqualPolicy
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextIndent
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown

/** What an edit changed, whole where its step stands: each line with its number and its sign in the colours of its file, what changed within it marked, and a long one on as many rows
 * as it needs. The name over the lines opens the file, one press copies the change, and what is over [ChatChanged.MOST] lines is read where [more] leads; without that it is only said
 * how many there are. */
@Composable
internal fun ChangeBox(item: ChatItem, open: (String) -> Unit, modifier: Modifier = Modifier, more: (() -> Unit)?) {
    val diff = item.json.optString("diff")
    val change = remember(diff) { ChatChanged.of(diff) }
    val beside = linesBeside(change.digits, signs = true)
    WorkBox(modifier.testTag("change-${item.id}"), wide = true) {
        change.files.forEachIndexed { at, file ->
            ChangedName(file, change.files.size > 1, open) { if (at == 0) ChatCopyButton(remember(diff) { ChatChanged.copied(diff) }, Modifier.testTag("copy-change-${item.id}"), t(R.string.step_copy_change)) }
            if (file.places.isEmpty()) Text(t(R.string.step_no_lines), Modifier.padding(start = 12.dp, end = 12.dp, bottom = 10.dp), color = ink.muted, style = Type.second)
            NumberedLines(file.places, beside)
        }
        val rest = pluralStringResource(R.plurals.chat_more_lines, change.more, change.more)
        if (change.more == 0) Box(Modifier.height(8.dp))
        else if (more != null) WordButton(rest, "more-lines-${item.id}", Modifier.padding(horizontal = 12.dp), arrow = true, press = more)
        else Text(rest, Modifier.padding(horizontal = 12.dp, vertical = 10.dp), color = ink.muted, style = Type.second)
    }
}

/** The file whose lines follow, which a press opens where it is one of the project's: at the first of them. [several]: of one that is gone it is said, for the step's own line does not. */
@Composable
private fun ChangedName(file: ChatChanged.File, several: Boolean, open: (String) -> Unit, end: @Composable () -> Unit) {
    if (file.path.isEmpty()) return Row(Modifier.fillMaxWidth(), Arrangement.End) { end() }
    val opens = !file.gone && LocalCodeFiles.current?.holds(ChatLink(file.path, null)) == true
    val name = visibleText(file.path)
    val style = Type.small.copy(fontWeight = FontWeight.Medium)
    Row(Modifier.fillMaxWidth().padding(start = 12.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Row(Modifier.weight(1f).heightIn(min = 40.dp).then(if (opens) Modifier.clickable(onClickLabel = t(R.string.chat_open_file, name), role = Role.Button) {
            open(file.path + (file.first?.let { "#L$it" } ?: ""))
        } else Modifier).testTag("change-file"), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            if (file.was != null) {
                Text(visibleText(file.was), Modifier.weight(1f, fill = false), color = ink.quiet, style = style.copy(textDecoration = TextDecoration.LineThrough), maxLines = 1, overflow = TextOverflow.StartEllipsis)
                Glyph(G.ArrowRight, tint = ink.quiet, size = 12.dp.grown())
            }
            Text(name, Modifier.weight(1f, fill = false), color = if (opens) ink.text else ink.muted, style = style, maxLines = 1, overflow = TextOverflow.StartEllipsis)
        }
        if (file.gone && several) Text(t(R.string.step_deleted), Modifier.padding(end = 12.dp), color = ink.muted, style = Type.small, maxLines = 1)
        end()
    }
}

/** Lines of a file, each after its number; a thin line stands where some are left out. */
@Composable
internal fun NumberedLines(places: List<ChatChanged.Place>, beside: LinesBeside) = CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
    val apart = t(R.string.step_lines_apart)
    places.forEachIndexed { at, place ->
        if (at > 0) Box(Modifier.fillMaxWidth().padding(vertical = 5.dp).height(1.dp).background(Plane.line).semantics { contentDescription = apart })
        if (place.name.isNotEmpty()) Text(place.name, Modifier.padding(start = 12.dp, end = 12.dp, bottom = 4.dp), color = ink.muted, style = Type.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        for (lines in place.texts) LinesText(lines, beside)
    }
}

/** What stands beside the lines of a file: their numbers, of so many digits at most, and what became of each. */
internal class LinesBeside(density: Density, digits: Int, signs: Boolean, private val palette: Ink) {
    private val letter = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.MONOSPACE
        textSize = with(density) { Type.code.fontSize.toPx() }
    }
    private val number = Paint(letter).apply {
        textSize = with(density) { 11.5.sp.toPx() }
        textAlign = Paint.Align.RIGHT
        color = palette.quiet.toArgb()
    }
    private val edge = with(density) { 10.dp.toPx() }
    private val apart = with(density) { 8.dp.toPx() }
    private val numbers = if (digits == 0) 0f else maxOf(digits, 2) * number.measureText("0") + apart
    private val cell = letter.measureText("0")
    private val words = edge + numbers + if (signs) cell + with(density) { 6.dp.toPx() } else 0f
    /** Where the words begin. */
    val wide = with(density) { words.toDp() }
    /** What a line goes on with on the next row stands two letters further in. */
    val style: TextStyle = Type.code.copy(textIndent = TextIndent(restLine = with(density) { (cell * 2).toSp() }))

    /** Draws it beside [lines] as they are [laid] out, and under these the ground of what came and went. */
    fun draw(scope: DrawScope, lines: List<ChatChanged.Line>, starts: IntArray, laid: TextLayoutResult) = with(scope) {
        fun row(line: Int) = laid.getLineForOffset(starts[line])
        var at = 0
        while (at < lines.size) {
            val tone = lines[at].tone
            // Those that follow one another have one ground.
            var last = at
            while (last + 1 < lines.size && lines[last + 1].tone == tone) last++
            if (tone != Tone.Same) {
                val top = laid.getLineTop(row(at))
                val foot = laid.getLineBottom(if (last == lines.lastIndex) laid.lineCount - 1 else row(last + 1) - 1)
                drawRect((if (tone == Tone.Added) palette.good else palette.danger).copy(alpha = .14f), Offset(0f, top), Size(size.width, foot - top))
            }
            at = last + 1
        }
        drawIntoCanvas { canvas ->
            for ((n, line) in lines.withIndex()) {
                val base = laid.getLineBaseline(row(n))
                if (numbers > 0) line.number?.let { canvas.nativeCanvas.drawText(it.toString(), edge + numbers - apart, base, number) }
                if (line.tone == Tone.Same) continue
                letter.color = (if (line.tone == Tone.Added) palette.good else palette.danger).toArgb()
                canvas.nativeCanvas.drawText(if (line.tone == Tone.Added) "+" else "−", edge + numbers, base, letter)
            }
        }
    }
}

@Composable
internal fun linesBeside(digits: Int, signs: Boolean): LinesBeside {
    val density = LocalDensity.current
    val palette = ink
    // With the largest words a line needs all of the width.
    return remember(density, digits, signs, palette) { LinesBeside(density, if (density.fontScale < 1.6f) digits else 0, signs, palette) }
}

/** [lines] as one text, which is chosen and copied as the file has them: numbers and signs are no part of it. */
@Composable
private fun LinesText(lines: List<ChatChanged.Line>, beside: LinesBeside) {
    val palette = ink
    val sought = LocalSought.current
    val words = remember(lines, palette, sought) { painted(lines, palette, sought) }
    val starts = remember(lines) { IntArray(lines.size).also { all -> for (n in 1 until all.size) all[n] = all[n - 1] + lines[n - 1].text.length + 1 } }
    var laid by remember { mutableStateOf<TextLayoutResult?>(null, neverEqualPolicy()) }
    val said = saidLines(lines)
    CodeSelection {
        Text(words, Modifier.fillMaxWidth().drawBehind { laid?.let { if (it.layoutInput.text.text == words.text) beside.draw(this, lines, starts, it) } }.padding(start = beside.wide, end = 10.dp)
            .semantics { contentDescription = said }, color = palette.text, style = beside.style, onTextLayout = { laid = it })
    }
}

/** What TalkBack reads of them: before those that came or went what became of them. */
@Composable
private fun saidLines(lines: List<ChatChanged.Line>): String {
    val came = t(R.string.step_lines_added)
    val went = t(R.string.step_lines_removed)
    return remember(lines, came, went) { buildString {
        var before = Tone.Same
        for (line in lines) {
            if (line.tone != before) when (line.tone) { Tone.Added -> append(came).append(": "); Tone.Removed -> append(went).append(": "); else -> Unit }
            before = line.tone
            append(line.text).append('\n')
        }
    } }
}

/** The words of [lines] in their colours, on a stronger ground what changed within one, and lit what is [sought]. */
private fun painted(lines: List<ChatChanged.Line>, palette: Ink, sought: String): AnnotatedString = buildAnnotatedString {
    for ((n, line) in lines.withIndex()) {
        val from = length
        append(held(line.text))
        for (token in line.tones) addStyle(SpanStyle(token.tone.tint(palette)), from + token.start, from + token.end)
        line.part?.let { addStyle(SpanStyle(background = (if (line.tone == Tone.Added) palette.good else palette.danger).copy(alpha = .30f)), from + it.first, from + it.last + 1) }
        if (sought.isNotEmpty()) for (place in line.text.places(sought)) addStyle(SpanStyle(background = FOUND_TINT), from + place.min, from + place.max)
        // An empty line at the very end is as high as any other with something in it.
        append(if (n < lines.lastIndex) "\n" else if (line.text.isEmpty()) " " else "")
    }
}
