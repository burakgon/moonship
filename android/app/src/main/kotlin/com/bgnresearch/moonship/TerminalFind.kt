package com.bgnresearch.moonship

import android.view.KeyEvent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.input.key.onPreviewKeyEvent
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Position
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Request
import com.bgnresearch.moonship.kit.FindField
import com.bgnresearch.moonship.kit.Found
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.terminal.TerminalMatch
import com.bgnresearch.moonship.terminal.TerminalPosition
import kotlin.coroutines.resume
import kotlin.math.sign
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.suspendCancellableCoroutine

/** What is looked for in a Terminal: the words, and which of the places where they stand is in front. It belongs to its session, so that
 * another tab has its keys meanwhile, and it is there as it was after a fold. */
internal class TerminalFind {
    val words = TextFieldState()
    /** What the search is for. A copied line brings its break, which no row of a Terminal holds. */
    val query get() = words.text.toString().trim('\n', '\r').take(8192)
    private var match by mutableStateOf<TerminalMatch?>(null)
    /** What [match] was found for. A Terminal of another width has other rows. */
    private var found by mutableStateOf<Sought?>(null)
    /** There was no answer, and it is asked again. */
    private var waits by mutableStateOf(false)
    /** How many places further it has yet to go: up, to the older ones, below 0. */
    private val ahead = MutableStateFlow(0)
    /** How often the screen got another size under it, and forgot what was marked. */
    var turns by mutableIntStateOf(0)
        private set

    private data class Sought(val query: String, val columns: Int)

    /** Which place is in front, counted from the newest, and of how many. Null while they are looked for. */
    val at: Found? get() = if (waits || found?.query != query) null else match?.let { Found(it.index, it.total) } ?: Found(0, 0)

    /** Quick presses are gone through one after the other. A key that is held does not go on for long after it. */
    fun step(by: Int) = ahead.update { (it + by).coerceIn(-3, 3) }

    fun resized() { turns++ }

    /** Looks for [query] in a Terminal of so many [columns], and goes on from place to place for as long as its field is there. [next] looks
     * from a place on, or from the end; [mark] marks what was found and brings it in sight, or marks it again where it stood on a screen that
     * was made anew; [failed] is told once why there is no answer. */
    suspend fun seek(query: String, columns: Int, failed: (Exception) -> Unit, mark: (TerminalMatch?, Boolean) -> Unit,
        next: suspend (TerminalMatch?, Boolean) -> TerminalMatch?) {
        suspend fun look(from: TerminalMatch?, backwards: Boolean): TerminalMatch? {
            while (true) {
                try {
                    return next(from, backwards).also { waits = false }
                } catch (left: CancellationException) {
                    throw left
                } catch (failure: Exception) {
                    if (!waits) failed(failure)
                    waits = true
                }
                delay(2_000)
            }
        }
        val sought = Sought(query, columns)
        if (found == sought) {
            waits = false
            mark(match, false)
        } else {
            ahead.value = 0
            if (query.isNotEmpty()) {
                // Not for every letter of a word that is being typed.
                delay(160)
                found = null
                match = look(null, true)
            } else {
                waits = false
                match = null
            }
            found = sought
            mark(match, true)
        }
        while (true) {
            val by = ahead.first { it != 0 }.sign
            match = look(match, by < 0)
            // Taken off once it is there: a screen that is made anew meanwhile begins this anew.
            ahead.update { it - by }
            mark(match, true)
        }
    }
}

/** The place where [query] stands next to [from], or the outermost one of the other end where none follows. A program on a screen of its own
 * (vim, less) keeps the history behind it out of reach: then only what it shows is looked through. */
private suspend fun Session.find(query: String, from: TerminalMatch?, backwards: Boolean): TerminalMatch? {
    val live = screen?.takeUnless { it.isClosed } ?: throw LinkException(Failure.Offline)
    val least = if (live.alternate) live.first else 0
    val edge = TerminalPosition(if (backwards) Long.MAX_VALUE else least, 0)
    val start = from?.first?.let { if (backwards) it else it.copy(col = it.col + 1) } ?: edge
    for (point in listOf(start, edge).distinct()) {
        val hit = if (raw) {
            suspendCancellableCoroutine { answer ->
                val search = live.find(query, point, backwards) { answer.resume(it) }
                answer.invokeOnCancellation { search.close() }
            }
        } else {
            val place = Position(if (point.row == Long.MAX_VALUE) -1 else point.row, point.col)
            (host.request(Request.find(id, query, place, backwards)) as? Reply.Match)?.hit?.let {
                TerminalMatch(TerminalPosition(it.first.row, it.first.column), TerminalPosition(it.last.row, it.last.column), it.index, it.total)
            }
        }
        if (hit != null && hit.first.row >= least) return hit
    }
    return null
}

/** Find in a Terminal, in the place of its keys: the words, which place of how many is in front, the one before and the one after, and the way
 * out. The row is as high as the keys', so that the program keeps its size. In Full Screen it lies [over] the work. */
@Composable
internal fun FindRow(state: WorkspaceState, session: Session, find: TerminalFind, over: Boolean) {
    val focus = remember { FocusRequester() }
    KeyboardAsked(session, focus)
    val screen = session.screen
    val query = find.query
    LaunchedEffect(session, find, screen, query, find.turns) {
        val columns = screen?.takeUnless { it.isClosed }?.columns ?: return@LaunchedEffect
        find.seek(query, columns, failed = {
            // Without the computer the line over the row says so.
            if (session.host.interactive) session.host.notice = it.failure().message()
        }, mark = { match, shows ->
            val view = session.view
            if (shows && match != null) view?.showMatch(match) else view?.match = match
        }) { from, backwards -> session.find(query, from, backwards) }
    }
    fun keyed(key: KeyEvent): Boolean {
        if (state.tabShortcut(key, inField = true)) return true
        // The keys that opened it put it away again.
        if (key.keyCode != KeyEvent.KEYCODE_F || !key.isMetaPressed && !(key.isCtrlPressed && key.isShiftPressed)) return false
        if (key.action == KeyEvent.ACTION_DOWN && key.repeatCount == 0) session.closeFind()
        return true
    }
    Box((if (over) Modifier.overWords() else Modifier).fillMaxWidth().height(Measure.foot).onPreviewKeyEvent { keyed(it.nativeKeyEvent) },
        contentAlignment = Alignment.Center) {
        FindField(find.words, t(R.string.space_find), find.at, find::step, session::closeFind,
            Modifier.widthIn(max = Measure.page).padding(horizontal = Measure.margin), tag = "terminal-find", upwards = true, focus = focus)
    }
}
