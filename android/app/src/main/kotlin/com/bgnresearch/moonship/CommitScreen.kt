package com.bgnresearch.moonship

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun CommitScreen(fleet: Fleet, page: CommitPage) {
    val focus = LocalFocusManager.current
    val review = page.review
    val approval = page.approval
    val snapshot = page.preview
    val error = page.issue
    fun back() {
        focus.clearFocus()
        page.back(fleet)
    }
    BackHandler { back() }
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(if (approval == null) R.string.commit_staged else R.string.commit_review), review.host.profile.name, {
            Tool(G.ArrowLeft, t(R.string.back), Modifier.testTag("commit-back"), enabled = !page.sending, onClick = ::back)
        })
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        Column(Modifier.widthIn(max = 720.dp).fillMaxSize()) {
            key(approval != null) {
                LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("commit-content"),
                    contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (error != null) item {
                        Text(t(error), Modifier.testTag("commit-error"), color = ink.warning)
                    }
                    if (snapshot != null) {
                        item {
                            Group {
                                val parent = snapshot.head.ifEmpty { t(R.string.commit_initial) }
                                Detail(snapshot.branch, Modifier.testTag("commit-branch").semantics(mergeDescendants = true) { heading() },
                                    "$parent · " + visibleText(page.folder), G.GitBranch)
                            }
                        }
                        if (approval == null && error == null) item {
                            Field(review.commitMessage, t(R.string.commit_message),
                                Modifier.testTag("commit-message"), single = false, minLines = 3, maxLines = 7,
                                invalid = review.commitMessage.isNotEmpty() && !page.validMessage) {
                                review.commitMessage = it
                            }
                            if (review.commitMessage.isNotEmpty() && !page.validMessage)
                                CopyText(t(R.string.commit_invalid), color = ink.warning)
                        }
                        if (approval != null) item {
                            Text(approval, Modifier.testTag("commit-final-message"), fontSize = 17.sp,
                                lineHeight = 24.sp, fontWeight = FontWeight.Medium)
                        }
                        item { CopyText(t(R.string.commit_local, review.host.profile.name)) }
                        if (snapshot.hooks) item {
                            Text(t(R.string.commit_hooks), Modifier.testTag("commit-hooks"), color = ink.warning)
                        }
                        if (snapshot.signing) item {
                            Text(t(R.string.commit_signing), Modifier.testTag("commit-signing"), color = ink.warning)
                        }
                        item {
                            HorizontalDivider(color = ink.hairline)
                            Section(t(R.string.review_staged) + " · " + snapshot.paths.size, Modifier.padding(top = 12.dp))
                        }
                        items(snapshot.paths, key = { it }) { path ->
                            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                Glyph(G.File, tint = ink.muted, size = 16.dp)
                                Text(path, Modifier.testTag("commit-file-$path"), fontFamily = FontFamily.Monospace,
                                    fontSize = 14.sp, lineHeight = 19.sp)
                            }
                        }
                    }
                }
            }
            HorizontalDivider(color = ink.hairline)
            val button = Modifier.padding(14.dp)
            when {
                page.checkHistory -> Action(t(R.string.review_history), button.testTag("commit-check-history"),
                    icon = G.ClockArrowDown, onClick = ::back)
                error != null -> Action(t(R.string.changes), button.testTag("commit-return"),
                    icon = G.ArrowLeft, secondary = true, onClick = ::back)
                approval == null -> Action(t(R.string.commit_review), button.testTag("commit-review"),
                    icon = G.ChevronRight, enabled = page.ready && page.validMessage) {
                    focus.clearFocus()
                    page.reviewMessage()
                }
                else -> Action(t(R.string.commit_create), button.testTag("commit-confirm"),
                    icon = G.GitCommitHorizontal, enabled = page.ready, busy = page.sending) { page.confirm(fleet) }
            }
        }
    }
}
