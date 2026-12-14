package com.bgnresearch.moonship

import android.content.Context
import androidx.compose.runtime.*

internal class MoviePage(
    val clip: PageClip,
    private val discard: () -> Unit,
    private val retake: (() -> Unit)?,
) : PreviewPage(clip.destination) {
    var deleting by mutableStateOf(false)
    val canRetake get() = retake != null
    var playing by mutableStateOf(false)
    var prepared by mutableStateOf(false)
    var position by mutableIntStateOf(0)

    override suspend fun stage(context: Context, upload: Boolean): MediaReview {
        val file = Attachment.movie(context, clip.file)
        return MediaReview(file, "", "", upload)
    }

    override fun hide() {
        playing = false
        super.hide()
    }

    fun remove(fleet: Fleet) {
        if (fleet.panel !== this || !idle || !deleting) return
        discard()
        fleet.back()
    }

    fun recordAgain(fleet: Fleet) {
        val launch = retake ?: return
        if (fleet.panel !== this || !idle) return
        fleet.back()
        launch()
    }
}
