package com.bgnresearch.moonship

import android.os.SystemClock
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.onFocusChanged
import com.bgnresearch.moonship.ChangesBook.After
import com.bgnresearch.moonship.ChangesBook.Step
import com.bgnresearch.moonship.ChangesBook.Writing
import com.bgnresearch.moonship.bridge.ShipStatus
import com.bgnresearch.moonship.kit.FootChip
import com.bgnresearch.moonship.kit.FootField
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.fieldKeyboard

/** Whether anything stands at the foot of Changes. [away]: its computer has not been reached for a moment. */
internal fun ChangesPage.hasFoot(away: Boolean): Boolean =
    away || book.doing != null || book.field != null || next(book) != null || commitsStaged || footLine(book, typing = false) != null

private fun next(book: ChangesBook) = book.ship?.let(ChangesSteps::main)

/** The foot of Changes: the main action by where the branch stands, the message field in its place while a commit is written, and one line for
 * what the last step said or why the action cannot be taken now. [take] does what the action says. [aside]: in the column at the end of the work,
 * where Back is the session's own unless the message is what is being written. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ChangesFoot(fleet: Fleet, page: ChangesPage, away: Boolean, aside: Boolean, take: (MainStep) -> Unit) {
    val book = page.book
    val ship = book.ship
    val next = next(book)
    val field = book.field
    val doing = book.doing
    val focus = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    val typing = focused && WindowInsets.isImeVisible
    // The field takes the keyboard as it is opened, and not again where the page around it is only drawn anew.
    var asked by rememberSaveable(book) { mutableIntStateOf(book.asksKeyboard) }
    val keyboard = fieldKeyboard()
    LaunchedEffect(book, book.asksKeyboard) {
        if (asked == book.asksKeyboard) return@LaunchedEffect
        asked = book.asksKeyboard
        if (book.field != null) keyboard.to(focus)
    }
    BackHandler(field != null && book.step == null && (!aside || focused)) { book.stopWriting() }
    // What comes next can change by itself, as when an agent commits: a press on words that only just came is not meant.
    val since = remember(next?.step, doing == null, field == null) { SystemClock.elapsedRealtime() }
    val line = if (away && book.step == null) null else footLine(book, typing)
    PageFoot(line = line?.let { said(it) }, tag = "changes", holds = field != null,
        undo = if (line == null || line != book.result || book.stash == null) null else ({ book.undoDiscard() })) {
        if (away) ConnectionLine(fleet, page.host)
        when {
            doing != null -> MainAction(said(doing), tag = "next-step", busy = true) {}
            field != null -> Message(book, field, typing, focus) { focused = it }
            next != null && ship != null -> {
                val taken = book.choice.taken.size
                val able = next.ready && book.ready && (next.step != MainStep.Commit || taken > 0)
                MainAction(said(ChangesSteps.title(next.step, ship, taken)), tag = "next-step", busy = book.step == Step.Preparing, enabled = able) {
                    if (SystemClock.elapsedRealtime() - since >= SETTLED) take(next.step)
                }
            }
            page.commitsStaged -> MainAction(t(R.string.changes_commit_staged), tag = "review-commit", busy = page.busy, enabled = book.ready) { page.commitStaged(fleet) }
        }
    }
}

/** The message of the commit that is made, or of the last one while that is amended. The way back to the page's other steps is there once the
 * keyboard is down: what was written waits for the next time. */
@Composable
private fun Message(book: ChangesBook, field: Writing, typing: Boolean, focus: FocusRequester, told: (Boolean) -> Unit) {
    val amends = field == Writing.Amend
    val taken = book.choice.taken.size
    val name = when {
        amends -> Say.of(R.string.changes_amend_now)
        book.after == After.Push -> Say.of(R.string.changes_commit_push_now)
        book.after == After.Open -> Say.of(R.string.changes_commit_push_open_now)
        else -> Say.some(R.plurals.changes_commit_now, taken)
    }
    // The keyboard goes with the field, and what was told of it with both.
    DisposableEffect(Unit) { onDispose { told(false) } }
    FootField((if (amends) book.amended else book.message).field, t(R.string.foot_message), G.Check, said(name), { if (amends) book.amend() else book.commit() },
        Modifier.onFocusChanged { told(it.hasFocus) }, tag = "commit", ready = book.ready && book.step == null && (amends || taken > 0), focus = focus,
        chips = if (typing) null else ({ FootChip(t(R.string.cancel), G.X, tag = "commit-cancel") { book.stopWriting() } }))
}

/** The one quiet line at the foot: what the last step said, what goes with the commit that is written, or why the next step cannot be taken now. */
internal fun footLine(book: ChangesBook, typing: Boolean): Say? = when {
    book.slow -> Say.of(R.string.changes_still)
    // The main action says it.
    book.doing != null -> null
    book.result != null -> book.result
    book.field != null -> about(book, typing)
    else -> book.ship?.let { why(book, it) }
}

/** What goes with the commit that is written; while the keyboard is up only what keeps it from being made. */
private fun about(book: ChangesBook, typing: Boolean): Say? {
    val taken = book.choice.taken.size
    if (book.field == Writing.Commit) return when {
        taken == 0 -> Say.of(R.string.changes_choose)
        typing -> null
        book.hooks -> Say.of(R.string.changes_hooks_run)
        book.signed -> Say.of(R.string.changes_signed)
        else -> null
    }
    val on = book.amending?.on ?: return null
    return when {
        on.isNotEmpty() -> Say.of(R.string.changes_amend_there, visibleText(Conflict.plain(on)))
        taken == 0 -> Say.of(R.string.changes_amend_words)
        else -> Say.some(R.plurals.changes_amend_files, taken)
    }
}

/** What the next step is about, or why it cannot be taken now. */
private fun why(book: ChangesBook, ship: ShipStatus): Say? {
    val next = ChangesSteps.main(ship)
    val ready = next?.ready == true
    val said = if (ready) ship.why else ship.about
    return when {
        // A row over the files says it.
        ChangesSteps.waits(ship) && ship.paused == null -> null
        next?.step == MainStep.Commit && ready -> if (book.choice.taken.isEmpty()) Say.of(R.string.changes_choose) else null
        next?.step == MainStep.Hand -> null
        !ready && book.asksGitHub && !ship.checked -> Say.of(R.string.changes_asks_github)
        // Of a folder outside Git the page itself says it.
        said.isEmpty() || !ship.git -> null
        else -> Say.theirs(said)
    }
}

/** A press this soon after its words came was meant for what stood there before. */
private const val SETTLED = 350L
