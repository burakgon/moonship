package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Type

/** What the pages that the answers of a chat show are drawn with. */
internal class ChatPages(
    /** The computer that its answers were said on, by its name here. */
    val computer: String,
)

internal val LocalPages = staticCompositionLocalOf<ChatPages?> { null }

/** A page that an agent drew, in the place of the line that shows it: what it is called, and where it is seen. */
@Composable
internal fun AnswerPage(page: ChatVisual) {
    val pages = LocalPages.current
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(ink.text.copy(alpha = CARD)).semantics(mergeDescendants = true) {}.testTag("chat-page")
        .padding(horizontal = 14.dp, vertical = 12.dp), Arrangement.spacedBy(4.dp)) {
        Text(visibleText(page.title), color = ink.text, style = TextStyle(fontSize = ChatSizes.text, lineHeight = ChatSizes.line, fontWeight = FontWeight.Medium))
        if (pages != null) Text(t(R.string.page_on, visibleText(pages.computer)), color = ink.muted, style = Type.second)
    }
}
