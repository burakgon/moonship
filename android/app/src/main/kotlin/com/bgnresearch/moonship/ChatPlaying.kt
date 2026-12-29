package com.bgnresearch.moonship

import android.app.PictureInPictureParams
import android.content.pm.PackageManager
import android.os.Build
import android.text.format.Formatter
import android.util.Rational
import androidx.activity.ComponentActivity
import androidx.activity.compose.LocalActivity
import androidx.annotation.RequiresApi
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.app.PictureInPictureModeChangedInfo
import androidx.core.util.Consumer
import com.bgnresearch.moonship.bridge.ChatMedia
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.MenuPopup
import com.bgnresearch.moonship.kit.Plane
import com.bgnresearch.moonship.kit.TurningRing
import com.bgnresearch.moonship.kit.Type
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.delay

// The rows of a chat's films and sounds: each plays where it stands.

/** One of them, no wider than [widest], in dp. What this phone cannot play is a file, as any other. */
@Composable
internal fun ChatPlayRow(room: ChatRoom, media: ChatMedia, widest: Float, modifier: Modifier = Modifier) {
    val file = remember(media) { SentFile(media.name, media.bytes, media.file) }
    if (!room.plays.takes(media)) return SentFileCard(room, file, modifier)
    val context = LocalContext.current
    var held by remember(media) { mutableStateOf(false) }
    Box(modifier) {
        if (media.film) FilmRow(room, media, file, widest) { held = true } else SoundRow(room, media, file, widest) { held = true }
        MenuPopup(held, { held = false }) { sentFile(room, file, context) }
    }
}

/** A film: its picture with Play in the middle, or itself, in its own shape. */
@Composable
private fun FilmRow(room: ChatRoom, media: ChatMedia, file: SentFile, widest: Float, held: () -> Unit) {
    val plays = room.plays
    val at = plays.of(media)?.takeIf { it.lost == null }
    val (own, high) = ShownPicture.size((media.width ?: 1280).toFloat(), (media.height ?: 720).toFloat(), widest)
    // So narrow a one would leave its buttons no room.
    val wide = max(own, min(widest, 200f))
    LaunchedEffect(media, room.there) { if (room.there) plays.wantsStill(media) }
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        val shape = RoundedCornerShape(12.dp)
        Box(Modifier.size(wide.dp, max(high, 112f).dp).clip(shape).background(if (at == null) Plane.field else Color.Black), contentAlignment = Alignment.Center) {
            val still = plays.stills[media.id]
            if (still != null && at?.drawn != true) Image(still, null, Modifier.fillMaxSize(), contentScale = if (at == null) ContentScale.Crop else ContentScale.Fit)
            if (at != null) key(at) { if (!plays.large) FilmScreen(at, held) { plays.large = true } }
            else {
                val name = t(R.string.play_named, visibleText(media.name))
                Box(Modifier.fillMaxSize().combinedClickable(role = Role.Button, onLongClick = held) { plays.play(media) }.semantics { contentDescription = name }.testTag("chat-film"),
                    contentAlignment = Alignment.Center) { Round(G.Play, 56.dp) }
            }
        }
        PlayWords(room, media, file, Modifier.widthIn(max = max(wide, 160f).dp))
        if (at != null && !at.runs && at.now > 0 && at.drawn && plays.takesNote) WordButton(t(R.string.play_note, timeOf(at.now)), "chat-frame-note") { plays.note(at) }
    }
    if (at != null && plays.large && !at.small) LookFrame(false, { plays.large = false }, bar = { LookBar(visibleText(media.name), null, null) { plays.large = false } }) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { FilmScreen(at, null, null) }
    }
}

/** What is pressed on a picture: a round plane that is seen on every one. */
@Composable
private fun Round(sign: G, size: Dp, modifier: Modifier = Modifier) = Box(modifier.size(size).clip(CircleShape).background(Color.Black.copy(alpha = .55f)), contentAlignment = Alignment.Center) {
    Glyph(sign, tint = Color.White, size = size * .4f)
}

/** The film itself, with what moves it over it: that goes by itself while it plays, and a press brings it back. [larger] shows it over the app; where none, it is there already. */
@Composable
private fun FilmScreen(at: ChatPlayed, held: (() -> Unit)?, larger: (() -> Unit)?) {
    var bars by remember { mutableStateOf(false) }
    var touched by remember { mutableIntStateOf(0) }
    LaunchedEffect(bars, touched, at.runs) {
        if (bars && at.runs) {
            delay(3_000)
            bars = false
        }
    }
    val shows = t(R.string.play_controls)
    Box(Modifier.fillMaxSize().combinedClickable(remember { MutableInteractionSource() }, null, onClickLabel = shows, onLongClick = held) { bars = !bars }.testTag("chat-film-plays"),
        contentAlignment = Alignment.Center) {
        FilmPicture(at)
        if (at.waits) TurningRing(size = 36.dp, tint = Color.White, track = Color.White.copy(alpha = .3f))
        else if (bars || !at.runs) {
            val label = t(if (at.runs) R.string.play_pause else R.string.play_play)
            Box(Modifier.size(56.dp).clip(CircleShape).clickable(role = Role.Button) { at.toggle(); touched++ }.semantics { contentDescription = label }.testTag("chat-film-toggle")) {
                Round(if (at.runs) G.Pause else G.Play, 56.dp)
            }
        }
        if (bars || !at.runs) Row(Modifier.align(Alignment.BottomCenter).fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = .7f))))
            .then(if (larger == null) Modifier.windowInsetsPadding(WindowInsets.safeDrawing) else Modifier).padding(start = 12.dp, end = if (larger == null) 12.dp else 0.dp),
            Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            val figures = Type.small.merge(FIGURES)
            Text(timeOf(at.now), color = Color.White, style = figures, maxLines = 1, softWrap = false)
            PlaceIn(at, Color.White, Modifier.weight(1f)) { touched++ }
            Text(timeOf(at.length), color = Color.White, style = figures, maxLines = 1, softWrap = false)
            if (larger != null) {
                val words = t(R.string.play_larger)
                Box(Modifier.size(Measure.target).clickable(role = Role.Button, onClick = larger).semantics { contentDescription = words }.testTag("chat-film-larger"), contentAlignment = Alignment.Center) {
                    Glyph(G.Maximize2, tint = Color.White, size = 18.dp)
                }
            }
        }
    }
}

/** Where a film is drawn, as large as the place lets it be in its shape. */
@Composable
private fun FilmPicture(at: ChatPlayed) = AndroidView({ FilmSeat(it, at) }, Modifier.aspectRatio(at.wide.toFloat() / at.high)) { it.keepScreenOn = at.runs }

/** Where it is in all of its length: a finger moves it there. */
@Composable
private fun PlaceIn(at: ChatPlayed, colour: Color, modifier: Modifier = Modifier, touched: () -> Unit = {}) {
    val words = t(R.string.play_place)
    val length = at.length.coerceAtLeast(1)
    Canvas(modifier.height(Measure.target).pointerInput(at) {
        detectTapGestures {
            at.moves((it.x / size.width * at.length).toInt())
            at.moved()
            touched()
        }
    }.pointerInput(at) {
        fun goes(x: Float) = at.moves((x / size.width * at.length).toInt())
        detectHorizontalDragGestures({ goes(it.x) }, { at.moved(); touched() }, { at.moved() }) { change, _ ->
            change.consume()
            goes(change.position.x)
            touched()
        }
    }.semantics {
        contentDescription = words
        stateDescription = timeOf(at.now)
        progressBarRangeInfo = ProgressBarRangeInfo(at.now.coerceIn(0, length).toFloat(), 0f..length.toFloat())
        setProgress {
            at.moves(it.toInt())
            at.moved()
            true
        }
    }.testTag("chat-play-place")) {
        val knob = 6.dp.toPx()
        val line = 3.dp.toPx()
        val whole = size.width - 2 * knob
        val gone = whole * (at.now.coerceIn(0, length).toFloat() / length)
        val top = (size.height - line) / 2
        val round = CornerRadius(line / 2)
        drawRoundRect(colour.copy(alpha = .3f), Offset(knob, top), Size(whole, line), round)
        drawRoundRect(colour, Offset(knob, top), Size(gone, line), round)
        drawCircle(colour, knob, Offset(knob + gone, size.height / 2))
    }
}

/** A sound: Play, its name, where it is, and how long it is. */
@Composable
private fun SoundRow(room: ChatRoom, media: ChatMedia, file: SentFile, widest: Float, held: () -> Unit) {
    val plays = room.plays
    val at = plays.of(media)?.takeIf { it.lost == null }
    val name = visibleText(media.name)
    val shape = RoundedCornerShape(12.dp)
    Row(Modifier.width(min(340f, widest).dp).clip(shape).background(Plane.field).combinedClickable(remember { MutableInteractionSource() }, null, onLongClick = held) {}
        .padding(start = 6.dp, end = 14.dp, top = 6.dp, bottom = 6.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        val label = if (at?.runs == true) t(R.string.play_pause) else t(R.string.play_named, name)
        Box(Modifier.size(Measure.target).clip(CircleShape).clickable(role = Role.Button) { if (at == null) plays.play(media) else if (at.runs) at.pause() else plays.play(media) }
            .semantics { contentDescription = label }.testTag("chat-sound"), contentAlignment = Alignment.Center) {
            Box(Modifier.size(40.dp).clip(CircleShape).background(ink.text.copy(alpha = .1f)), contentAlignment = Alignment.Center) { Glyph(if (at?.runs == true) G.Pause else G.Play, tint = ink.text, size = 17.dp) }
        }
        Column(Modifier.weight(1f)) {
            Text(name, color = ink.text, style = Type.row, maxLines = if (at == null) 2 else 1, overflow = TextOverflow.MiddleEllipsis)
            if (at == null) PlayWords(room, media, file, named = false)
            else {
                val figures = Type.small.merge(FIGURES)
                PlaceIn(at, ink.text, Modifier.fillMaxWidth())
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    Text(timeOf(at.now), color = ink.muted, style = figures)
                    Box(Modifier.weight(1f), contentAlignment = Alignment.CenterEnd) { if (at.waits && at.runs) TurningRing(size = 12.dp, tint = ink.muted) }
                    Text(timeOf(at.length), color = ink.muted, style = figures)
                }
            }
        }
    }
}

/** What it is called, how long and how large it is; how much of its whole file is here, while that comes to be opened or handed on; or why it does not play. */
@Composable
private fun PlayWords(room: ChatRoom, media: ChatMedia, file: SentFile, modifier: Modifier = Modifier, named: Boolean = true) {
    val context = LocalContext.current
    val coming = room.fetched.coming[media.file]
    val lost = room.plays.of(media)?.lost?.let { saidSentences(it) } ?: room.fetched.lost[media.file]?.let { t(it) }
    val words = when {
        coming != null -> far(coming.reached, coming.size)
        lost != null -> lost
        else -> listOfNotNull(if (named) visibleText(file.name) else null, media.ms?.let(::runsFor), Formatter.formatShortFileSize(context, media.bytes)).joinToString(" · ")
    }
    Text(words, if (lost != null && coming == null) modifier.testTag("chat-play-lost") else modifier, color = if (lost != null && coming == null) ink.danger else ink.muted,
        style = Type.second.merge(FIGURES), maxLines = if (lost == null) 2 else 4, overflow = TextOverflow.MiddleEllipsis)
}

/** A film that plays goes on in the small window of the phone as the app is left: there it has all of the window. */
@Composable
internal fun BoxScope.FilmInSmall(app: MoonshipApp, /** Nothing of a chat is to be seen now. */ locked: Boolean) {
    if (Build.VERSION.SDK_INT >= 31) Small(app, locked)
}

@RequiresApi(31)
@Composable
private fun BoxScope.Small(app: MoonshipApp, locked: Boolean) {
    val activity = LocalActivity.current as? ComponentActivity ?: return
    val has = remember { activity.packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE) }
    if (!has) return
    val film = app.playing?.takeIf { it.media.film }
    val goes = film != null && film.runs && film.drawn
    var small by remember { mutableStateOf(activity.isInPictureInPictureMode) }
    DisposableEffect(activity) {
        val hears = Consumer<PictureInPictureModeChangedInfo> { small = it.isInPictureInPictureMode }
        activity.addOnPictureInPictureModeChangedListener(hears)
        onDispose { activity.removeOnPictureInPictureModeChangedListener(hears) }
    }
    LaunchedEffect(goes, film?.wide, film?.high) {
        val told = PictureInPictureParams.Builder().setAutoEnterEnabled(goes)
        // The system takes no narrower one, and no wider.
        if (film != null) told.setAspectRatio((film.wide.toFloat() / film.high).let { if (it > 2.35f) Rational(235, 100) else if (it < .43f) Rational(43, 100) else Rational(film.wide, film.high) })
        try { activity.setPictureInPictureParams(told.build()) } catch (_: RuntimeException) { /* It does not have it now. */ }
    }
    if (small && !locked && film != null) key(film) {
        // What stood over the app would lie over it here, too.
        DisposableEffect(film) {
            film.small = true
            onDispose { film.small = false }
        }
        Box(Modifier.matchParentSize().background(Color.Black), contentAlignment = Alignment.Center) { FilmPicture(film) }
    }
}
