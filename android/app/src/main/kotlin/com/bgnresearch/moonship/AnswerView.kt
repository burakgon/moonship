package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
private fun inline(text: String, link: (String) -> Unit): AnnotatedString {
    val palette = ink
    val open by rememberUpdatedState(link)
    return remember(text, palette) {
        buildAnnotatedString {
            for (run in answerInline(text)) {
                when (run.style) {
                    InlineStyle.Plain -> append(run.content)
                    InlineStyle.Link -> {
                        val url = run.url ?: continue
                        val style = TextLinkStyles(style = SpanStyle(color = palette.tint, textDecoration = TextDecoration.Underline))
                        withLink(LinkAnnotation.Clickable(url, style) { open(url) }) { append(run.content) }
                    }
                    else -> {
                        val style = when (run.style) {
                            InlineStyle.Code -> SpanStyle(fontFamily = FontFamily.Monospace, background = palette.raised)
                            InlineStyle.Italic -> SpanStyle(fontStyle = FontStyle.Italic)
                            InlineStyle.Bold -> SpanStyle(fontWeight = FontWeight.Bold)
                            else -> SpanStyle(textDecoration = TextDecoration.LineThrough)
                        }
                        withStyle(style) { append(run.content) }
                    }
                }
            }
        }
    }
}

@Composable
internal fun Answer(host: Computer, text: String) {
    var pressed by remember(host, text) { mutableStateOf<PressedLink?>(null) }
    val fleet = LocalFleet.current
    val blocks by produceState<List<AnswerBlock>?>(null, text) {
        value = withContext(Dispatchers.Default) { answerBlocks(text) }
    }
    val context = LocalContext.current
    val open = { value: String -> fleet.press(value, host, context) { pressed = it } }
    val copy = { value: String ->
        context.copy(value)
        host.notice = R.string.copied
    }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        for (block in blocks.orEmpty()) {
            when (block) {
                is AnswerBlock.Body -> SelectionContainer {
                    val modifier = if (block.quoted) Modifier.clip(RoundedCornerShape(10.dp))
                        .background(ink.raised).padding(11.dp) else Modifier
                    val title = block.heading > 0
                    Text(
                        inline(block.text, open),
                        modifier.then(if (title) Modifier.semantics { heading() } else Modifier),
                        fontWeight = if (title) FontWeight.Bold else FontWeight.Normal,
                        fontSize = if (title && block.heading <= 2) 20.sp else 16.sp,
                        color = if (block.quoted) ink.muted else ink.text, lineHeight = if (title) 27.sp else 24.sp,
                    )
                }
                is AnswerBlock.Code -> Group {
                    Row(Modifier.fillMaxWidth().padding(start = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(block.language.ifEmpty { t(R.string.agent_code) }, Modifier.weight(1f),
                            color = ink.muted, fontFamily = FontFamily.Monospace, fontSize = 13.sp, maxLines = 1)
                        Tool(G.Copy, t(R.string.agent_copy_code)) { copy(block.text) }
                    }
                    SelectionContainer {
                        Text(
                            block.text,
                            Modifier.fillMaxWidth().background(ink.raised).horizontalScroll(rememberScrollState()).padding(14.dp),
                            fontFamily = FontFamily.Monospace, fontSize = 13.sp, lineHeight = 19.sp, softWrap = false,
                        )
                    }
                }
                AnswerBlock.Divider -> HorizontalDivider(color = ink.hairline)
                is AnswerBlock.Table -> AnswerTable(block, open, copy)
            }
        }
    }
    pressed?.let { LinkQuestion(it) { pressed = null } }
}

@Composable
private fun AnswerTable(table: AnswerBlock.Table, open: (String) -> Unit, copy: (String) -> Unit) {
    var expanded by remember(table) { mutableStateOf(false) }
    val widths = remember(table) {
        table.columns.indices.map { column ->
            val max = table.cells.maxOf { it[column].length }
            (max * 8 + 36).coerceIn(95, 256).dp
        }
    }
    @Composable
    fun tableRows(limit: Int) {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val extra = ((maxWidth - widths.reduce { sum, value -> sum + value }) / widths.size).coerceAtLeast(0.dp)
            Column(Modifier.horizontalScroll(rememberScrollState())) {
                table.cells.take(limit).forEachIndexed { index, cells ->
                    Row(Modifier.background(if (index == 0 || index % 2 == 0) ink.raised else ink.layer)) {
                        cells.forEachIndexed { col, cell ->
                            SelectionContainer {
                                Text(
                                    inline(cell, open), Modifier.width(widths[col] + extra).padding(10.dp, 11.dp),
                                    textAlign = when (table.columns[col]) {
                                        AnswerBlock.Align.Left -> TextAlign.Start
                                        AnswerBlock.Align.Right -> TextAlign.End
                                        AnswerBlock.Align.Center -> TextAlign.Center
                                    },
                                    fontSize = 14.sp, lineHeight = 20.sp,
                                    fontWeight = if (index == 0) FontWeight.SemiBold else FontWeight.Normal,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
    Group {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Detail(t(R.string.agent_expand_table), Modifier.weight(1f).testTag("answer-table"), icon = G.Expand, hint = false) {
                expanded = true
            }
            Tool(G.Copy, t(R.string.agent_copy_table)) { copy(table.source) }
        }
        tableRows(6)
    }
    if (expanded) Dialog(onDismissRequest = { expanded = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(Modifier.fillMaxSize().background(ink.base).windowInsetsPadding(WindowInsets.safeDrawing)) {
            Top(t(R.string.agent_expand_table), leading = { Tool(G.X, t(R.string.close), Modifier.testTag("answer-table-close")) { expanded = false } }) {
                Tool(G.Copy, t(R.string.agent_copy_table)) { copy(table.source) }
            }
            Box(Modifier.weight(1f).verticalScroll(rememberScrollState())) { tableRows(table.cells.size) }
        }
    }
}
