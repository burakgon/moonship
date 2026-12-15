package com.bgnresearch.moonship

import android.app.KeyguardManager
import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.core.net.toUri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.terminal.TerminalCursor
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
internal fun SettingsScreen(fleet: Fleet) {
    var notes by rememberSaveable { mutableStateOf(false) }
    val state = rememberSaveableStateHolder()
    if (notes) {
        BackHandler { notes = false }
        ReleaseNotes { notes = false }
    } else state.SaveableStateProvider("settings") {
        SettingsList(fleet) { notes = true }
    }
}

@Composable
private fun SettingsList(fleet: Fleet, openNotes: () -> Unit) {
    val p = prefs
    val context = LocalContext.current
    var query by rememberSaveable { mutableStateOf("") }
    @Composable fun match(vararg keys: Int): Boolean {
        if (query.isBlank()) return true
        for (key in keys) if (t(key).contains(query.trim(), ignoreCase = true)) return true
        return false
    }
    Page(t(R.string.settings), fleet::back, tools = {
        if (p.unreadRelease) {
            val shortcut = Modifier.testTag("release-unread")
            if (largeText) Tool(G.Info, t(R.string.release_title), shortcut, active = true, onClick = openNotes)
            else TextButton(onClick = openNotes, modifier = shortcut) {
                Glyph(G.Info, size = 17.dp)
                Spacer(Modifier.width(6.dp))
                Text(t(R.string.release_title), color = ink.tint)
            }
        }
    }) {
        Field(query, t(R.string.search), icon = G.Search) { query = it }
        if (match(R.string.appearance, R.string.theme, R.string.theme_light, R.string.theme_oled, R.string.theme_dark)) {
            Section(t(R.string.appearance))
            Group {
                for ((name, key, icon) in listOf(
                    Triple("system", R.string.theme_system, G.Contrast),
                    Triple("light", R.string.theme_light, G.Sun),
                    Triple("dark", R.string.theme_dark, G.Moon),
                    Triple("oled", R.string.theme_oled, G.Circle),
                )) {
                    if (name != "system") Rule()
                    Detail(t(key), icon = icon, hint = false,
                        end = { if (p.theme == name) Glyph(G.Check) }) { p.selectTheme(name) }
                }
            }
        }
        if (match(R.string.agents, R.string.agent_open_chat, R.string.agent_open_chat_hint)) {
            Section(t(R.string.agents))
            Group {
                Toggle(t(R.string.agent_open_chat), p.openChat, Modifier.testTag("settings-open-chat"),
                    subtitle = t(R.string.agent_open_chat_hint), icon = G.MessagesSquare) { p.toggle("openChat", it) }
            }
        }
        if (match(R.string.terminal, R.string.text_size, R.string.spacing, R.string.bright, R.string.blink, R.string.cursor)) {
            Section(t(R.string.terminal))
            Group {
                Column(Modifier.padding(16.dp)) {
                    Text("~  ❯  echo Moonship", fontFamily = FontFamily.Monospace, color = ink.good,
                        fontSize = p.fontSize.sp, lineHeight = (p.lineSpacing * p.fontSize).sp)
                    Text("Moonship", fontFamily = FontFamily.Monospace,
                        fontSize = p.fontSize.sp, lineHeight = (p.lineSpacing * p.fontSize).sp)
                }
                Rule(16.dp)
                Detail(t(R.string.text_size), icon = G.Type, end = {
                    Tool(G.Minus, t(R.string.text_size) + " −", enabled = p.fontSize > 8) { p.size(p.fontSize - 1) }
                    Text(p.fontSize.toInt().toString())
                    Tool(G.Plus, t(R.string.text_size) + " +", enabled = p.fontSize < 30) { p.size(p.fontSize + 1) }
                })
                Column(Modifier.padding(horizontal = 16.dp)) {
                    Text(t(R.string.spacing) + " · " + (p.lineSpacing * 100).roundToInt() + "%")
                    RangeControl(p.lineSpacing, p::spacing, bounds = 1f..1.8f)
                }
                Rule(16.dp)
                Toggle(t(R.string.bright), p.bright, icon = G.Sun) { p.toggle("bright", it) }
                Rule()
                Toggle(t(R.string.blink), p.blink, icon = G.TextCursorInput) { p.toggle("blink", it) }
            }
            Section(t(R.string.cursor))
            Group {
                for ((index, cursor) in TerminalCursor.entries.withIndex()) {
                    if (index > 0) Rule()
                    val label = when (cursor) {
                        TerminalCursor.BLOCK -> R.string.cursor_block
                        TerminalCursor.UNDERLINE -> R.string.cursor_line
                        TerminalCursor.BAR -> R.string.cursor_bar
                    }
                    Detail(t(label), icon = G.TextCursorInput, hint = false,
                        end = { if (p.cursor == cursor) Glyph(G.Check) }) { p.cursor(cursor) }
                }
            }
        }
        if (match(R.string.bar_title, R.string.bar_hint, R.string.keyboard, R.string.bar_repeat, R.string.bar_symbols,
                R.string.terminal_arrows, R.string.terminal, R.string.bar_manual)) {
            Group {
                Detail(t(R.string.bar_title), Modifier.testTag("edit-key-bar"), subtitle = t(R.string.bar_hint),
                    icon = G.Keyboard) { fleet.open(Panel.KeyBar) }
            }
        }
        if (match(R.string.accessibility, R.string.reduce_motion, R.string.contrast, R.string.keep_keyboard, R.string.haptics)) {
            Section(t(R.string.accessibility))
            Group {
                Toggle(t(R.string.contrast), p.contrast, icon = G.Contrast) { p.toggle("contrast", it) }
                Rule()
                Toggle(t(R.string.reduce_motion), p.reduceMotion, icon = G.Pause) { p.toggle("reduceMotion", it) }
                Rule()
                Toggle(t(R.string.haptics), p.haptics, icon = G.Smartphone) { p.toggle("haptics", it) }
                Rule()
                Toggle(t(R.string.keep_keyboard), p.keepKeyboard, icon = G.Keyboard) { p.toggle("keepKeyboard", it) }
            }
        }
        if (match(R.string.draft_recovery, R.string.draft_clear, R.string.privacy)) {
            DraftSettings(fleet.app.drafts)
        }
        if (match(R.string.privacy, R.string.app_lock, R.string.language)) {
            Section(t(R.string.privacy))
            Group {
                Toggle(t(R.string.app_lock), p.locked, subtitle = t(R.string.app_lock_hint), icon = G.LockKeyhole) {
                    if (it && context.getSystemService(KeyguardManager::class.java)?.isDeviceSecure != true) {
                        fleet.notice = R.string.lock_setup
                    } else p.toggle("lock", it)
                }
                if (Build.VERSION.SDK_INT >= 33) {
                    Rule()
                    Detail(t(R.string.language), subtitle = t(R.string.language_hint), icon = G.Globe) {
                        val intent = Intent(Settings.ACTION_APP_LOCALE_SETTINGS, ("package:" + context.packageName).toUri())
                        try { context.startActivity(intent) } catch (_: ActivityNotFoundException) { context.permissionsPage() }
                    }
                }
            }
        }
        if (match(R.string.computers, R.string.manage_computers)) {
            Group { Detail(t(R.string.manage_computers), icon = G.Laptop) { fleet.open(Panel.Computers) } }
        }
        val showNotes = match(R.string.about, R.string.release_title, R.string.release_github,
            R.string.release_version, R.string.release_preview, R.string.release_installed, R.string.release_offline_hint) ||
            installedRelease.contains(query.trim(), ignoreCase = true)
        val showLicenses = match(R.string.about, R.string.licenses)
        if (showNotes || showLicenses) {
            Section(t(R.string.about))
            Group {
                if (showNotes) Detail(t(R.string.release_title), Modifier.testTag("settings-release"),
                    subtitle = installedRelease, icon = G.Info, onClick = openNotes)
                if (showNotes && showLicenses) Rule()
                if (showLicenses) Detail(t(R.string.licenses), icon = G.BookOpen) { fleet.open(Panel.Terms) }
            }
        }
    }
}

@Composable
internal fun Terms(fleet: Fleet) {
    val context = LocalContext.current
    var selected by remember { mutableStateOf<String?>(null) }
    val notices = listOf(
        "Moonship" to "LICENSE", "Unicode" to "LICENSE-UNICODE",
        "Go · QUIC · SSH · LZ4" to "Transport.txt",
        "AndroidX · Kotlin · ZXing" to "Apache.txt",
        "Lucide · Feather" to "lucide_license",
    )
    val resources = LocalResources.current
    val name = selected
    if (name != null) {
        val text by produceState("", name) {
            value = withContext(Dispatchers.IO) {
                val file = if (name == "lucide_license") resources.openRawResource(R.raw.lucide_license)
                    else context.assets.open(name)
                file.bufferedReader().use { it.readText() }
            }
        }
        BackHandler { selected = null }
        Page(notices.first { it.second == name }.first, { selected = null }) {
            SelectionContainer { Text(text, fontSize = 13.sp, lineHeight = 18.sp) }
        }
    } else Page(t(R.string.licenses), fleet::back) {
        Group {
            notices.forEachIndexed { i, (label, file) ->
                if (i > 0) Rule()
                Detail(label, icon = G.BookOpen) { selected = file }
            }
        }
    }
}
