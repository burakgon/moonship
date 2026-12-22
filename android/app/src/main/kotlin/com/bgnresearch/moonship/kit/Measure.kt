package com.bgnresearch.moonship.kit

import androidx.compose.runtime.Composable
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.shortWindow

/** The one scale of the app's pages: the touch target, the gaps, the margins and the corner of a plane. Every piece of the kit
 * measures from it, so that a page needs no number of its own for these. */
internal object Measure {
    /** The smallest thing a finger presses, and the height of a row. */
    val target = 48.dp
    /** Between two controls side by side. */
    val gap = 8.dp
    /** From the edge to the words of a page. */
    val margin = 16.dp
    /** The corner of a plane. */
    val corner = 14.dp
    /** What is seen of a line over the field; the finger has the whole target. */
    val line = 40.dp
    /** From a plane's edge to what it holds. */
    val inset = 14.dp
    /** The head of a page. */
    val head = 56.dp
    /** Where the keyboard leaves less than this over it (a phone on its side), what is written and what it is about have it all. */
    val crowded = 300.dp
    /** A window lower than this is a phone on its side: one thing has hardly any room under the other there, but beside it. */
    val low = 480.dp
    /** The list beside the work. */
    val pane = 296.dp
    /** A form or a page of rows is never wider, however wide the window. */
    val page = 620.dp

    /** The row at a session's foot: one height whatever it holds, for each other one draws the program over it anew. */
    val foot: Dp @Composable get() = foot(shortWindow())
    fun foot(short: Boolean): Dp = if (short) target else 56.dp
}

/** The six sizes of the app's words, and one for code. All of them grow with the text size the person chose. */
internal object Type {
    /** The name of a page. */
    val title = words(19f, 24f, FontWeight.SemiBold)
    /** What is asked, and the words of a main action. */
    val heading = words(15f, 20f, FontWeight.Bold)
    /** What is read. */
    val body = words(16f, 24f)
    /** A row's name, a line over the field, a menu's row. */
    val row = words(15f, 20f)
    /** What stands under a row's name. */
    val second = words(13.5f, 18f)
    /** Counts, times, a word under an icon. */
    val small = words(12.5f, 16f)
    /** A command, a path, lines of a file. */
    val code = words(13f, 19f).copy(fontFamily = FontFamily.Monospace)

    // Each line as high as it says, the first and the last too: rows of one and of two lines then stand on one scale.
    private fun words(size: Float, line: Float, weight: FontWeight = FontWeight.Normal) = TextStyle(
        fontSize = size.sp, lineHeight = line.sp, fontWeight = weight,
        lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
    )
}
