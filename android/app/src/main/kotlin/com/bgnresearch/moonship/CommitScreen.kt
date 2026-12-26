package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.FootField
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.inPage
import com.bgnresearch.moonship.kit.tagged

/** What is staged, with the message at the foot; then the message over all that it commits, and the yes. */
@Composable
internal fun CommitScreen(fleet: Fleet, page: CommitPage) {
    val approval = page.approval
    val snapshot = page.preview
    val issue = page.issue
    val back = { page.back(fleet) }
    // While it is made there is no way back, and from the second look Back goes to the first.
    BackHandler(page.sending || approval != null, back)
    Column(Modifier.fillMaxSize()) {
        PageHead(t(if (approval == null) R.string.changes_commit_staged else R.string.changes_commit_review), back = back, tag = "commit")
        if (snapshot == null || issue != null) {
            val words = issue?.let { t(it) }.orEmpty()
            val changes = t(R.string.changes)
            // What stands in the way is seen in Changes, which reads the folder again; but for an older Moonship.
            PlaceState(if (issue == null) PlaceState.Reading else PlaceState.Empty, visibleText(page.host.profile.name), Modifier.weight(1f), "commit-issue", failed = "",
                empty = if (issue != R.string.commit_update) PlaceWords(words, action = changes, icon = G.GitCommitHorizontal, run = back)
                    else PlaceWords(words, action = t(R.string.updates_way), icon = G.GitCommitHorizontal, second = changes, onSecond = back) { fleet.openUpdates(page.host) })
            return@Column
        }
        key(approval != null) {
            LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("commit-content"), contentPadding = PaddingValues(bottom = FOOT_FADE)) {
                if (approval != null) item("message") {
                    NameText(approval, Modifier.inPage().tagged("commit-final-message").padding(horizontal = Measure.margin, vertical = 10.dp), style = Type.heading)
                }
                item("branch") {
                    SignRow(G.GitBranch, Modifier.tagged("commit-branch")) {
                        NameAndAbout(visibleText(snapshot.branch), listOf(snapshot.head.ifEmpty { t(R.string.commit_initial) }, visibleText(page.folder)).joinToString(" · "))
                    }
                }
                item("about") {
                    Column(Modifier.inPage().padding(horizontal = Measure.margin, vertical = 10.dp), Arrangement.spacedBy(8.dp)) {
                        NameText(t(R.string.commit_local, visibleText(page.host.profile.name)), color = ink.muted, style = Type.second)
                        if (snapshot.hooks) NameText(t(R.string.commit_hooks), Modifier.tagged("commit-hooks"), ink.warning, Type.second)
                        if (snapshot.signing) NameText(t(R.string.commit_signing), Modifier.tagged("commit-signing"), ink.warning, Type.second)
                    }
                }
                item("files") { PartTitle(pluralStringResource(R.plurals.file_count, snapshot.paths.size, snapshot.paths.size)) }
                items(snapshot.paths, { "file/$it" }) { path -> SignRow(G.FileText, Modifier.tagged("commit-file-$path")) { PathName(path) } }
            }
        }
        val long = page.message.text.isNotBlank() && !page.validMessage
        PageFoot(line = if (approval == null && long) t(R.string.commit_invalid) else null, tag = "commit", holds = approval == null) {
            if (approval == null) FootField(page.message.field, t(R.string.foot_message), G.ChevronRight, t(R.string.changes_commit_review), page::reviewMessage, tag = "commit",
                ready = page.ready && !long)
            else MainAction(t(R.string.changes_commit_create), tag = "commit-confirm", busy = page.sending, enabled = page.ready) { page.confirm(fleet) }
        }
    }
}
