package com.bgnresearch.moonship

import android.graphics.SurfaceTexture
import android.view.Surface
import android.view.TextureView
import com.bgnresearch.moonship.bridge.VideoHeader
import kotlinx.coroutines.CompletableDeferred

/** A layer belongs to exactly one capture. Reuse its last visible texture
 * during recovery but never hand the old surface to a new decoder. */
internal class LiveLayer(
    val header: VideoHeader, private val painted: (LiveLayer) -> Unit, private val lost: (LiveLayer) -> Unit,
) : TextureView.SurfaceTextureListener {
    private val target = CompletableDeferred<Surface>()
    private var texture: SurfaceTexture? = null
    private var surface: Surface? = null
    private var detached = false
    private var finished = false
    private var frames = 0
    private var lastTimestamp = 0L
    @Volatile var hardware: Boolean? = null

    suspend fun output(): Surface = target.await()
    fun sample() = frames.also { frames = 0 }

    override fun onSurfaceTextureAvailable(st: SurfaceTexture, width: Int, height: Int) {
        if (detached || finished || texture != null) return
        texture = st
        st.setDefaultBufferSize(header.width, header.height)
        val next = Surface(st)
        surface = next
        target.complete(next)
    }

    override fun onSurfaceTextureSizeChanged(st: SurfaceTexture, width: Int, height: Int) {
        if (!finished && texture === st) st.setDefaultBufferSize(header.width, header.height)
    }

    override fun onSurfaceTextureUpdated(st: SurfaceTexture) {
        if (detached || finished || texture !== st) return
        val time = st.timestamp
        if (time == 0L || time == lastTimestamp) return
        lastTimestamp = time
        frames++
        painted(this)
    }

    override fun onSurfaceTextureDestroyed(st: SurfaceTexture): Boolean {
        if (texture !== st || finished) return true
        // MediaCodec may still be draining on its worker thread. Retain
        // the producer's target until that worker has released its codec.
        detached = true
        lost(this)
        return false
    }

    /** Called on the UI dispatcher, after joining the decoder worker. */
    fun finish() {
        if (finished) return
        finished = true
        target.cancel()
        surface?.release()
        surface = null
        if (detached) texture?.release()
        texture = null
    }
}
