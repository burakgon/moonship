package com.bgnresearch.moonship

import android.media.MediaMetadataRetriever
import android.os.Build
import android.text.format.Formatter
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.Type
import com.bgnresearch.moonship.kit.lowWindow
import java.io.File
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

// A film goes with words as a file, for no model is shown one: the agent takes single pictures out of it. Beside the words it is told by its first picture and by how long it is.

/** Whether [file] is a film. */
internal val ChatFile.isFilm get() = pasted == null && type.startsWith("video/")

/** What is told of a film: its [first] picture, [wide] by [high], and how long it runs, in milliseconds. */
private class FilmSeen(val first: ImageBitmap?, val wide: Int, val high: Int, val runs: Long?)

/** One of them, with its way out in its corner. One this phone cannot read is a file by its name, as any other. */
@Composable
internal fun AttachedFilm(file: ChatFile, remove: () -> Unit) {
    val large = Formatter.formatShortFileSize(LocalContext.current, file.size)
    val longest = with(LocalDensity.current) { 160.dp.roundToPx() }
    val seen by produceState<FilmSeen?>(null, file) { value = film(file.file, longest) }
    val told = seen
    val runs = told?.runs?.let(::runsFor)
    if (lowWindow || told != null && told.first == null) return Enclosed(file.name, listOfNotNull(runs, large).joinToString(" · "), { Glyph(G.Play, tint = ink.muted, size = 18.dp) },
        Modifier.testTag("film-${file.name}"), remove = remove)
    AttachedTile(file, listOfNotNull(t(R.string.foot_film, visibleText(file.name)), runs, large).joinToString(", "), told?.wide ?: 0, told?.high ?: 0, "film", remove) {
        if (told?.first == null) return@AttachedTile
        Image(told.first, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        Glyph(G.Play, Modifier.clip(RoundedCornerShape(50)).background(Color.Black.copy(alpha = .62f)).padding(6.dp), Color.White, 14.dp)
        if (runs != null) Text(runs, Modifier.align(Alignment.BottomStart).padding(4.dp).clip(RoundedCornerShape(6.dp)).background(Color.Black.copy(alpha = .62f)).padding(horizontal = 4.dp),
            color = Color.White, style = Type.small, maxLines = 1, softWrap = false)
    }
}

/** How long a film runs, as its own player says it: "0:12", "1:02:03". One shorter than a second is one. */
internal fun runsFor(millis: Long): String {
    val seconds = (millis / 1_000).coerceAtLeast(1)
    return if (seconds < 3_600) "%d:%02d".format(Locale.ROOT, seconds / 60, seconds % 60) else "%d:%02d:%02d".format(Locale.ROOT, seconds / 3_600, seconds / 60 % 60, seconds % 60)
}

/** One is read at a time: each holds a decoder of the phone's, and it has few. */
private val reading = Mutex()

private suspend fun film(file: File, longest: Int): FilmSeen = reading.withLock {
    withContext(Dispatchers.IO) {
        val reader = MediaMetadataRetriever()
        try {
            reader.setDataSource(file.path)
            val runs = reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull()?.takeIf { it > 0 }
            // Both give it upright, and in its own shape.
            val first = if (Build.VERSION.SDK_INT >= 27) reader.getScaledFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC, longest, longest) else reader.getFrameAtTime(0)
            FilmSeen(first?.asImageBitmap(), first?.width ?: 0, first?.height ?: 0, runs)
        } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { FilmSeen(null, 0, 0, null) } finally {
            try { reader.release() } catch (_: Exception) {}
        }
    }
}
