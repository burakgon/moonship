package com.bgnresearch.moonship

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import com.bgnresearch.moonship.kit.Brand
import kotlin.math.max
import kotlin.math.min

/** The app's colours by the names that a page of an answer knows them by, which are the same on every client (`chat/visuals/colours.rs`): an agent writes `var(--card)`, and its page is as
 * light or dark as all around it. It is the text of the style with the id [THEME] in the page's document. */
internal object PageColors {
    const val THEME = "moonship-theme"

    /** The rows of a chart, one after another: told apart on their ground and beside each other also by who sees no red or green. */
    private val light = listOf(0x2f62f0, 0xd97706, 0x0f8f7e, 0xa33fc4, 0xc8334a, 0x6f7482)
    private val dark = listOf(0x6b91ff, 0xf59e0b, 0x2dbfa8, 0xc78bf2, 0xf2717f, 0xc6cad4)

    private const val WORDS = """-apple-system,BlinkMacSystemFont,"SF Pro Text",system-ui,"Segoe UI",Roboto,"Noto Sans",sans-serif"""
    private const val CODE = """ui-monospace,"SF Mono",SFMono-Regular,Menlo,"JetBrains Mono","Roboto Mono","DejaVu Sans Mono",monospace"""

    /** Those of the theme [ink] on the [ground] its conversation lies on. [contrast]: how much more of it than usual the person asked of the system, from 0 to 1. */
    fun of(ink: Ink, ground: Color, contrast: Float = 0f): String {
        val more = 1 + contrast.coerceIn(0f, 1f) / 2
        // As much of the text's colour as a ground or a line of the app has of it.
        fun share(dark: Float, light: Float) = ink.text.copy(alpha = ((if (ink.dark) dark else light) * more).coerceAtMost(1f))
        fun plane(dark: Float, light: Float) = share(dark, light).compositeOver(ground)
        // As marks and as small words.
        fun read(color: Color, least: Float = 4.5f) = readable(color, ground, ink.text, if (contrast > .5f) least + 1.5f else least)
        val text = solid(ink.text)
        val card = plane(CARD, CARD)
        val danger = read(ink.danger)
        val all = listOf(
            "background" to solid(ground),
            "foreground" to text,
            "card" to solid(card),
            "card-foreground" to text,
            "popover" to solid(ink.menu),
            "popover-foreground" to text,
            "primary" to solid(Brand.blue(ink.dark)),
            "primary-foreground" to solid(Brand.onBlue),
            "secondary" to solid(plane(.127f, .1f)),
            "secondary-foreground" to text,
            "muted" to solid(plane(.045f, .03f)),
            "muted-foreground" to solid(read(ink.muted)),
            "accent" to solid(ink.tint.copy(alpha = .18f).compositeOver(ground)),
            "accent-foreground" to text,
            "destructive" to solid(danger),
            // The red of the dark theme is a light one.
            "destructive-foreground" to solid(if (contrast(Color.White, danger) >= 3f) Color.White else ground),
            "success" to solid(read(ink.good)),
            "warning" to solid(read(ink.warning)),
            "info" to solid(read(ink.tint)),
            "border" to faint(share(.16f, .13f)),
            "input" to faint(share(.3f, .26f)),
            "ring" to solid(ink.tint),
            "code-background" to solid(plane(.05f, .05f)),
            "radius" to "10px",
            "font-sans" to WORDS,
            "font-mono" to CODE,
        ) + (if (ink.dark) dark else light).mapIndexed { at, color -> "chart-${at + 1}" to solid(read(Color(0xFF000000 or color.toLong()), 3f)) }
        return all.joinToString("", ":root{color-scheme:${if (ink.dark) "dark" else "light"}", "}") { (name, value) -> ";--$name:$value" }
    }

    private fun solid(color: Color) = "#%06x".format(color.toArgb() and 0xffffff)
    private fun faint(color: Color) = "#%06x%02x".format(color.toArgb() and 0xffffff, color.toArgb() ushr 24)

    /** [color], as far towards the [text]'s as it takes to be read on [ground]. */
    private fun readable(color: Color, ground: Color, text: Color, least: Float): Color {
        for (step in 0..STEPS) {
            // Channel by channel, as the app mixes its grounds.
            val one = text.copy(alpha = step / STEPS.toFloat()).compositeOver(color)
            if (contrast(one, ground) >= least) return one
        }
        return text
    }

    fun contrast(one: Color, other: Color): Float {
        val (a, b) = one.luminance() to other.luminance()
        return (max(a, b) + .05f) / (min(a, b) + .05f)
    }

    private const val STEPS = 20
}
