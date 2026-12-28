package com.bgnresearch.moonship

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Type
import java.security.MessageDigest

/** A page that stands in an answer as code, and the place of its answer where it can be seen. */
internal class CodePage(val page: VisualPage, val seat: PageSeat, val pages: ChatPages) {
    /** The name that how high it is stays under. */
    val file get() = page.stamp
}

/** Whether code is a whole page and no part of one: it can be looked at as it is. */
internal fun isPage(block: MdBlock.Code): Boolean {
    if (block.open || block.text.length > PAGE_LONGEST) return false
    val begins = block.text.trimStart().take(20).lowercase()
    return begins.startsWith("<!doctype html") || begins.startsWith("<html")
}

/** Sealed: no script of it runs, and nothing is loaded for it. */
internal fun sealedPage(html: String): VisualPage {
    val stamp = MessageDigest.getInstance("SHA-256").digest(html.toByteArray()).take(12).joinToString("") { "%02x".format(it) }
    return VisualPage("code-$stamp", html, runs = false, sealed = true)
}

/** The page that a block of code is, in an answer of a conversation; none elsewhere, or where it is none. */
@Composable
internal fun codePage(block: MdBlock.Code, spot: ChatSpot?): CodePage? {
    val pages = LocalPages.current
    val answer = LocalPageAnswer.current
    val page = remember(block) { if (isPage(block)) sealedPage(block.text.trimStart()) else null }
    if (pages == null || answer == null || page == null) return null
    return remember(pages, answer.id, spot?.let { "${it.row} ${it.path}" }, page) { CodePage(page, pages.shelf.seat("${answer.id} ${spot?.path}", -1, page.stamp), pages) }
}

/** How the page looks, in the place of its code. */
@Composable
internal fun CodePreview(one: CodePage) {
    val inside = Modifier.fillMaxWidth().padding(start = 14.dp, end = 14.dp, bottom = 13.dp)
    when {
        one.pages.able == false -> Text(t(R.string.web_missing), inside, color = ink.muted, style = Type.second)
        one.seat.stopped -> PageCard(ChatVisual(one.file, ""), t(R.string.page_stopped), inside, button = t(R.string.chat_try_again)) { one.pages.again(one.seat) }
        else -> Box(inside.testTag("code-page")) { PageItself(one.pages, one.file, one.page, one.seat) }
    }
}

/** The longest text that is shown as a page, in signs. */
private const val PAGE_LONGEST = 1 shl 20
