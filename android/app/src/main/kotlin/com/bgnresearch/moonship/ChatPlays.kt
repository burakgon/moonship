package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.SurfaceTexture
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaDataSource
import android.media.MediaPlayer
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Handler
import android.os.Looper
import android.view.Surface
import android.view.TextureView
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import com.bgnresearch.moonship.bridge.ChatItem
import com.bgnresearch.moonship.bridge.ChatMedia
import com.bgnresearch.moonship.bridge.ChatRefusal
import com.bgnresearch.moonship.bridge.media
import com.bgnresearch.moonship.bridge.ranMedia
import com.bgnresearch.moonship.bridge.still
import java.io.File
import java.io.IOException
import java.util.UUID
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** What plays in a chat: one film or sound at a time, of all the chats. Where its row goes out of sight a sound goes on, and a film stands still. */
@Stable
internal class ChatPlays(private val room: ChatRoom) {
    private val app = room.host.app
    /** The one that was begun last. */
    var one by mutableStateOf<ChatPlayed?>(null)
        private set
    /** The picture of each film, as far as its computer had one. */
    val stills = mutableStateMapOf<String, ImageBitmap>()
    /** The film is looked at large. */
    var large by mutableStateOf(false)
    private val asked = HashSet<String>()
    /** Where each stood as another was begun. */
    private val stood = HashMap<String, Int>()

    fun of(media: ChatMedia) = one?.takeIf { it.media == media }

    /** Whether it plays where it stands. What this phone cannot play is a file, as any other. */
    fun takes(media: ChatMedia) = media.type != "audio/aiff" && room.state?.can?.contains("media") == true

    /** Play was pressed on it. */
    fun play(media: ChatMedia) {
        val before = of(media)
        if (before != null && before.lost == null) return begins(before)
        val from = before?.now ?: stood[media.id] ?: 0
        putAway()
        begins(ChatPlayed(media, room, from) { made ->
            // The file was written anew: it is played as it is now, from its beginning.
            if (one === made) {
                putAway()
                stood -= media.id
                play(media)
            }
        }.also { one = it })
    }

    private fun begins(played: ChatPlayed) {
        if (app.playing !== played) app.playing?.pause()
        app.playing = played
        played.goOn()
    }

    private fun putAway() {
        val played = one ?: return
        if (played.atEnd) stood -= played.media.id else stood[played.media.id] = played.now
        if (app.playing === played) app.playing = null
        played.end()
        one = null
        large = false
    }

    /** Nobody looks at the chat any more. */
    fun leaves() { one?.pause() }
    /** The chat is gone. */
    fun end() = putAway()

    /** A film came in sight. */
    fun wantsStill(media: ChatMedia) {
        if (!media.film || media.id in stills || !asked.add(media.id)) return
        room.host.scope.launch {
            try {
                val data = room.line.still(media)
                withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(data, 0, data.size) }?.let { stills[media.id] = it.asImageBitmap() }
            } catch (cancelled: CancellationException) { throw cancelled } catch (refused: ChatRefusal) { /* It has none. */ } catch (_: Exception) {
                // The line broke: it is asked for as it is seen again.
                asked -= media.id
            }
        }
    }

    /** What a turn recorded there, where its computer lets it be played. One its answer names is told with that. */
    fun recording(turn: String, path: String): ChatMedia? =
        room.items.firstOrNull { it.id == turn }?.ranMedia?.firstOrNull { it.file == path }
            ?: room.items.asSequence().filter { it.turn == turn && it.kind == "text" }.flatMap { it.media }.firstOrNull { it.file == path }

    /** So many notes a message has of films. */
    val takesNote get() = room.writes && !room.over && room.files.count { it.name.startsWith(FRAME) } < NOTES

    /** The picture a film stands at goes with the next message, and the words for it wait in the field. */
    fun note(played: ChatPlayed) {
        val picture = played.frame() ?: return
        val writing = room.writing
        val time = timeOf(played.now)
        val name = FRAME + time.replace(':', '-') + ".png"
        writing.take(name, { room.host.notice = R.string.failure_read }) {
            withContext(Dispatchers.IO) {
                val file = File(writing.folder.apply { mkdirs() }, UUID.randomUUID().toString() + "-" + name)
                file.outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
                val by = min(1f, TILE / max(picture.width, picture.height))
                ChatFile(name, "image/png", file.length(), file, Bitmap.createScaledBitmap(picture, max(1, (picture.width * by).toInt()), max(1, (picture.height * by).toInt()), true))
            }
        }
        val draft = writing.draft
        // For the agent, in its language: the line is the person's own to change.
        writing.write((if (draft.isEmpty() || draft.endsWith("\n")) draft else draft + "\n") + "At $time of ${played.media.name}: ")
        large = false
        writing.call()
    }

    private companion object {
        const val FRAME = "frame-"
        const val NOTES = 8
        /** The longest side of the picture beside the words. */
        const val TILE = 640f
    }
}

/** "0:42", as the player says it. */
internal fun timeOf(ms: Int): String = if (ms < 1_000) "0:00" else runsFor(ms.toLong())

/** One that was begun: its player, how far it is, and why it stands still. [another] hears that its file was written anew. */
@Stable
internal class ChatPlayed(val media: ChatMedia, private val room: ChatRoom, from: Int, private val another: (ChatPlayed) -> Unit) {
    /** It plays, or would as soon as it can. */
    var runs by mutableStateOf(false)
        private set
    /** It would go on, and waits for more of it to come. */
    var waits by mutableStateOf(true)
        private set
    /** Where it is, and how long it is, in milliseconds. */
    var now by mutableIntStateOf(from)
        private set
    var length by mutableIntStateOf(media.ms?.coerceAtMost(Int.MAX_VALUE.toLong())?.toInt() ?: 0)
        private set
    /** Why it does not play, in words. */
    var lost by mutableStateOf<String?>(null)
        private set
    /** Of a film: how large its picture is, and whether one of it was drawn. */
    var wide by mutableIntStateOf(media.width ?: 1280)
        private set
    var high by mutableIntStateOf(media.height ?: 720)
        private set
    var drawn by mutableStateOf(false)
        private set
    val atEnd get() = length > 0 && now >= length - 300

    private val app = room.host.app
    private val scope: CoroutineScope = room.host.scope
    private val main = Handler(Looper.getMainLooper())
    private val road = ChatMediaRoad(media, scope, File(folder(app.cacheDir), UUID.randomUUID().toString()), { main.post(::roadTold) }) { at, most ->
        // The chat is asked where all of it is.
        withContext(Dispatchers.Main) { room.line.media(media, at, most) }
    }
    private val player = MediaPlayer()
    private val spoken = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(if (media.film) AudioAttributes.CONTENT_TYPE_MOVIE else AudioAttributes.CONTENT_TYPE_MUSIC).build()
    private val sounds = app.getSystemService(AudioManager::class.java)
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(spoken)
        .setOnAudioFocusChangeListener({ if (it == AudioManager.AUDIOFOCUS_LOSS || it == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) pause() }, main).build()
    private var focused = false
    /** The keys of a headset, and those of the small window. */
    private val session = MediaSession(app, "chat")
    private var ready = false
    private var over = false
    /** The person moves its place. */
    private var moves = false
    private var clock: Job? = null
    private var unseen: Job? = null

    /** Its picture goes to one and the same surface for as long as it is here, wherever that is seen. Given another, a player begins to decode anew: nothing was
     * seen of it then for a while, or for good. */
    private var texture: SurfaceTexture? = null
    private var surface: Surface? = null
    /** Where it is seen, and the view with its picture: that is with whoever came last. */
    private val seats = ArrayList<FilmSeat>()
    private var view: TextureView? = null
    /** In the small window, which has all of it. */
    var small by mutableStateOf(false)

    init {
        player.setAudioAttributes(spoken)
        player.setOnPreparedListener { begins() }
        player.setOnVideoSizeChangedListener { _, w, h -> if (w > 0 && h > 0) { wide = w; high = h } }
        player.setOnInfoListener { _, what, _ ->
            when (what) {
                MediaPlayer.MEDIA_INFO_BUFFERING_START -> waits = true
                MediaPlayer.MEDIA_INFO_BUFFERING_END -> waits = false
            }
            false
        }
        player.setOnCompletionListener {
            now = length
            stands()
        }
        player.setOnErrorListener { _, _, _ ->
            // Of another file nothing is said: it begins anew.
            if (!road.another) loses()
            true
        }
        session.setCallback(object : MediaSession.Callback() {
            override fun onPlay() = goOn()
            override fun onPause() = pause()
            override fun onSeekTo(at: Long) { moves(at.toInt()); moved() }
        }, main)
        scope.launch(Dispatchers.IO) {
            try {
                // How large it is now, its first stretch says.
                road.read(0, ByteArray(1), 0, 1)
                player.setDataSource(object : MediaDataSource() {
                    override fun getSize() = road.size
                    override fun readAt(at: Long, into: ByteArray, offset: Int, size: Int) = road.read(at, into, offset, size)
                    // A second reader of it may still be at work.
                    override fun close() {}
                })
                player.prepareAsync()
            } catch (stopped: CancellationException) { throw stopped } catch (_: Exception) { main.post { if (!road.another) loses() } }
        }
    }

    private fun begins() {
        if (over) return
        ready = true
        waits = false
        if (player.duration > 0) length = player.duration
        if (now > 1_000 && now < length) player.seekTo(now.toLong(), MediaPlayer.SEEK_CLOSEST) else now = 0
        if (runs) goes() else still()
    }

    private fun roadTold() {
        if (over) return
        if (road.another) another(this) else loses()
    }

    private fun loses() {
        if (over || lost != null) return
        lost = (road.lost as? ChatRefusal)?.words ?: app.getString(R.string.play_cannot)
        stands()
    }

    fun goOn() {
        if (over || lost != null) return
        if (atEnd) {
            now = 0
            if (ready) player.seekTo(0L, MediaPlayer.SEEK_CLOSEST)
        }
        runs = true
        if (ready) goes()
    }

    private fun goes() {
        if (!focused) focused = sounds?.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_FAILED
        player.start()
        session.isActive = true
        tells()
        clock?.cancel()
        clock = scope.launch {
            while (true) {
                if (!moves) now = player.currentPosition
                delay(250)
            }
        }
    }

    fun pause() {
        if (over || !runs) return
        if (ready && lost == null) {
            player.pause()
            now = player.currentPosition
        }
        stands()
    }

    fun toggle() = if (runs) pause() else goOn()

    /** It stands still: whoever was silenced for it goes on. */
    private fun stands() {
        runs = false
        waits = waits && !ready && lost == null
        clock?.cancel()
        clock = null
        if (focused) sounds?.abandonAudioFocusRequest(focus)
        focused = false
        tells()
    }

    private fun tells() = session.setPlaybackState(PlaybackState.Builder().setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_SEEK_TO)
        .setState(if (runs) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED, now.toLong(), 1f).build())

    /** The person moves its place, and lets go of it. */
    fun moves(to: Int) {
        moves = true
        now = to.coerceIn(0, max(0, length))
    }

    fun moved() {
        if (ready && !over) player.seekTo(now.toLong(), MediaPlayer.SEEK_CLOSEST)
        moves = false
        tells()
    }

    fun comes(seat: FilmSeat) {
        unseen?.cancel()
        seats += seat
        draws()
    }

    fun leaves(seat: FilmSeat) {
        seats -= seat
        draws()
        // Where its row is made anew, as the phone is turned, it goes on.
        if (seats.isEmpty()) unseen = scope.launch {
            delay(700)
            pause()
        }
    }

    private fun draws() {
        val seat = seats.lastOrNull()
        if (over || seat != null && view?.parent === seat) return
        // The one before it lets go of the surface as it is taken out.
        view?.let { (it.parent as? ViewGroup)?.removeView(it) }
        view = seat?.let { TextureView(it.context) }?.also { new ->
            new.isOpaque = false
            texture?.let(new::setSurfaceTexture)
            new.surfaceTextureListener = hears
            seat.addView(new)
        }
        still()
    }

    /** One that stands still draws nothing by itself in a new place. */
    private fun still() { if (ready && !runs && view != null) player.seekTo(now.toLong(), MediaPlayer.SEEK_CLOSEST) }

    private val hears = object : TextureView.SurfaceTextureListener {
        /** Said of the first view alone: the others are given what that made. */
        override fun onSurfaceTextureAvailable(made: SurfaceTexture, w: Int, h: Int) {
            if (over) return
            texture = made
            surface = Surface(made)
            player.setSurface(surface)
            still()
        }
        /** Whether nobody needs it after the view that had it. */
        override fun onSurfaceTextureDestroyed(gone: SurfaceTexture) = over || gone !== texture
        override fun onSurfaceTextureUpdated(now: SurfaceTexture) { if (ready) drawn = true }
        override fun onSurfaceTextureSizeChanged(now: SurfaceTexture, w: Int, h: Int) {}
    }

    /** The picture that is seen now, as large as it is in the film. */
    fun frame(): Bitmap? = try { view?.getBitmap(wide, high) } catch (_: OutOfMemoryError) { null }

    fun end() {
        if (over) return
        stands()
        over = true
        unseen?.cancel()
        session.release()
        // Whoever waits for more of it is let go first: the player waits for them.
        road.end()
        // A view that still has it lets go of it as it leaves.
        val left = texture.takeIf { view == null }
        scope.launch(Dispatchers.IO) {
            player.release()
            surface?.release()
            left?.release()
        }
    }

    private companion object {
        private var begun = false

        /** Where they are while they play: what the app before this one left goes first. */
        fun folder(cache: File): File = File(cache, "chat-media").also {
            if (!begun) it.deleteRecursively()
            begun = true
            if (!it.isDirectory && !it.mkdirs()) throw IOException()
        }
    }
}

/** Where a film is seen. */
internal class FilmSeat(context: Context, private val at: ChatPlayed) : FrameLayout(context) {
    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        at.comes(this)
    }
    override fun onDetachedFromWindow() {
        super.onDetachedFromWindow()
        at.leaves(this)
    }
}
