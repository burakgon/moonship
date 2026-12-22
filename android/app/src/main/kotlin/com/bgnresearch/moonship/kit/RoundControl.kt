package com.bgnresearch.moonship.kit

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.ink

/** The name a test finds a piece by, where the caller gave it one. */
internal fun Modifier.tagged(tag: String): Modifier = if (tag.isEmpty()) this else testTag(tag)

/** A round control on a ground of its own: the switch between Chat and Terminal, the way out of Full Screen. It shows only an icon,
 * so it always brings the name that TalkBack says. 40 dp of it are seen, the finger has 48. */
@Composable
internal fun RoundControl(icon: G, name: String, modifier: Modifier = Modifier, tag: String = "", enabled: Boolean = true, onClick: () -> Unit) =
    RoundTarget(icon, name, Plane.raised, ink.text, modifier, tag, enabled, chosen = null, onClick)

/** An icon at a page's head, on no ground of its own. While what it stands for is [on] (a filter), it is filled with the blue. */
@Composable
internal fun HeadControl(icon: G, name: String, modifier: Modifier = Modifier, tag: String = "", enabled: Boolean = true, on: Boolean? = null,
    onClick: () -> Unit) = RoundTarget(icon, name, if (on == true) Brand.blue else Color.Transparent, if (on == true) Brand.onBlue else ink.text,
    modifier, tag, enabled, on, onClick)

@Composable
internal fun RoundTarget(icon: G, name: String, ground: Color, sign: Color, modifier: Modifier, tag: String, enabled: Boolean, chosen: Boolean?,
    onClick: () -> Unit) {
    val press = remember { MutableInteractionSource() }
    Box(modifier.size(Measure.target).clickable(press, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
        .semantics {
            contentDescription = name
            if (chosen != null) selected = chosen
        }.tagged(tag), contentAlignment = Alignment.Center) {
        Box(Modifier.size(Measure.line).clip(CircleShape).background(ground).indication(press, LocalIndication.current),
            contentAlignment = Alignment.Center) {
            Glyph(icon, tint = if (enabled) sign else sign.copy(alpha = .35f), size = 22.dp)
        }
    }
}
