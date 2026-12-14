package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.*
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException

internal class MarkupDraft(val image: Bitmap, host: Computer) {
    val size = Dimensions(image.width, image.height)
    val destination = PreviewTarget(host)
    val marks = Marks()
    val note = TextFieldState()
    var tool by mutableStateOf(MarkTool.Pen)
    var color by mutableStateOf(MarkColor.Red)
    var drawing by mutableStateOf(false)
        private set
    var checkCover by mutableStateOf(false)
    var revision by mutableIntStateOf(0)
        private set
    var strokes by mutableIntStateOf(0)
        private set
    val changed get() = marks.committed.isNotEmpty() || note.text.isNotEmpty() || drawing

    fun begin(x: Float, y: Float) {
        if (drawing || checkCover || marks.full) return
        marks.begin(tool, color, x, y)
        drawing = true
        strokes++
    }

    fun move(x: Float, y: Float) {
        if (!drawing) return
        marks.move(x, y)
        strokes++
    }

    fun finish(interrupted: Boolean = false) {
        if (!drawing) return
        if (marks.finish(interrupted)) checkCover = true
        drawing = false
        revision++
    }

    fun undo() { if (!drawing && !checkCover) { marks.undo(); revision++ } }
    fun redo() { if (!drawing && !checkCover) { marks.redo(); revision++ } }
}

internal class MarkupPage(
    val draft: MarkupDraft,
    val remember: Boolean = false,
    private val forget: () -> Unit = {},
) : PreviewPage(draft.destination) {
    var editing by mutableStateOf(false)
    var coordinates by mutableStateOf(false)
    var deleting by mutableStateOf(false)
    val enabled get() = idle && !draft.checkCover && !editing && !deleting && !coordinates
    val toolbar get() = enabled && !draft.drawing

    override suspend fun stage(context: Context, upload: Boolean): MediaReview {
        if (draft.drawing || draft.checkCover) throw LinkException(Failure.Conflict)
        val picture = draft.marks.snapshot(draft.size, draft.note.text.toString())
        val file = Attachment.capture(context) { MarkPainter(draft.image).flatten(picture) }
        return MediaReview(file, picture.summary, picture.note, upload)
    }

    fun back(fleet: Fleet) {
        when {
            busy -> return
            review != null || receipt != null -> dismiss()
            editing -> editing = false
            coordinates -> coordinates = false
            draft.checkCover -> return
            !remember && draft.changed -> deleting = true
            else -> fleet.back()
        }
    }

    fun delete(fleet: Fleet) {
        if (fleet.panel !== this || !deleting || !idle) return
        forget()
        fleet.back()
    }

    override fun hide() {
        draft.finish(interrupted = true)
        super.hide()
    }
}

internal class WebCapture(val tab: WebTab) {
    private val view = tab.view
    private val revision = tab.revision
    private val address = tab.address
    val valid get() = tab.browser.selected === tab && !tab.browser.privateSession && view != null &&
        tab.view === view && tab.loadedPage && revision == tab.revision && address == tab.address

    fun capture(): MarkupDraft {
        if (!valid || view == null) throw LinkException(Failure.Conflict)
        val picture = try { view.captureViewport() } catch (_: OutOfMemoryError) { throw LinkException(Failure.Overflow) }
        if (!valid) throw LinkException(Failure.Conflict)
        return MarkupDraft(picture, tab.browser.host)
    }
}
