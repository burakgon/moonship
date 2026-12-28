package com.bgnresearch.moonship

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.background
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.grown

/** The bar at the side of what stands apart, as high as that is. */
internal fun Modifier.barred(color: Color) = drawBehind {
    val wide = 3.dp.toPx()
    drawRoundRect(color, Offset(if (layoutDirection == LayoutDirection.Ltr) 0f else size.width - wide, 0f), Size(wide, size.height), CornerRadius(2.dp.toPx()))
}.padding(start = 15.dp)

/** What a remark is: its word, its sign and its colour. */
@Composable
private fun Remark.looks(): Triple<String, G, Color> = when (this) {
    Remark.Note -> Triple(t(R.string.remark_note), G.Info, ink.tint)
    Remark.Tip -> Triple(t(R.string.remark_tip), G.Lightbulb, ink.good)
    Remark.Important -> Triple(t(R.string.remark_important), G.MessageSquareText, if (ink.dark) Color(0xFFC7A6FF) else Color(0xFF7A3EC8))
    Remark.Warning -> Triple(t(R.string.remark_warning), G.TriangleExclamationPoint, ink.warning)
    Remark.Caution -> Triple(t(R.string.remark_caution), G.OctagonExclamationPoint, ink.danger)
    Remark.Insight -> Triple(t(R.string.remark_insight), G.Star, if (ink.dark) Color(0xFF7FD6DB) else Color(0xFF0F7681))
}

/** A remark: a bar as high as it is, what it is, and its words under that. */
@Composable
internal fun RemarkBlock(of: Remark, inside: @Composable () -> Unit) {
    val (word, sign, color) = of.looks()
    Column(Modifier.fillMaxWidth().testTag("chat-remark-" + of.said).barred(color), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Glyph(sign, tint = color, size = 15.dp.grown())
            Text(word, color = color, style = Type.second, fontWeight = FontWeight.SemiBold)
        }
        inside()
    }
}

/** A part that folds: a press on its [title] has what is under that, and has it away again. What is looked for in it is not hidden. */
@Composable
internal fun FoldedBlock(block: MdBlock.Folded, spot: ChatSpot?, title: @Composable (Modifier) -> Unit, inside: @Composable () -> Unit) {
    var pressed by rememberSaveable(spot?.let { "${it.row} ${it.path}" }) { mutableStateOf<Boolean?>(null) }
    val sought = LocalSought.current
    val lit = remember(block, sought) { sought.isNotEmpty() && ChatPiece.of(block.blocks).any { it.words.places(sought).isNotEmpty() } }
    val open = lit || pressed ?: block.open
    val turned by animateFloatAsState(if (open) 90f else 0f, label = "folded")
    val says = t(if (open) R.string.desktop_expanded else R.string.desktop_collapsed)
    Column(Modifier.fillMaxWidth().heldBy(LocalDraws.current?.hold), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { pressed = !open }.semantics { stateDescription = says }.testTag("chat-folded").heightIn(min = 36.dp).padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Glyph(G.ChevronRight, Modifier.rotate(turned), tint = ink.muted, size = 14.dp)
            if (block.title.isEmpty()) Text(t(R.string.fold_details), color = ink.text, style = TextStyle(fontSize = ChatSizes.text, lineHeight = ChatSizes.line, fontWeight = FontWeight.SemiBold))
            else title(Modifier.weight(1f))
        }
        if (open) Box(Modifier.padding(start = 22.dp)) { inside() }
    }
}

/** What all notes say, under a short line at the end of an answer: each beside its name. */
@Composable
internal fun NotesFoot(notes: List<MdBlock.Note>, inside: @Composable (Int) -> Unit) {
    Column(Modifier.fillMaxWidth().testTag("chat-notes"), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Spacer(Modifier.padding(vertical = 2.dp).width(80.dp).height(1.dp).background(ink.hairline))
        for ((at, note) in notes.withIndex()) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val said = t(R.string.note_named, note.name)
            Text(note.name, Modifier.widthIn(min = 16.dp, max = 96.dp).padding(top = 3.dp).semantics { contentDescription = said }, color = ink.tint, style = Type.second.merge(FIGURES), maxLines = 1)
            Box(Modifier.weight(1f)) { inside(at) }
        }
    }
}

/** What the note of a name says that was pressed among the words: one need not go to the foot and back. */
@Composable
internal fun NoteSaid(note: MdBlock.Note, link: (String) -> Unit, close: () -> Unit) = Sheet(t(R.string.note_named, note.name), close) {
    ChatMarkdownView(note.blocks, link, Modifier.fillMaxWidth().testTag("chat-note-said"))
}
