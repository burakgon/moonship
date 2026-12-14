package com.bgnresearch.moonship

import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.terminal.TerminalKey

@Composable
internal fun BarKey.title(): String = when (tool) {
    KeyTool.Paste -> t(R.string.paste)
    KeyTool.Search -> t(R.string.terminal_find)
    KeyTool.ProjectFile -> t(R.string.doc_open)
    KeyTool.Top -> t(R.string.terminal_top)
    KeyTool.PreviousPrompt -> t(R.string.terminal_prompt_prev)
    KeyTool.NextPrompt -> t(R.string.terminal_prompt_next)
    KeyTool.Settings -> t(R.string.bar_title)
    null -> when (code) {
        TerminalKey.ESCAPE -> t(R.string.terminal_escape)
        TerminalKey.ENTER -> t(R.string.terminal_enter)
        TerminalKey.TAB -> t(R.string.terminal_tab)
        TerminalKey.BACKSPACE -> t(R.string.terminal_erase)
        TerminalKey.INSERT -> t(R.string.bar_insert)
        TerminalKey.DELETE -> t(R.string.bar_delete)
        TerminalKey.LEFT -> t(R.string.terminal_left)
        TerminalKey.RIGHT -> t(R.string.terminal_right)
        TerminalKey.UP -> t(R.string.terminal_up)
        TerminalKey.DOWN -> t(R.string.terminal_down)
        TerminalKey.PAGE_UP -> t(R.string.terminal_page_up)
        TerminalKey.PAGE_DOWN -> t(R.string.terminal_page_down)
        TerminalKey.HOME -> t(R.string.bar_home)
        TerminalKey.END -> t(R.string.bar_end)
        in 21..55 -> "F${code - 20}"
        else -> when (modifier) {
            TerminalKey.SHIFT -> t(R.string.bar_shift)
            TerminalKey.ALT -> t(R.string.bar_alt)
            TerminalKey.SUPER -> t(R.string.bar_super)
            TerminalKey.CTRL -> if (switch) t(R.string.bar_control) else t(R.string.bar_control_letter, text.uppercase())
            else -> if (text == " ") t(R.string.bar_space) else text
        }
    }
}

private fun BarKey.glyph(symbols: Boolean): G? = when (tool) {
    KeyTool.Paste -> G.ClipboardPaste
    KeyTool.Search -> G.Search
    KeyTool.ProjectFile -> G.TextSearch
    KeyTool.Top -> G.ChevronsUp
    KeyTool.PreviousPrompt -> G.ChevronUp
    KeyTool.NextPrompt -> G.ChevronDown
    KeyTool.Settings -> G.SlidersHorizontal
    null -> when (code) {
        TerminalKey.ENTER -> G.CornerDownLeft
        TerminalKey.BACKSPACE -> G.Delete
        TerminalKey.LEFT -> G.ArrowLeft
        TerminalKey.RIGHT -> G.ArrowRight
        TerminalKey.UP -> G.ArrowUp
        TerminalKey.DOWN -> G.ArrowDown
        TerminalKey.PAGE_UP -> if (symbols) G.ChevronsUp else null
        TerminalKey.PAGE_DOWN -> if (symbols) G.ChevronsDown else null
        else -> when {
            symbols && modifier == TerminalKey.SUPER -> G.Command
            symbols && modifier == TerminalKey.CTRL && switch -> G.ChevronUp
            symbols && modifier == TerminalKey.SHIFT -> G.ArrowUp
            else -> null
        }
    }
}

private fun BarKey.label(symbols: Boolean): String = when (code) {
    TerminalKey.ESCAPE -> if (symbols) "⎋" else "Esc"
    TerminalKey.TAB -> if (symbols) "⇥" else "Tab"
    TerminalKey.HOME -> if (symbols) "↖" else "Home"
    TerminalKey.END -> if (symbols) "↘" else "End"
    TerminalKey.INSERT -> "Ins"
    TerminalKey.DELETE -> "Del"
    TerminalKey.PAGE_UP -> "PgUp"
    TerminalKey.PAGE_DOWN -> "PgDn"
    in 21..55 -> "F${code - 20}"
    else -> when (modifier) {
        TerminalKey.CTRL -> if (switch) "Ctrl" else "^" + text.uppercase()
        TerminalKey.ALT -> if (symbols) "⌥" else "Alt"
        TerminalKey.SHIFT -> "Shift"
        TerminalKey.SUPER -> "Super"
        else -> if (text == " ") "␣" else text
    }
}

@Composable
internal fun KeyLegend(item: BarKey?, color: Color) {
    val symbols = prefs.keyLayout.symbols
    val icon = if (item == null) G.ChevronLeft else item.glyph(symbols)
    if (icon != null) Glyph(icon, tint = color, size = 20.dp)
    else if (item != null) Text(
        item.label(symbols), Modifier.clearAndSetSemantics {}, color = color,
        maxLines = 1, softWrap = false, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Medium,
        autoSize = remember { TextAutoSize.StepBased(10.sp, 15.sp, 1.sp) },
    )
}
