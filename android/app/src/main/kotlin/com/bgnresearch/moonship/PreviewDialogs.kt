package com.bgnresearch.moonship

import android.text.format.Formatter
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

@Composable
internal fun PreviewDialogs(fleet: Fleet, page: PreviewPage, clip: @Composable () -> Unit = {}) {
    val context = LocalContext.current
    val target = page.destination
    val profile = target.profile
    page.review?.let { item ->
        val upload = item.upload
        val title = if (upload) R.string.file_upload_private else R.string.media_confirm
        Sheet(t(title), page::dismiss) {
            if (upload) Group {
                Detail(if (profile.own) t(R.string.attach_destination, profile.name, profile.endpoint.user) else t(R.string.net_upload_to, profile.name),
                    subtitle = if (profile.own) profile.endpoint.authority else target.host.through(), icon = profile.device.sign)
            }
            CopyText(t(if (upload) R.string.media_upload_info else R.string.media_review_info))
            if (item.file.image != null) {
                Image(item.file.image.asImageBitmap(), t(R.string.markup_image),
                    Modifier.fillMaxWidth().heightIn(max = 300.dp).testTag("media-image"))
            } else clip()
            CopyText(item.file.name + " · " + Formatter.formatFileSize(context, item.file.size))
            if (!upload && item.note.isNotBlank()) SelectionContainer { Text(item.note) }
            if (upload && !target.upload) ErrorNote(t(R.string.target_changed))
            page.problem?.let { ErrorNote(t(it)) }
            if (page.busy && upload && item.file.size > 0) {
                LinearProgressIndicator({ page.transferred.toFloat() / item.file.size }, Modifier.fillMaxWidth())
            }
            Action(t(if (upload) R.string.file_upload else R.string.share), Modifier.testTag("media-confirm"),
                if (upload) G.Upload else G.Share2, enabled = !upload || target.upload, busy = page.busy) {
                if (upload) page.upload(item) else page.share(context, item)
            }
        }
    }
    page.receipt?.let { result ->
        Sheet(t(R.string.media_upload_done), page::dismiss) {
            CopyText(target.host.where())
            SelectionContainer { Text(result.reference.path) }
            page.problem?.let { ErrorNote(t(it)) }
            Group {
                Detail(t(R.string.media_copy_path), Modifier.testTag("media-copy"), icon = G.Copy) {
                    context.copy(result.reference.path)
                    page.dismiss()
                    fleet.notice = R.string.copied
                }
                val agent = target.agent
                if (agent != null) {
                    Rule()
                    Detail(t(R.string.inspect_transfer), Modifier.testTag("media-draft"), agent.label, G.Bot,
                        enabled = agent.valid) { page.addToDraft(fleet, result) }
                }
                target.terminal?.let { terminal ->
                    Rule()
                    Detail(t(R.string.file_insert), Modifier.testTag("media-insert"),
                        t(R.string.media_insert_note, terminal.id), G.SquareTerminal,
                        enabled = target.canInsert) { page.paste(fleet, result) }
                }
            }
            Action(t(R.string.done), Modifier.align(Alignment.CenterHorizontally), secondary = true, onClick = page::dismiss)
        }
    }
}
