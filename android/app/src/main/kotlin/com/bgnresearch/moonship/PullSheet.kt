package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Shipping
import com.bgnresearch.moonship.kit.CardNote
import com.bgnresearch.moonship.kit.MakeSheet
import com.bgnresearch.moonship.kit.Settled
import com.bgnresearch.moonship.kit.SheetCard
import com.bgnresearch.moonship.kit.SwitchRow
import com.bgnresearch.moonship.kit.WordsRow
import com.bgnresearch.moonship.kit.WrittenAtOnce

/** Open Pull Request: the title and the description the computer proposes, to change, where it goes, and whether it starts as a draft. What is
 * typed stays with the branch while the form is away. */
@Composable
internal fun PullSheet(book: ChangesBook, draft: PullDraft) {
    val title = remember { FocusRequester() }
    val text = remember { FocusRequester() }
    // As it opens. Where only its screen is made anew, the field that was written in has the keyboard back.
    val first = remember(draft) { !draft.shown }
    LaunchedEffect(draft) { draft.shown = true }
    val name = draft.title.text.trim().toString()
    val words = draft.text.text.toString()
    val whole = Shipping.validTitle(name) && Shipping.validText(words)
    // That of another repository may come up as one is sent, under the same finger.
    val settled = remember(draft) { Settled() }
    MakeSheet(t(R.string.changes_pull_form), t(R.string.open), { if (settled.now) book.openPull() }, { book.proposing = false }, "pull",
        ready = whole && book.ready && book.step == null) {
        if (first) WrittenAtOnce(title)
        SheetCard(apart = 8.dp, under = if (words.length <= Shipping.TEXT && words.encodeToByteArray().size <= Shipping.TEXT) null else ({
            CardNote(t(R.string.changes_pull_too_long), tint = ink.warning)
        })) {
            // A title is one line: the keyboard's key goes on to the description.
            row("title") { WordsRow(draft.title, t(R.string.changes_pull_title), "pull-title", lines = 1..4, focus = title) { text.requestFocus() } }
            row("text") { WordsRow(draft.text, t(R.string.changes_pull_text), "pull-body", lines = 5..14, breaks = true, focus = text) }
        }
        SheetCard {
            fact("repository", R.string.changes_pull_repository, visibleText(draft.form.repo))
            fact("branch", R.string.changes_pull_branch, visibleText(Conflict.plain(draft.form.branch) + " → " + Conflict.plain(draft.form.base)))
            row("draft") { SwitchRow(t(R.string.changes_pull_draft), draft.draft, tag = "pull-draft") { draft.draft = it } }
        }
    }
}
