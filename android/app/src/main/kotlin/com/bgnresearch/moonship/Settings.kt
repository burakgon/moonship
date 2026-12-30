package com.bgnresearch.moonship

import android.app.KeyguardManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.text.format.Formatter
import androidx.core.net.toUri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.background
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.InsidePage
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.terminal.TerminalCursor
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
internal fun SettingsScreen(fleet: Fleet) {
    var notes by rememberSaveable { mutableStateOf(false) }
    val state = rememberSaveableStateHolder()
    if (notes) {
        BackHandler { notes = false }
        InsidePage { ReleaseNotes { notes = false } }
    } else state.SaveableStateProvider("settings") {
        SettingsList(fleet) { notes = true }
    }
}

/** Settings on one screen: appearance, text, key bar, alerts, lock, and
 * what's new with the rest of About. */
@Composable
private fun SettingsList(fleet: Fleet, openNotes: () -> Unit) {
    val p = prefs
    val context = LocalContext.current
    Page(t(R.string.settings), fleet::back) {
        Section(t(R.string.appearance))
        Group {
            for ((name, key, icon) in listOf(
                Triple("system", R.string.theme_system, G.Contrast),
                Triple("light", R.string.theme_light, G.Sun),
                Triple("dark", R.string.theme_dark, G.Moon),
                Triple("oled", R.string.theme_oled, G.Circle),
            )) {
                if (name != "system") Rule()
                Detail(t(key), Modifier.testTag("theme-$name"), icon = icon, hint = false,
                    end = { if (p.theme == name) Glyph(G.Check) }) { p.selectTheme(name) }
            }
        }
        Section(t(R.string.text_size))
        Group {
            Column(Modifier.padding(16.dp)) {
                Text("~  ❯  echo Moonship", fontFamily = FontFamily.Monospace, color = ink.good,
                    fontSize = p.fontSize.sp, lineHeight = (p.lineSpacing * p.fontSize).sp)
                Text("Moonship", fontFamily = FontFamily.Monospace,
                    fontSize = p.fontSize.sp, lineHeight = (p.lineSpacing * p.fontSize).sp)
            }
            Rule(16.dp)
            Detail(t(R.string.text_size), icon = G.Type, end = {
                Tool(G.Minus, t(R.string.text_size) + " −", Modifier.testTag("text-smaller"), enabled = p.fontSize > 8) { p.size(p.fontSize - 1) }
                Text(p.fontSize.toInt().toString())
                Tool(G.Plus, t(R.string.text_size) + " +", Modifier.testTag("text-larger"), enabled = p.fontSize < 30) { p.size(p.fontSize + 1) }
            })
        }
        Group {
            Detail(t(R.string.bar_title), Modifier.testTag("edit-key-bar"), subtitle = t(R.string.bar_hint),
                icon = G.Keyboard) { fleet.open(Panel.KeyBar) }
            if (remember { Ears.any(context) }) {
                Rule()
                TalkSetting()
            }
            Rule()
            Detail(t(R.string.alerts), Modifier.testTag("settings-alerts-page"), subtitle = t(if (!p.alerts) R.string.alerts_none else if (p.alertsClosed) R.string.alerts_always else R.string.alerts_open),
                icon = G.Bell) { fleet.open(Panel.Alerts) }
            Rule()
            Toggle(t(R.string.app_lock), p.locked, subtitle = t(R.string.app_lock_hint), icon = G.LockKeyhole) {
                if (it && context.getSystemService(KeyguardManager::class.java)?.isDeviceSecure != true) {
                    fleet.notice = R.string.lock_setup
                } else p.toggle("lock", it)
            }
        }
        Section(t(R.string.kept_chats))
        Group { KeptChats(context.applicationContext as MoonshipApp) }
        Section(t(R.string.about))
        Group {
            Detail(t(R.string.release_title), Modifier.testTag("settings-release"),
                subtitle = installedRelease, icon = G.Info, end = {
                    if (p.unreadRelease) Box(Modifier.size(8.dp).background(ink.tint, androidx.compose.foundation.shape.CircleShape).testTag("release-unread"))
                }, onClick = openNotes)
            Rule()
            Detail(t(R.string.licenses), icon = G.BookOpen) { fleet.open(Panel.Terms) }
        }
    }
}

/** What is kept so that a chat stands there at once, how much that is, and the way to let it go. */
@Composable
private fun KeptChats(app: MoonshipApp) {
    var bytes by remember { mutableStateOf<Long?>(null) }
    var asks by remember { mutableStateOf(false) }
    var stays by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(app) { bytes = app.copies.size() }
    Detail(bytes?.let { t(R.string.kept_chats_size, Formatter.formatShortFileSize(app, it)) } ?: "…", Modifier.testTag("kept-chats"), subtitle = if (stays) t(R.string.kept_chats_stay) else null, icon = G.MessagesSquare, end = {
        if ((bytes ?: 0) > 0) WordButton(t(R.string.kept_chats_clear), "kept-chats-clear") { asks = true }
    })
    if (asks) AskBeside(t(R.string.kept_chats_ask), listOf(Answer(t(R.string.kept_chats_clear), "kept-chats-clear-now") {
        scope.launch {
            stays = !app.copies.clear()
            bytes = app.copies.size()
        }
    }), { asks = false }, "kept-chats-ask", listOf(t(R.string.kept_chats_about)))
}

@Composable
internal fun Terms(fleet: Fleet) {
    val context = LocalContext.current
    var selected by remember { mutableStateOf<String?>(null) }
    val notices = listOf(
        "Moonship" to "LICENSE", "Unicode" to "LICENSE-UNICODE",
        "T3 Code" to "LICENSE-T3CODE", "Orca" to "LICENSE-ORCA",
        "Go · QUIC · SSH · LZ4" to "Transport.txt",
        "Tailscale · WireGuard · gVisor" to "Tailscale.txt",
        "AndroidX · Kotlin · ZXing" to "Apache.txt",
        "Lucide · Feather" to "lucide_license",
        "merman · RaTeX · KaTeX" to "NOTICES-draw.txt",
        "iroh · noq · Tokio" to "NOTICES-link.txt",
    )
    val resources = LocalResources.current
    val name = selected
    if (name != null) {
        val parts by produceState(emptyList<String>(), name) {
            value = withContext(Dispatchers.IO) {
                val file = if (name == "lucide_license") resources.openRawResource(R.raw.lucide_license)
                    else context.assets.open(name)
                noticeParts(file.bufferedReader().use { it.readText() })
            }
        }
        BackHandler { selected = null }
        InsidePage { Notice(notices.first { it.second == name }.first, parts) { selected = null } }
    } else Page(t(R.string.licenses), fleet::back) {
        Group {
            notices.forEachIndexed { i, (label, file) ->
                if (i > 0) Rule()
                Detail(label, icon = G.BookOpen) { selected = file }
            }
        }
    }
}

/** A notice by its [parts]: the longest is far higher than one text of a page may be. */
@Composable
private fun Notice(title: String, parts: List<String>, back: () -> Unit) {
    Column(Modifier.fillMaxSize().background(ink.base), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(title, leading = { Tool(G.ArrowLeft, t(R.string.back), onClick = back) })
        SelectionContainer(Modifier.weight(1f)) {
            LazyColumn(Modifier.widthIn(max = Measure.page).fillMaxSize().testTag("notice"), contentPadding = PaddingValues(20.dp, 13.dp, 20.dp, 48.dp),
                verticalArrangement = Arrangement.spacedBy(18.dp)) {
                items(parts) { Text(it, Modifier.fillMaxWidth(), fontSize = 13.sp, lineHeight = 18.sp) }
            }
        }
    }
}

/** A notice in the parts that an empty line stands between, none of them longer than it takes to lay out at once. */
internal fun noticeParts(text: String): List<String> =
    text.trimEnd().split(Regex("\\n(?:[ \\t\\r]*\\n)+")).flatMap { part -> part.lines().chunked(200) { it.joinToString("\n") } }.filter { it.isNotBlank() }
