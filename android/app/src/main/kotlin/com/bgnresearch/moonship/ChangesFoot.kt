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
import androidx.compose.runtime.key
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
import com.bgnresearch.moonship.kit.FootLine
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.fieldKeyboard

/** Whether anything stands at the foot of Changes. [away]: its computer has not been reached for a moment. */
internal fun ChangesPage.hasFoot(away: Boolean): Boolean {
    val several = several
    return away || book.doing != null || book.field != null || next(book) != null || commitsStaged || footLine(book, typing = false, several) != null ||
        several != null && (several.round != null || several.field != null || several.undos.isNotEmpty())
}

private fun next(book: ChangesBook) = book.ship?.let(ChangesSteps::main)

/** The foot of Changes: the main action by where the branch stands, the message field in its place while a commit is written, and one line for
 * what the last step said or why the action cannot be taken now. [take] does what the action says. [aside]: in the column at the end of the work,
 * where Back is the session's own unless the message is what is being written. [away] says that the computer has not been reached for a moment, and
 * [staged] is the action of one that takes no step of Changes. Of [several] repositories it is the chosen one's and says its name; one message to
 * more of them has a field of its own. */
@Composable
internal fun ChangesFoot(book: ChangesBook, several: Repositories?, aside: Boolean, away: (@Composable () -> Unit)?, staged: (@Composable () -> Unit)?,
    take: (MainStep, ChangesBook) -> Unit) {
    val focus = remember { FocusRequester() }
    TakesKeyboard(book, book.asksKeyboard, focus) { book.field != null }
    if (several != null) TakesKeyboard(several, several.asksKeyboard, focus) { several.field != null }
    val together = several?.field
    if (several != null && together != null) TogetherFoot(several, together, aside, away, focus)
    // Another one's words and keyboard are not this one's.
    else key(book) { OneFoot(book, several, aside, away, staged, focus) { take(it, book) } }
}

/** The field takes the keyboard as it is opened, and not again where the page around it is only drawn anew. [asks] counts up each time. */
@Composable
private fun TakesKeyboard(of: Any, asks: Int, focus: FocusRequester, there: () -> Boolean) {
    var asked by rememberSaveable(of) { mutableIntStateOf(asks) }
    val keyboard = fieldKeyboard()
    LaunchedEffect(of, asks) {
        if (asked == asks) return@LaunchedEffect
        asked = asks
        if (there()) keyboard.to(focus)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun OneFoot(book: ChangesBook, several: Repositories?, aside: Boolean, away: (@Composable () -> Unit)?, staged: (@Composable () -> Unit)?, focus: FocusRequester,
    take: (MainStep) -> Unit) {
    val ship = book.ship
    val next = next(book)
    val field = book.field
    val doing = several?.round?.said ?: book.doing
    var focused by remember { mutableStateOf(false) }
    val typing = focused && WindowInsets.isImeVisible
    BackHandler(field != null && book.step == null && (!aside || focused)) { book.stopWriting() }
    // What comes next can change by itself, as when an agent commits: a press on words that only just came is not meant.
    val since = remember(next?.step, doing == null, field == null) { SystemClock.elapsedRealtime() }
    val line = if (away != null && book.step == null) null else footLine(book, typing, several)
    PageFoot(line = line?.let { said(it) }, tag = "changes", holds = field != null,
        undo = if (line == null || line != book.result || book.stash == null) null else ({ book.undoDiscard() })) {
        away?.invoke()
        if (several != null) for ((name, other) in several.undos)
            FootLine(said(RepositoryWords.of(name, other.result ?: Say.of(R.string.changes_discarding))), tag = "changes-$name") { other.undoDiscard() }
        when {
            doing != null -> MainAction(said(doing), tag = "next-step", busy = true) {}
            field != null -> Message(book, field, typing, focus, takes = { several?.takes(book.id) != false }) { focused = it }
            next != null && ship != null -> {
                val taken = book.choice.taken.size
                val able = next.ready && book.ready && (next.step != MainStep.Commit || taken > 0)
                MainAction(said(ChangesSteps.title(next.step, ship, taken, book.short)), tag = "next-step", busy = book.step == Step.Preparing, enabled = able) {
                    if (SystemClock.elapsedRealtime() - since >= SETTLED) take(next.step)
                }
            }
            else -> staged?.invoke()
        }
    }
}

/** The line over the field for one message to several repositories: which they are and how many files go in, as the button in the field has no name in
 * sight. After one refused what was said of that stands over those that are left. */
internal fun togetherLine(several: Repositories, step: Repositories.Together): Say {
    val which = Say.all(RepositoryWords.together(step.names), " · ", Say.some(R.plurals.file_count, step.files))
    val said = several.said
    return when {
        said != null -> Say.all(said, "\n", which)
        several.message.text.isEmpty() -> Say.all(which, "\n", Say.of(R.string.repository_own_words))
        else -> which
    }
}

/** One message to several repositories. Left empty it is no less a step: each gets a message of its own. After one refused it stays for those that
 * are left. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TogetherFoot(several: Repositories, step: Repositories.Together, aside: Boolean, away: (@Composable () -> Unit)?, focus: FocusRequester) {
    var focused by remember { mutableStateOf(false) }
    val typing = focused && WindowInsets.isImeVisible
    BackHandler(!aside || focused) { several.stopWriting() }
    DisposableEffect(Unit) { onDispose { focused = false } }
    PageFoot(line = said(togetherLine(several, step)), tag = "changes", holds = true) {
        away?.invoke()
        FootField(several.message.field, t(R.string.foot_message), G.Check, said(Say.some(R.plurals.changes_commit_now, step.files).within(RepositoryWords.together(step.names, title = true))),
            { several.commit() }, Modifier.onFocusChanged { focused = it.hasFocus }, tag = "commit", ready = several.ready && several.isRead(step), focus = focus,
            takesNothing = true, chips = if (typing) null else ({ FootChip(t(R.string.cancel), G.X, tag = "commit-cancel") { several.stopWriting() } }))
    }
}

/** The message of the commit that is made, or of the last one while that is amended. The way back to the page's other steps is there once the
 * keyboard is down: what was written waits for the next time. [takes]: the button is for the one whose name it has. */
@Composable
private fun Message(book: ChangesBook, field: Writing, typing: Boolean, focus: FocusRequester, takes: () -> Boolean, told: (Boolean) -> Unit) {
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
    FootField((if (amends) book.amended else book.message).field, t(R.string.foot_message), G.Check, said(name.within(book.name)),
        { if (takes()) if (amends) book.amend() else book.commit() },
        Modifier.onFocusChanged { told(it.hasFocus) }, tag = "commit", ready = book.ready && book.step == null && (amends || taken > 0), focus = focus,
        chips = if (typing) null else ({ FootChip(t(R.string.cancel), G.X, tag = "commit-cancel") { book.stopWriting() } }))
}

/** The one quiet line at the foot: what the last step said, what goes with the commit that is written, or why the next step cannot be taken now. */
internal fun footLine(book: ChangesBook, typing: Boolean, several: Repositories? = null): Say? = when {
    (several?.round?.at?.let(several::book) ?: book).slow -> Say.of(R.string.changes_still)
    // The main action says it.
    book.doing != null || several?.round != null -> null
    several?.said != null -> several.said
    book.result != null -> book.result
    book.field != null -> about(book, typing)
    else -> book.ship?.let { why(book, it, several) }
}

/** What goes with the commit that is written. Of several repositories it says first which one it is for: the round button in the field has no name
 * on it. */
private fun about(book: ChangesBook, typing: Boolean): Say? {
    val note = note(book, typing)
    val name = book.name ?: return note
    val files = if (book.field == Writing.Commit) book.choice.taken.size else 0
    val which = if (files > 0) Say.all(name, " · ", Say.some(R.plurals.file_count, files)) else Say.name(name)
    return if (note == null) which else Say.all(which, "\n", note)
}

/** While the keyboard is up only what keeps it from being made. */
private fun note(book: ChangesBook, typing: Boolean): Say? {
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
private fun why(book: ChangesBook, ship: ShipStatus, several: Repositories?): Say? {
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
        several != null -> several.rest(said)
        else -> Say.theirs(said)
    }
}

/** A press this soon after its words came was meant for what stood there before. */
private const val SETTLED = 350L
