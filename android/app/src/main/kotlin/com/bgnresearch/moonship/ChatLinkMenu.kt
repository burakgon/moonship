package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Failure
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Whether one of a chat's steps changed the file at a whole [path]; [folder]: where the conversation is. */
internal fun changedHere(items: List<ChatItem>, path: String, folder: String): Boolean =
    items.any { it.kind == "step" && it.json.optString("verb") == "edit" && it.state != "refused" && filesOf(it).any { one -> ChatLink(one, null).whole(folder) == path } }

/** What a finger held on a file or on a link in the words offers: the ways to open it, and to take it along. On every other word it marks. */
@Composable
internal fun BoxScope.HeldLinkMenu(marking: ChatMarking, room: ChatRoom, session: Session, state: WorkspaceState, link: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val held = marking.link
    val host = room.host
    MenuAt(held?.at, { marking.link = null }) {
        val target = held?.target ?: return@MenuAt
        fun taken(done: Boolean, says: Int) { host.notice = if (done) says else R.string.failure_overflow }
        val file = if (webLink(target)) null else ChatLink.of(target)
        if (file != null) {
            val folder = room.folder(session)
            val whole = file.whole(folder)
            val place = session.repositories.place(file.path, session.workspaceFolder, folder)
            group(visibleText(whole), quiet = true) {
                if (place != null) item(t(R.string.open), G.File, "link-open") { link(target) }
                if (place != null && changedHere(room.items, whole, folder)) item(t(R.string.held_changes), G.GitCompareArrows, "link-changes") {
                    state.fleet.open(ReviewPage(session, focus = place.second, repository = place.first))
                }
                item(t(R.string.held_path), G.Copy, "link-copy") { taken(context.copies(whole), R.string.copied) }
                if (host.canUseFiles) item(t(R.string.held_share), G.Share2, "link-share") {
                    scope.launch { host.sharesFile(context, whole)?.let { host.notice = it } }
                }
            }
        } else group(visibleText(webHost(target) ?: target), quiet = true) {
            if (leadsOut(target)) item(t(R.string.open), G.ArrowUpRight, "link-open") { link(target) }
            item(t(R.string.held_link), G.Copy, "link-copy") { taken(context.copies(target), R.string.copied) }
            if (webLink(target)) item(t(R.string.held_share), G.Share2, "link-share") { if (!context.share(target)) host.notice = R.string.failure_overflow }
        }
    }
}

private fun webHost(link: String): String? = if (!webLink(link)) null else try { java.net.URI(link).host } catch (_: java.net.URISyntaxException) { null }

/** Brings a file of the computer and hands it to an app that the person chooses. What went wrong, where it did. */
internal suspend fun Computer.sharesFile(context: Context, path: String): Int? = try {
    val way = path.removePrefix("~/")
    val from = files()
    val entry = from.list(way.substringBeforeLast('/', ".").ifEmpty { "/" }).files.firstOrNull { it.name == way.substringAfterLast('/') } ?: throw LinkException(Failure.NotFound)
    if (!entry.regular) throw LinkException(Failure.CannotRead)
    SharedDocument.download(context, from, entry) {}.use { it.present(context, share = true) }
    null
} catch (cancelled: CancellationException) { throw cancelled } catch (error: Exception) { error.failure().message() }
