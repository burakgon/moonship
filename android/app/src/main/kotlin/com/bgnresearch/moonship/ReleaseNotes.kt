package com.bgnresearch.moonship

import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.net.toUri
import com.bgnresearch.moonship.kit.tells

internal val installedRelease = "Moonship ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})"

@Composable
internal fun ReleaseNotes(load: suspend () -> PublicRelease? = { ReleaseFeed.load() }, back: () -> Unit) {
    val context = LocalContext.current
    val fleet = LocalFleet.current
    // A new activity must not repeat an earlier network action.
    var preview by remember { mutableStateOf(false) }
    fun openGitHub() {
        val uri = ReleaseFeed.LATEST.toUri()
        try {
            context.startActivity(Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE))
        } catch (_: ActivityNotFoundException) {
            fleet.notice = R.string.terminal_link_unavailable
        } catch (_: SecurityException) {
            fleet.notice = R.string.terminal_link_unavailable
        }
    }
    LaunchedEffect(fleet) { fleet.settings.markReleaseRead() }
    if (preview) {
        BackHandler { preview = false }
        GitHubNotes(load, ::openGitHub) { preview = false }
        return
    }
    val large = largeText
    val inset = if (large) 17.dp else 56.dp
    fun icon(glyph: G) = if (large) null else glyph
    Page(t(R.string.release_title), back) {
        FlowRow(
            Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 5.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            Text(installedRelease, Modifier.testTag("release-version").semantics { heading() },
                fontSize = 20.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold)
            Text(t(R.string.release_installed), Modifier.background(ink.good.copy(alpha = 0.12f), RoundedCornerShape(8.dp))
                .padding(horizontal = 9.dp, vertical = 4.dp), color = ink.good,
                fontSize = 13.sp, lineHeight = 17.sp, fontWeight = FontWeight.Medium)
        }
        Group {
            Detail(t(R.string.release_computers), Modifier.testTag("release-computers"),
                subtitle = t(R.string.release_computers_hint), icon = icon(G.Network))
            Rule(inset)
            Detail(t(R.string.release_repositories), Modifier.testTag("release-repositories"),
                subtitle = t(R.string.release_repositories_hint), icon = icon(G.FolderPlus))
            Rule(inset)
            Detail(t(R.string.release_sleep), Modifier.testTag("release-sleep"),
                subtitle = t(R.string.release_sleep_hint), icon = icon(G.Moon))
            Rule(inset)
            Detail(t(R.string.release_servers), Modifier.testTag("release-servers"),
                subtitle = t(R.string.release_servers_hint), icon = icon(G.Plug))
            Rule(inset)
            Detail(t(R.string.release_goes_on), Modifier.testTag("release-goes-on"),
                subtitle = t(R.string.release_goes_on_hint), icon = icon(G.Clock3))
            Rule(inset)
            Detail(t(R.string.release_ran), Modifier.testTag("release-ran"),
                subtitle = t(R.string.release_ran_hint), icon = icon(G.CircleCheck))
            Rule(inset)
            Detail(t(R.string.release_scroll), Modifier.testTag("release-scroll"),
                subtitle = t(R.string.release_scroll_hint), icon = icon(G.SquareTerminal))
            Rule(inset)
            Detail(t(R.string.release_groups), Modifier.testTag("release-groups"),
                subtitle = t(R.string.release_groups_hint), icon = icon(G.Folders))
            Rule(inset)
            Detail(t(R.string.release_back), Modifier.testTag("release-back"),
                subtitle = t(R.string.release_back_hint), icon = icon(G.Undo2))
            Rule(inset)
            Detail(t(R.string.release_preview), Modifier.testTag("release-preview"),
                subtitle = t(R.string.release_github_hint), icon = icon(G.BookOpen),
                end = {
                    Tool(G.ExternalLink, t(R.string.release_open), Modifier.testTag("release-github"), onClick = ::openGitHub)
                },
            ) { preview = true }
        }
        CopyText(t(R.string.release_computer), Modifier.testTag("release-host").padding(horizontal = 5.dp))
    }
}

@Composable
private fun GitHubNotes(load: suspend () -> PublicRelease?, open: () -> Unit, back: () -> Unit) {
    var loading by remember { mutableStateOf(true) }
    var notes by remember { mutableStateOf<PublicRelease?>(null) }
    if (loading) LaunchedEffect(Unit) {
        notes = load()
        loading = false
    }
    val release = notes
    Page(t(R.string.release_github), back) {
        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(7.dp)) {
            if (loading) {
                Row(Modifier.testTag("preview-loading"), verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(Modifier.size(20.dp), color = ink.tint, strokeWidth = 2.dp)
                    Spacer(Modifier.width(12.dp))
                    val words = t(R.string.release_loading)
                    Text(words, Modifier.tells(words))
                }
            } else if (release == null) {
                val words = t(R.string.release_failed)
                Box(Modifier.tells(words)) { ErrorNote(words) }
                Action(t(R.string.retry), Modifier.testTag("preview-retry"), icon = G.RefreshCw,
                    secondary = true) { loading = true }
            } else {
                val name = "Moonship " + release.version
                val order = release.comparedTo(BuildConfig.VERSION_NAME)
                val comparison = when {
                    order > 0 -> R.string.release_ahead
                    order < 0 -> R.string.release_behind
                    else -> R.string.release_equal
                }
                Column(Modifier.tells(name), verticalArrangement = Arrangement.spacedBy(7.dp)) {
                    Text(name, Modifier.testTag("preview-version").semantics { heading() },
                        fontSize = 20.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold)
                    CopyText(release.date)
                    Text(t(comparison, BuildConfig.VERSION_NAME), Modifier.testTag("preview-comparison"))
                }
            }
            CopyText(t(R.string.release_source))
            TextButton(onClick = open, modifier = Modifier.testTag("release-github")) {
                Text(t(R.string.release_open))
                Spacer(Modifier.width(7.dp))
                Glyph(G.ExternalLink, tint = ink.tint, size = 16.dp)
            }
        }
        release?.sections?.forEach { section ->
            Section(section.title)
            Group {
                section.items.forEachIndexed { index, text ->
                    if (index > 0) Rule(16.dp)
                    Text(text, Modifier.padding(horizontal = 16.dp, vertical = 13.dp),
                        fontSize = 15.sp, lineHeight = 21.sp)
                }
            }
        }
    }
}
