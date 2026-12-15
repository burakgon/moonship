package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.AgentMessage
import com.bgnresearch.moonship.bridge.Shell
import com.bgnresearch.moonship.bridge.Turn

internal data class FileMention(val start: Int, val end: Int, val query: String)

/** Only a standalone @ token at the caret opens the project's filename
 * catalog. No file content is read and an email address stays ordinary text. */
internal fun AgentDraft.mention(): FileMention? {
    val cursor = input.selection
    if (!cursor.collapsed || input.composition != null || cursor.end == 0) return null
    val value = text
    val end = cursor.end
    if (value.getOrNull(end)?.isWhitespace() == false) return null
    val start = value.lastIndexOf('@', end - 1)
    if (start == -1 || value.getOrNull(start - 1)?.isWhitespace() == false) return null
    val query = value.substring(start + 1, end)
    if (query.length > 4096 || query.any(Char::isWhitespace)) return null
    return FileMention(start, end, query)
}

internal fun AgentDraft.insert(mention: FileMention, path: String, address: Turn?): Int? {
    if (!editable || stale(address) || mention() != mention || !path.startsWith('/') || !Shell.safe(path))
        return R.string.target_changed
    val reference = FileReference(path)
    val spacer = if (mention.end == text.length) " " else ""
    val replacement = reference.quoted + spacer
    val value = text.replaceRange(mention.start, mention.end, replacement)
    if (value.toByteArray().size > AgentMessage.MAX_BYTES) return R.string.attach_long
    change(value, address)
    input.edit { selection = TextRange(mention.start + replacement.length) }
    references.add(reference)
    return null
}

@Composable
internal fun ProjectMentions(page: AgentPage) {
    val draft = page.draft
    val token = draft.mention() ?: return
    val address = page.address
    val session = (if (page.isNew) page.parent else page.shown) ?: return
    if (!session.canFindFiles || page.sourceChanged) return
    val host = session.host
    val files = remember(session, host.connectionId, session.facts.folder, host.projects.active?.branch) {
        ProjectFilesPage(session)
    }
    DisposableEffect(files) { onDispose { files.close() } }
    LaunchedEffect(files, token.query) { files.query.setTextAndPlaceCursorAtEnd(token.query) }
    val listing = files.catalog
    val hits = files.hits
    val root = listing?.root
    if (files.message != null || root != null && root != session.workspaceFolder) return
    if (files.busy || files.searching || root == null || hits?.query != token.query) {
        LinearProgressIndicator(Modifier.fillMaxWidth())
        return
    }
    val paths = remember(hits) { hits.paths.asSequence().filter(Shell::safe).take(8).toList() }
    if (paths.isEmpty() || !Shell.safe(root)) return
    LazyRow(Modifier.fillMaxWidth().testTag("project-mentions"), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        items(paths, key = { it }) { path ->
            Row(Modifier.heightIn(min = 48.dp).clip(RoundedCornerShape(10.dp))
                .background(ink.tint.copy(alpha = .09f)).testTag("mention-$path")
                .clickable(enabled = page.ready && files.canChoose, role = Role.Button) {
                    if (page.ready && page.draft === draft && page.address == address && !page.sourceChanged &&
                        session.canFindFiles && files.canChoose && files.catalog === listing && files.hits === hits
                    ) page.problem = draft.insert(token, root.trimEnd('/') + "/" + path, address)
                }.padding(horizontal = 10.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                Glyph(G.File, tint = ink.tint, size = 16.dp)
                Column(Modifier.widthIn(max = 210.dp)) {
                    Text(path.substringAfterLast('/'), fontSize = 14.sp, lineHeight = 18.sp, maxLines = 1,
                        overflow = TextOverflow.MiddleEllipsis)
                    Text(path.substringBeforeLast('/', "."), color = ink.muted, fontSize = 12.sp, lineHeight = 16.sp,
                        maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                }
            }
        }
    }
}
