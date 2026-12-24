package com.bgnresearch.moonship.kit

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.ink

/** The eight colours of the projects, the window's own: the letters in the dark and in the light, and what lies under them. */
internal object ProjectHue {
    private val all = listOf(
        Triple(0xFF91B2FF, 0xFF2452D6, 0xFF4F7DFF), Triple(0xFFFFB86B, 0xFF9D5600, 0xFFFF9F0A),
        Triple(0xFFD7A6FF, 0xFF764BB8, 0xFFBF5AF2), Triple(0xFF8FE0FF, 0xFF0B6F96, 0xFF4CBEF0),
        Triple(0xFFFF9D95, 0xFFB4342B, 0xFFFF453A), Triple(0xFF8BE3A4, 0xFF1C7539, 0xFF30D158),
        Triple(0xFFFF9CCF, 0xFFB22E6B, 0xFFFF5FA8), Triple(0xFFEED472, 0xFF785F00, 0xFFFFCC00),
    )
    val count get() = all.size

    fun letters(hue: Int, dark: Boolean): Color = all[hue.mod(all.size)].let { Color(if (dark) it.first else it.second) }
    /** The colour itself, as the dot of a group has it. */
    fun dot(hue: Int): Color = Color(all[hue.mod(all.size)].third)
    fun fill(hue: Int, dark: Boolean): Color = Color(all[hue.mod(all.size)].third).copy(alpha = if (dark) 0x2b / 255f else 0x22 / 255f)
}

/** A project's letters, or the sign it chose, on its own colour at the head of its rows; grey once the project is closed. The name
 * beside it says them, so TalkBack passes over it, and its letters keep their size at any text size. */
@Composable
internal fun ProjectBadge(letters: String, hue: Int, modifier: Modifier = Modifier, size: Dp = 28.dp, closed: Boolean = false) {
    val small = with(LocalDensity.current) { (size * .42f).toSp() }
    Box(modifier.size(size).background(if (closed) Plane.field else ProjectHue.fill(hue, ink.dark), RoundedCornerShape(size * .28f))
        .clearAndSetSemantics {}, contentAlignment = Alignment.Center) {
        Text(letters, color = if (closed) ink.muted else ProjectHue.letters(hue, ink.dark), maxLines = 1, softWrap = false,
            style = TextStyle(fontSize = small, lineHeight = small, fontWeight = FontWeight.SemiBold))
    }
}
