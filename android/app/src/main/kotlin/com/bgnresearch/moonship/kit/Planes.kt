package com.bgnresearch.moonship.kit

import android.app.UiModeManager
import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.platform.LocalContext
import com.bgnresearch.moonship.Ink
import com.bgnresearch.moonship.ink

/** The few grounds a page draws: its own, a list's beside it, a card raised on it, a field, and the line between two things.
 *
 * Each is the theme's text colour mixed into its own ground, so it follows every theme by itself: on the black of OLED it is a
 * dark grey, on the grey of Dark the same step above that. A light ground takes a smaller share, for grey shows sooner there. */
internal object Plane {
    /** The page itself, as the part of the window it stands in is painted: what a foot fades into, and what hides the acts behind a row
     * until that is swiped. */
    val ground: Color @Composable get() = LocalGround.current ?: ink.base
    /** The list beside what its rows open, and the places beside that. */
    val beside: Color @Composable get() = of(ink, LocalContrast.current, .045f, .03f)
    /** A card on the ground: the plane over the field, a line of state, a round control. */
    val raised: Color @Composable get() = of(ink, LocalContrast.current, .094f, .055f)
    /** A field, and the open one of the tabs. */
    val field: Color @Composable get() = of(ink, LocalContrast.current, .127f, .1f)
    /** A line between two things. */
    val line: Color @Composable get() = of(ink, LocalContrast.current, .21f, .16f)

    /** [ink]'s text over its ground, as much of it as [dark] or [light] says, and half as much again at the highest [contrast].
     * Mixed channel by channel: `lerp` would go through another space of colours, where the same share is nearly black. */
    fun of(ink: Ink, contrast: Float, dark: Float, light: Float): Color {
        val share = (if (ink.dark) dark else light) * (1 + contrast.coerceIn(0f, 1f) / 2)
        return ink.text.copy(alpha = share.coerceAtMost(1f)).compositeOver(ink.base)
    }
}

/** The ground of the part of the window a page stands in, where that is not the page's usual one. */
internal val LocalGround = compositionLocalOf<Color?> { null }

/** The brand's blue: only for the thing that is chosen, a link, and the one main action of a page. It is the blue of the sign of
 * an agent at work, deeper in the light. */
internal object Brand {
    val blue: Color @Composable get() = blue(ink.dark)
    fun blue(dark: Boolean): Color = if (dark) Color(0xFF4F7DFF) else Color(0xFF2F62F0)

    /** Words and signs on the blue; the words are bold there, and never smaller than a row's. */
    val onBlue = Color.White

    /** A word that is pressed on a page or a plane ("Undo", "Connect"): lighter in the dark and deeper in the light than the blue
     * that fills a ground, for a small word in that one is hard to read. */
    val word: Color @Composable get() = ink.tint
}

/** How much more contrast than usual the person asked of the system, from 0 to 1. The theme says it, once for the whole app. */
internal val LocalContrast = staticCompositionLocalOf { 0f }

/** What the system says of contrast, now and whenever it is changed; nothing where it does not know of it yet. */
@Composable
internal fun systemContrast(): Float {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return 0f
    val context = LocalContext.current
    val modes = remember(context) { context.getSystemService(UiModeManager::class.java) } ?: return 0f
    var contrast by remember(modes) { mutableFloatStateOf(modes.contrast) }
    DisposableEffect(modes) {
        val changed = UiModeManager.ContrastChangeListener { contrast = it }
        modes.addContrastChangeListener(context.mainExecutor, changed)
        onDispose { modes.removeContrastChangeListener(changed) }
    }
    return contrast
}
