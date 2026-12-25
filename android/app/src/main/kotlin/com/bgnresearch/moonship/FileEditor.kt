package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.RemoteRevision

@Composable
internal fun PreviewScreen(fleet: Fleet, page: FileBrowser, preview: FilePreview, expanded: Boolean, back: () -> Unit) {
    val context = LocalContext.current
    val file = preview.entry
    val body = preview.lines
    val bitmap = preview.image
    fun open(share: Boolean) {
        try { preview.document.present(context, share) } catch (_: Exception) {
            page.host.notice = R.string.file_unsupported_open
        }
    }

    Column(Modifier.fillMaxSize()) {
        Top(file.name, byteSize(file.size), {
            Tool(if (expanded) G.X else G.ArrowLeft, t(R.string.close), enabled = !page.busy, onClick = back)
        }) {
            if ((file.size ?: Long.MAX_VALUE) <= RemoteRevision.LIMIT) {
                Tool(G.Pencil, t(R.string.file_edit), Modifier.testTag("preview-edit"), enabled = page.online && !page.busy) {
                    page.edit(fleet, file)
                }
            }
            Tool(G.Download, t(R.string.file_download), enabled = !page.busy) { page.prepareExport(preview.document) }
            Tool(G.Share2, t(R.string.share), enabled = !page.busy) { open(true) }
        }
        if (!expanded) {
            ErrorNote(page.problem?.let { t(it) })
            if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        }
        when {
            body != null -> SelectionContainer(Modifier.weight(1f)) {
                LazyColumn(Modifier.fillMaxSize().background(ink.layer), contentPadding = PaddingValues(14.dp)) {
                    items(body.size) { index ->
                        Text(body[index].ifEmpty { " " }, fontFamily = FontFamily.Monospace,
                            lineHeight = 20.sp, fontSize = 14.sp)
                    }
                }
            }
            bitmap != null -> ZoomPicture(bitmap, file.name, Modifier.weight(1f).fillMaxWidth()) {
                picture({ preview.document.copy(context) }, { open(true) })
            }
            else -> Column(Modifier.weight(1f).fillMaxWidth().padding(28.dp),
                verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
                Glyph(G.File, size = 42.dp)
                Spacer(Modifier.height(14.dp))
                CopyText(t(R.string.file_no_preview))
            }
        }
        TextButton(onClick = { open(false) }, modifier = Modifier.align(Alignment.CenterHorizontally)) {
            Glyph(G.ExternalLink, size = 18.dp)
            Spacer(Modifier.width(8.dp))
            Text(t(R.string.file_external))
        }
    }
}
