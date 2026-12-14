package com.bgnresearch.moonship

import android.media.AudioManager
import android.widget.VideoView
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.delay

private fun Int.asClock(): String {
    val seconds = coerceIn(0, 60)
    return "${seconds / 60}:${(seconds % 60).toString().padStart(2, '0')}"
}

@Composable
internal fun RecordingBadge(recorder: PageRecorder, modifier: Modifier = Modifier) {
    val label = t(if (recorder.started) R.string.movie_end else R.string.movie_finishing)
    Row(modifier.clip(RoundedCornerShape(24.dp)).background(Color(0xffa6142e)).heightIn(min = 48.dp)
        .testTag("movie-stop").clickable(enabled = recorder.started, role = Role.Button, onClick = recorder::stop)
        .semantics { contentDescription = label }.padding(horizontal = 15.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
        if (recorder.started) {
            Glyph(G.CircleStop, tint = Color.White)
            Text(recorder.seconds.asClock(), color = Color.White, fontFamily = FontFamily.Monospace)
        } else {
            CircularProgressIndicator(Modifier.size(21.dp), color = Color.White, strokeWidth = 2.dp)
            Text(label, color = Color.White)
        }
    }
}

@Composable
internal fun MovieScreen(fleet: Fleet, page: MoviePage) {
    val clip = page.clip
    val duration = (clip.durationUs / 1000).toInt().coerceAtLeast(1)
    val length = ((duration + 999) / 1000).asClock()
    val summary = "${t(R.string.movie_silent)} · ${clip.size.width} × ${clip.size.height} · $length"
    var player by remember { mutableStateOf<VideoView?>(null) }
    fun pause() { page.playing = false; player?.pause() }
    fun back() {
        if (page.busy) return
        if (page.idle) fleet.back() else page.dismiss()
    }
    BackHandler { back() }
    LaunchedEffect(page.playing, page.prepared, player) {
        val current = player ?: return@LaunchedEffect
        if (!page.prepared) return@LaunchedEffect
        if (!page.playing) current.pause() else {
            current.start()
            while (page.playing && page.prepared) {
                delay(120)
                page.position = current.currentPosition.coerceIn(0, duration)
            }
        }
    }
    Column(Modifier.fillMaxSize().background(ink.base), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(t(R.string.movie_title), summary, { Tool(G.ArrowLeft, t(R.string.back),
            Modifier.testTag("movie-back"), enabled = !page.busy, onClick = ::back) }) {
            if (page.canRetake) Tool(G.RotateCcw, t(R.string.movie_retake), Modifier.testTag("movie-retake"),
                enabled = page.idle) { pause(); page.recordAgain(fleet) }
            Tool(G.Trash, t(R.string.movie_delete), Modifier.testTag("movie-delete"), enabled = page.idle,
                color = ink.danger) { pause(); page.deleting = true }
        }
        if (page.busy && page.review == null) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (page.idle) ErrorNote(page.problem?.let { t(it) })
        Box(Modifier.weight(1f).fillMaxWidth().background(Color.Black), contentAlignment = Alignment.Center) {
            AndroidView(
                factory = { context ->
                    VideoView(context).apply {
                        player = this
                        setAudioFocusRequest(AudioManager.AUDIOFOCUS_NONE)
                        setOnPreparedListener { media ->
                            if (player === this) {
                                media.setVolume(0f, 0f)
                                page.prepared = true
                                seekTo(page.position.coerceIn(1, duration))
                            }
                        }
                        setOnCompletionListener {
                            if (player === this) { page.playing = false; page.position = duration }
                        }
                        setOnErrorListener { _, _, _ ->
                            if (player === this) {
                                page.playing = false
                                page.prepared = false
                                page.problem = R.string.movie_play_failed
                            }
                            true
                        }
                        setVideoPath(clip.file.path)
                    }
                },
                modifier = Modifier.aspectRatio(clip.size.ratio).testTag("movie-player"),
                onRelease = { view ->
                    if (player === view) {
                        page.playing = false
                        page.prepared = false
                        player = null
                    }
                    view.stopPlayback()
                },
            )
            if (!page.prepared && page.problem == null) CircularProgressIndicator()
        }
        val seek = t(R.string.movie_seek)
        Row(Modifier.widthIn(max = 760.dp).fillMaxWidth()
            .padding(horizontal = 5.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically) {
            Tool(if (page.playing) G.CirclePause else G.CirclePlay, t(if (page.playing) R.string.movie_pause else R.string.movie_play),
                Modifier.testTag("movie-play"), enabled = page.idle && page.prepared) {
                if (page.position >= duration) { page.position = 0; player?.seekTo(0) }
                page.playing = !page.playing
            }
            RangeControl(page.position.toFloat() / duration, { value ->
                if (page.prepared && page.idle) {
                    page.position = (value * duration).toInt().coerceIn(0, duration)
                    player?.seekTo(page.position)
                }
            }, Modifier.weight(1f).testTag("movie-seek").semantics { contentDescription = seek })
            Text((page.position / 1000).asClock(), fontFamily = FontFamily.Monospace, modifier = Modifier.padding(horizontal = 7.dp))
            Tool(G.Share2, t(R.string.share), Modifier.testTag("movie-share"), enabled = page.idle) {
                pause(); page.prepare(false)
            }
            Tool(G.Upload, t(R.string.file_upload), Modifier.testTag("movie-upload"), enabled = page.idle && page.destination.upload) {
                pause(); page.prepare(true)
            }
        }
    }
    if (page.deleting) Confirm(t(R.string.movie_delete), t(R.string.movie_forget), t(R.string.remove),
        { page.deleting = false }, danger = true) { page.remove(fleet) }
    PreviewDialogs(fleet, page) { Detail(summary, icon = G.Video) }
}
