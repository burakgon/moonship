package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.FOOT_FADE
import com.bgnresearch.moonship.kit.MainAction
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.PageFoot
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PageMenu
import com.bgnresearch.moonship.kit.PlaceState
import com.bgnresearch.moonship.kit.PlaceWords
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.inPage

/** What a hook of the repository printed as it refused a commit, with the agent that is to mend it as the page's one action. Of several repositories it
 * is the one with the id [repository], whichever is chosen by then. */
internal class HookPage(val from: ChangesPage, private val repository: String? = null) : TaskPanel() {
    val host get() = from.host
    override val subject get() = listOf("hook", from.session, repository)
    val book: ChangesBook get() = repository?.let(host.ships::book) ?: from.book

    /** Puts what the hook said, and the commit it refused, into the field of the workspace's agent. */
    fun hand(fleet: Fleet) {
        val book = book
        val item = book.item ?: return
        val refusal = book.refusal ?: return
        if (book.ready) handToAgent(fleet, host, item, book.about(refusal.words(Conflict.plain(book.ship?.branch.orEmpty()))))
    }
}

@Composable
internal fun HookScreen(fleet: Fleet, page: HookPage) {
    val host = page.host
    val book = page.book
    val refusal = book.refusal
    val context = LocalContext.current
    Column(Modifier.fillMaxSize().testTag("hook")) {
        PageHead(t(R.string.changes_output), subtitle = book.name, back = { fleet.back() }) {
            if (refusal != null) PageMenu("hook-more") { group { item(t(R.string.changes_copy_log), G.Copy, "hook-copy") { context.copy(refusal.output) } } }
        }
        // Another commit was made meanwhile.
        if (refusal == null) return@Column PlaceState(PlaceState.Empty, "", Modifier.weight(1f), "hook-place", failed = "",
            empty = PlaceWords(t(R.string.changes_output_empty), icon = G.FileText))
        PrintedText(refusal.output, Modifier.weight(1f).testTag("hook-output"))
        val away = lasting(!host.interactive, host)
        PageFoot(line = if (away) null else book.result?.let { said(it) }, tag = "hook") {
            if (away) ConnectionLine(fleet, host)
            MainAction(t(R.string.changes_hand_hook), tag = "refusal-hand", enabled = book.ready && book.item != null) { page.hand(fleet) }
        }
    }
}

/** What a program printed, a line at a time, its end in sight first: that is where it says what went wrong. */
@Composable
private fun PrintedText(text: String, modifier: Modifier) {
    val lines = remember(text) { text.takeLast(PRINTED).trim('\n', '\r').lines().map { visibleText(it.take(LINE).replace("\t", "    ")).ifEmpty { " " } } }
    LazyColumn(modifier.fillMaxWidth(), rememberLazyListState(lines.lastIndex.coerceAtLeast(0)),
        contentPadding = PaddingValues(start = Measure.margin, top = 4.dp, end = Measure.margin, bottom = FOOT_FADE), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        items(lines) { Text(it, Modifier.inPage(), color = ink.text, style = Type.code.copy(fontSize = 12.sp, lineHeight = 16.sp)) }
    }
}

private const val PRINTED = 200_000
private const val LINE = 2_000
