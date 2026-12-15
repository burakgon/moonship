package com.bgnresearch.moonship

import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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

internal val installedRelease = "Moonship ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})"

@Composable
internal fun ReleaseNotes(back: () -> Unit) {
    val context = LocalContext.current
    val fleet = LocalFleet.current
    val large = largeText
    val inset = if (large) 17.dp else 56.dp
    fun icon(glyph: G) = if (large) null else glyph
    LaunchedEffect(fleet) { fleet.settings.markReleaseRead() }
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
        CopyText(t(R.string.release_offline_hint), Modifier.padding(horizontal = 5.dp))
        Group {
            Detail(t(R.string.release_github), Modifier.testTag("release-github"),
                subtitle = t(R.string.release_github_hint), icon = icon(G.BookOpen),
                end = { Glyph(G.ExternalLink, size = 18.dp) }) {
                val uri = "https://github.com/burakgon/moonship/releases/latest".toUri()
                try {
                    context.startActivity(Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE))
                } catch (_: ActivityNotFoundException) {
                    fleet.notice = R.string.terminal_link_unavailable
                } catch (_: SecurityException) {
                    fleet.notice = R.string.terminal_link_unavailable
                }
            }
        }
        Section(t(R.string.release_since, "0.14.0"), Modifier.testTag("release-since"))
        Group {
            Detail(t(R.string.projects), Modifier.testTag("release-projects"),
                subtitle = t(R.string.release_projects_hint), icon = icon(G.Folders))
            Rule(inset)
            Detail(t(R.string.tasks), Modifier.testTag("release-tasks"),
                subtitle = t(R.string.release_tasks_hint), icon = icon(G.ListChecks))
            Rule(inset)
            Detail(t(R.string.bots), Modifier.testTag("release-bots"),
                subtitle = t(R.string.release_bots_hint), icon = icon(G.Bot))
        }
        CopyText(t(R.string.release_computer), Modifier.testTag("release-host").padding(horizontal = 5.dp))
        Section(t(R.string.release_previous, "0.15.2-dev (3)"), Modifier.testTag("previous-release"))
        Group {
            Detail(t(R.string.release_input), subtitle = t(R.string.release_input_hint), icon = icon(G.PanelsTopLeft))
            Rule(inset)
            Detail(t(R.string.release_focus), subtitle = t(R.string.release_focus_hint), icon = icon(G.MessagesSquare))
            Rule(inset)
            Detail(t(R.string.release_close), Modifier.testTag("release-workspace"),
                subtitle = t(R.string.release_close_hint), icon = icon(G.FolderOpen))
        }
    }
}
