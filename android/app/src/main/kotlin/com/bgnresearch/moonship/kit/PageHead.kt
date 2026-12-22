package com.bgnresearch.moonship.kit

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.largeText
import com.bgnresearch.moonship.t

/** Whether the page stands beside the list it was opened from and nothing lies under it. There is nowhere to go back to, so its head has
 * no arrow; the system's Back still closes it. What a page shows over its own first level is [InsidePage]. */
internal val LocalAtRoot = compositionLocalOf { false }

/** A second level inside a page, such as What's New in Settings or the form over a list: its head has the way back to the first one also
 * where the page itself has none. */
@Composable
internal fun InsidePage(inside: Boolean = true, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalAtRoot provides (LocalAtRoot.current && !inside), content = content)

/** The head of a page: the way back where there is one, the page's name at the start with what it is about under it, and at the end
 * [tools], at most two icons and then the page's "…". Where [menu] is there the name opens it: the computer the list shows, for
 * example. It takes no room from the system's bars; the frame it stands in does. Where the keyboard leaves hardly any room it goes, and
 * is there again after it. */
@Composable
internal fun PageHead(title: String, modifier: Modifier = Modifier, subtitle: String? = null, back: (() -> Unit)? = null, tag: String = "",
    menu: (MenuRows.() -> Unit)? = null, tools: @Composable RowScope.() -> Unit = {}) {
    val way = back.takeUnless { LocalAtRoot.current }
    Row(modifier.yields().fillMaxWidth().heightIn(min = Measure.head).padding(start = if (way != null) 4.dp else Measure.margin, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically) {
        if (way != null) HeadControl(G.ChevronLeft, t(R.string.back), tag = if (tag.isEmpty()) "page-back" else "$tag-back", onClick = way)
        Box(Modifier.weight(1f).padding(end = Measure.gap)) {
            if (menu == null) Name(title, subtitle, Modifier.tagged(tag).semantics(mergeDescendants = true) { heading() })
            else {
                var open by remember { mutableStateOf(false) }
                Row(Modifier.heightIn(min = Measure.target).clip(RoundedCornerShape(Measure.corner)).clickable(role = Role.DropdownList) { open = true }
                    .tagged(tag).semantics { heading() }.padding(end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Name(title, subtitle, Modifier.weight(1f, fill = false))
                    Glyph(G.ChevronDown, Modifier.padding(start = 6.dp), tint = ink.muted, size = 18.dp)
                }
                MenuPopup(open, { open = false }, head = true, rows = menu)
            }
        }
        tools()
    }
}

@Composable
private fun Name(title: String, subtitle: String?, modifier: Modifier) = Column(modifier) {
    val large = largeText
    val text = ink.text
    // Its lines stay as close as the size it is drawn at.
    val style = remember { Type.title.copy(lineHeight = (Type.title.lineHeight.value / Type.title.fontSize.value).em) }
    BasicText(atHyphens(title), Modifier.readAs(title), style = style, color = { text }, maxLines = if (large) 2 else 1, overflow = TextOverflow.Ellipsis,
        autoSize = if (large) remember { WholeWords(style) } else null)
    if (!subtitle.isNullOrEmpty()) NameText(subtitle, color = ink.muted, style = Type.second, maxLines = if (large) 2 else 1)
}
