package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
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
        buildAnnotatedString {
            for (span in spans) {
                val style = SpanStyle(
                    fontWeight = if (span.bold) FontWeight.SemiBold else null,
                    fontStyle = if (span.italic) FontStyle.Italic else null,
                    textDecoration = if (span.strike) TextDecoration.LineThrough else null,
                    fontFamily = if (span.code) FontFamily.Monospace else null,
                    fontSize = if (span.code) 14.sp else androidx.compose.ui.unit.TextUnit.Unspecified,
                    background = if (span.code) palette.text.copy(alpha = .10f) else Color.Unspecified,
                )
                val target = span.link
                if (!target.isNullOrEmpty()) {
                    val linked = TextLinkStyles(style = style.merge(SpanStyle(color = palette.tint)))
                    withLink(LinkAnnotation.Clickable(target, linked) { open(target) }) { append(span.text) }
                } else if (target != null) {
                    // A link still being written: drawn as a link, nothing to press yet.
                    withStyle(style.merge(SpanStyle(color = palette.tint))) { append(span.text) }
                } else withStyle(style) { append(span.text) }
            }
        }
    }
}

/** A chat's Markdown, block by block (the shared rules in [ChatMarkdown]). */
@Composable
internal fun ChatMarkdownView(
    blocks: List<MdBlock>,
    link: (String) -> Unit,
    copy: (String) -> Unit,
    modifier: Modifier = Modifier,
    color: Color = ink.text,
) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (block in blocks) Block(block, link, copy, color)
    }
}

@Composable
private fun Block(block: MdBlock, link: (String) -> Unit, copy: (String) -> Unit, color: Color) {
    when (block) {
        is MdBlock.Paragraph -> Text(spans(block.spans, link), color = color, fontSize = ChatSizes.text, lineHeight = ChatSizes.line)
        is MdBlock.Heading -> Text(
            spans(block.spans, link), Modifier.padding(top = 4.dp).semantics { heading() }, color = color,
            fontSize = when (block.level) { 1 -> 21.sp; 2 -> 19.sp; else -> 17.sp }, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold,
        )
        is MdBlock.Code -> CodeBlock(block, copy)
        is MdBlock.Quote -> Row(Modifier.height(IntrinsicSize.Min)) {
            Box(Modifier.width(3.dp).fillMaxHeight().clip(RoundedCornerShape(2.dp)).background(ink.text.copy(alpha = .16f)))
            ChatMarkdownView(block.blocks, link, copy, Modifier.padding(start = 12.dp), ink.muted)
        }
        is MdBlock.Listing -> Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            block.items.forEachIndexed { index, item ->
                Row {
                    val mark = when {
                        item.check != null -> if (item.check) "☑" else "☐"
                        block.ordered -> "${block.start + index}."
                        else -> "•"
                    }
                    Text(mark, Modifier.widthIn(min = 22.dp).padding(end = 6.dp), color = if (item.check == true) ink.good else ink.muted,
                        fontSize = ChatSizes.text, lineHeight = ChatSizes.line, textAlign = TextAlign.End)
                    ChatMarkdownView(item.blocks, link, copy, Modifier.weight(1f), color)
                }
            }
        }
        MdBlock.Rule -> HorizontalDivider(Modifier.padding(vertical = 6.dp), color = ink.hairline)
        is MdBlock.Table -> ChatTable(block, link)
    }
}

@Composable
private fun CodeBlock(block: MdBlock.Code, copy: (String) -> Unit) {
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(ink.text.copy(alpha = .06f))) {
        Row(Modifier.fillMaxWidth().padding(start = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(block.lang.ifEmpty { " " }, Modifier.weight(1f), color = ink.muted, fontSize = 12.5.sp)
            Tool(G.Copy, t(R.string.agent_copy_code), color = ink.muted) { copy(block.text) }
        }
        Text(
            block.text,
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 14.dp, end = 14.dp, bottom = 13.dp),
            fontFamily = FontFamily.Monospace, fontSize = ChatSizes.code, lineHeight = ChatSizes.codeLine, softWrap = false, color = ink.text,
        )
    }
}

@Composable
private fun ChatTable(table: MdBlock.Table, link: (String) -> Unit) {
    val columns = table.head.size
    Column(Modifier.horizontalScroll(rememberScrollState()).width(IntrinsicSize.Max)) {
        val all = listOf(table.head) + table.rows
        all.forEachIndexed { index, cells ->
            Row(Modifier.padding(vertical = 2.dp)) {
                for (c in 0 until columns) {
                    Text(
                        spans(cells.getOrNull(c).orEmpty(), link), Modifier.widthIn(min = 64.dp, max = 260.dp).padding(end = 22.dp, top = 8.dp, bottom = 8.dp),
                        fontSize = 15.sp, lineHeight = 21.sp, fontWeight = if (index == 0) FontWeight.SemiBold else FontWeight.Normal,
                        textAlign = when (table.align.getOrNull(c)) { "right" -> TextAlign.End; "center" -> TextAlign.Center; else -> TextAlign.Start },
                        color = ink.text,
                    )
                }
            }
            if (index < all.lastIndex) HorizontalDivider(color = ink.hairline)
        }
    }
}
