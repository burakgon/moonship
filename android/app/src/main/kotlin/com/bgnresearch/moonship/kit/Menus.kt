package com.bgnresearch.moonship

import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

/** One thing a long press offers: in its menu, and to TalkBack as an action of what was pressed. */
internal class Offer(val text: Int, val tag: String, val icon: G? = null, val danger: Boolean = false, val run: () -> Unit)

/** A tab's own menu, wherever it is pressed long: on the tab, and on its row in the list. */
internal fun tabOffers(rename: () -> Unit, close: () -> Unit) = listOf(
    Offer(R.string.tab_rename_now, "tab-rename", G.Pencil, run = rename),
    Offer(R.string.tab_close_now, "tab-close", G.X, danger = true, run = close),
)

@Composable
internal fun Offers(offers: List<Offer>, dismiss: () -> Unit) {
    for (offer in offers) {
        val icon = offer.icon
        if (icon != null) Choice(icon, offer.text, offer.tag, offer.danger) { dismiss(); offer.run() }
        else MenuChoice(offer.text, offer.tag, offer.danger) { dismiss(); offer.run() }
    }
}

@Composable
internal fun Choice(icon: G, text: Int, tag: String = "", danger: Boolean = false, enabled: Boolean = true, choose: () -> Unit) {
    DropdownMenuItem(
        text = { Text(t(text), color = if (danger) ink.danger else ink.text) },
        leadingIcon = { Glyph(icon, tint = if (danger) ink.danger else ink.muted, size = 20.dp) },
        modifier = if (tag.isBlank()) Modifier else Modifier.testTag(tag), enabled = enabled, onClick = choose,
    )
}

@Composable
internal fun MenuChoice(text: Int, tag: String = "", danger: Boolean = false, choose: () -> Unit) {
    DropdownMenuItem(text = { Text(t(text), color = if (danger) ink.danger else ink.text) },
        modifier = if (tag.isBlank()) Modifier else Modifier.testTag(tag), onClick = choose)
}
