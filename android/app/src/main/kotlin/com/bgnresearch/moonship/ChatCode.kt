package com.bgnresearch.moonship

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.MenuPopup
import kotlinx.coroutines.delay

// Code in an answer as the window has it: the file it is of, the colours of its language, its long lines broken; and a table's words, to be taken elsewhere.

/** The language of a block of code: the one its fence says, or that of the file it names. */
internal val MdBlock.Code.kind: String get() =
    if (name.isEmpty() || lang.isNotEmpty() && lang.none { it in ":/.=" }) lang else name.substringAfterLast('/').substringAfterLast('.', "")

/** What a file in a language is called at its end, for the one that finds its words. */
private fun ending(kind: String): String = when (val lang = kind.lowercase()) {
    "rust" -> "rs"
    "python" -> "py"
    "javascript", "mjs", "cjs" -> "js"
    "typescript" -> "ts"
    "shell", "console" -> "sh"
    "kotlin" -> "kt"
    "golang" -> "go"
    "c++", "cc", "hpp" -> "cpp"
    "c#", "csharp" -> "cs"
    "objective-c", "objc" -> "m"
    "ruby" -> "rb"
    else -> lang
}

/** Code as it is seen: each tab as four spaces, as on the window. */
internal fun tabbed(code: String): String = if ('\t' in code) code.replace("\t", "    ") else code

/** Where in [code] what is seen of it from the place [at] on was written. */
internal fun untabbed(code: String, at: Int): Int {
    var seen = 0
    for (n in code.indices) {
        if (seen >= at) return n
        seen += if (code[n] == '\t') 4 else 1
    }
    return code.length
}

/** The ink of a word of code, in the Files page and in an answer. */
internal fun CodeTone.tint(palette: Ink): Color = when (this) {
    CodeTone.Word -> palette.tint
    CodeTone.Comment -> palette.quiet
    CodeTone.String -> palette.good
    CodeTone.Number -> palette.warning
    CodeTone.Type -> palette.end
}

/** A block of code in the colours of its language. One in none that is known, or too long for it, is in one. */
internal fun colored(block: MdBlock.Code, palette: Ink): AnnotatedString {
    val code = tabbed(block.text)
    val tokens = ProjectSyntax.tokens("x." + ending(block.kind), code)
    return if (tokens.isEmpty()) AnnotatedString(code) else buildAnnotatedString {
        append(code)
        for (token in tokens) addStyle(SpanStyle(token.tone.tint(palette)), token.start, token.end)
    }
}

/** What stands over a block of code: the file it is of, which a press opens where it is one of the project's, and its language, or that alone. */
@Composable
internal fun CodeTitle(block: MdBlock.Code, open: (String) -> Unit) {
    val language = languageName(block.kind)
    if (block.name.isEmpty()) return CardTitle(language.ifEmpty { " " })
    val known = LocalCodeFiles.current?.names(block.name) == true
    val opens = t(R.string.chat_open_file, visibleText(block.name))
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f, fill = false).heightIn(min = 40.dp).then(if (known) Modifier.clickable(onClickLabel = opens, role = Role.Button) { open(block.name) } else Modifier)
            .testTag("code-file"), Alignment.CenterStart) {
            Text(visibleText(block.name), color = ink.text, fontSize = 12.5.sp, lineHeight = 16.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        }
        if (language.isNotEmpty()) CardTitle(language)
    }
}

/** A table's words as Markdown, as CSV and as text with tabs, which a spreadsheet takes for its cells: as the window makes them. */
internal class TableCopies(table: MdBlock.Table) {
    private val rows = (listOf(table.head) + table.rows).let { all ->
        val columns = maxOf(1, all.maxOf { it.size })
        all.map { cells -> List(columns) { column -> cells.getOrNull(column).orEmpty().joinToString("") { it.text } } }
    }
    private val marks = rows.first().indices.map { when (table.align.getOrNull(it)) { "left" -> ":---"; "center" -> ":---:"; "right" -> "---:"; else -> "---" } }

    val markdown: String get() = rows.map { cells -> cells.map { it.replace("|", "\\|").replace("\n", "<br>") } }
        .let { listOf(it.first(), marks) + it.drop(1) }.joinToString("") { cells -> cells.joinToString(" | ", "| ", " |\n") }
    val csv: String get() = rows.joinToString("") { cells ->
        cells.joinToString(",", postfix = "\r\n") { cell -> if (cell.any { it in ",\"\n\r" }) "\"" + cell.replace("\"", "\"\"") + "\"" else cell }
    }
    val tabs: String get() = rows.joinToString("") { cells -> cells.joinToString("\t", postfix = "\n") { it.replace(Regex("[\t\n\r]"), " ") } }
}

/** Under the end of a table: its copy, in one of three ways. */
@Composable
internal fun TableCopy(table: MdBlock.Table, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    var open by remember { mutableStateOf(false) }
    var times by remember { mutableIntStateOf(0) }
    var done by remember { mutableStateOf(false) }
    LaunchedEffect(times) {
        if (times > 0) {
            delay(1_600)
            done = false
        }
    }
    fun copy(words: String) {
        done = context.copies(words)
        times++
    }
    val label = t(if (done) R.string.copied else R.string.chat_copy_table)
    // A finger has more of it than the line it takes.
    Box(modifier.size(40.dp, 28.dp).offset(x = 11.5.dp), Alignment.Center) {
        Box(Modifier.requiredSize(48.dp).clip(CircleShape).clickable(role = Role.Button) { open = true }.semantics { contentDescription = label }.testTag("table-copy"), Alignment.Center) {
            Glyph(if (done) G.Check else G.Copy, tint = if (done) ink.text else ink.quiet, size = 16.dp)
        }
        MenuPopup(open, { open = false }) {
            group {
                item(t(R.string.chat_copy_markdown), tag = "table-markdown") { copy(TableCopies(table).markdown) }
                item(t(R.string.chat_copy_csv), tag = "table-csv") { copy(TableCopies(table).csv) }
                item(t(R.string.chat_copy_sheet), tag = "table-sheet") { copy(TableCopies(table).tabs) }
            }
        }
    }
}
