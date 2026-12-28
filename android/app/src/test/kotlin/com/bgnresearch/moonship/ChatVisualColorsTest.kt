package com.bgnresearch.moonship

import androidx.compose.ui.graphics.Color
import java.io.File
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** A page of an answer has every name its agent was told, and can be read in every theme of the app. */
class ChatVisualColorsTest {
    private val themes = mapOf("light" to day, "dark" to night, "oled" to black)
    private fun ground(ink: Ink) = Color(ink.terminal.background or 0xFF000000.toInt())
    private fun value(of: String, name: String) = checkNotNull(Regex(";--$name:([^;}]+)").find(of)) { "no --$name" }.groupValues[1]
    private fun color(of: String, name: String) = Color(0xFF000000 or value(of, name).let { assertTrue("$name $it", Regex("#[0-9a-f]{6}").matches(it)); it.drop(1).toLong(16) })

    @Test fun everyNameHasAValueThatCanBeRead() {
        val told = File("../../crates/moonship/extensions/claude/skills/visuals/SKILL.md").readText().split('`').mapNotNull { word -> word.takeIf { it.startsWith("--") }?.drop(2) }
            .filter { name -> name.isNotEmpty() && name.all { it in 'a'..'z' || it in '0'..'9' || it == '-' } }.distinct()
        assertTrue(told.toString(), told.size > 25)
        for ((theme, ink) in themes) for (contrast in listOf(0f, 1f)) {
            val all = PageColors.of(ink, ground(ink), contrast)
            assertTrue(all, all.startsWith(":root{color-scheme:${if (ink.dark) "dark" else "light"};--"))
            assertTrue(all, all.endsWith("}") && all.substring(6, all.length - 1).none { it in "{}<>\\" })
            for (name in told) assertTrue(name, value(all, name).isNotEmpty())
            val ground = color(all, "background")
            for ((name, least) in listOf("foreground" to 12f, "muted-foreground" to 4.5f, "success" to 4.5f, "warning" to 4.5f, "info" to 4.5f, "destructive" to 4.5f) + (1..6).map { "chart-$it" to 3f }) {
                val has = PageColors.contrast(color(all, name), ground)
                assertTrue("$theme --$name: $has", has >= least)
            }
            for ((name, on) in listOf("primary-foreground" to "primary", "destructive-foreground" to "destructive", "accent-foreground" to "accent", "card-foreground" to "card", "popover-foreground" to "popover",
                "secondary-foreground" to "secondary", "muted-foreground" to "muted", "muted-foreground" to "card")) {
                val has = PageColors.contrast(color(all, name), color(all, on))
                assertTrue("$theme --$name on --$on: $has", has >= 3f)
            }
        }
    }

    /** Who asked the system for more contrast has it in a page too. */
    @Test fun moreContrastIsInThePageToo() {
        for ((theme, ink) in themes) {
            val (usual, more) = PageColors.of(ink, ground(ink)) to PageColors.of(ink, ground(ink), 1f)
            for (name in listOf("card", "border", "input")) assertNotEquals("$theme --$name", value(usual, name), value(more, name))
            val has = PageColors.contrast(color(more, "muted-foreground"), color(more, "background"))
            assertTrue("$theme --muted-foreground: $has", has >= 6f)
        }
    }
}
