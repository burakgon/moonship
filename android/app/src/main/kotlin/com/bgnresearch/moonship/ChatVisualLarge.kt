package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Bitmap
import android.os.SystemClock
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.PageHead
import com.bgnresearch.moonship.kit.PageMenu
import java.io.Closeable
import java.io.File
import kotlin.math.min
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A page that an agent drew, over the whole screen. Its view stays as the phone is turned or folded. */
internal class PageLarge(val room: ChatRoom, val page: ChatVisual) : Panel, Closeable {
    override val subject = listOf("page", room, page.file)
    var web by mutableStateOf<PageWeb?>(null)
        private set
    /** It stopped, and once more soon after it was loaded again. */
    var stopped by mutableStateOf(false)
        private set
    private val stops = PageStops()
    /** It was left: whatever is still drawn of its screen makes no new one. */
    private var over = false

    /** [shown] stands there, in this [look]. */
    fun shows(shown: VisualPage, look: PageLook, context: Context, net: PageNet) {
        if (over) return
        val now = web
        if (now != null && !now.stopped && now.page.stamp == shown.stamp) return now.draw(look)
        if (now?.stopped == true && !now.spared && !stops.again(SystemClock.uptimeMillis())) stopped = true
        now?.close()
        web = if (stopped) null else PageWeb(context, shown, net, look, large = true)
    }

    fun again() {
        stops.forget()
        stopped = false
    }

    override fun close() {
        over = true
        web?.close()
        web = null
    }
}

@Composable
internal fun PageLargeScreen(fleet: Fleet, large: PageLarge) {
    val (room, one) = large.room to large.page
    val shown = room.visuals.of(one.file)
    val page = shown.page
    val look = pageLook()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var pressed by remember { mutableStateOf<PressedLink?>(null) }
    var able by remember { mutableStateOf<Boolean?>(null) }
    LaunchedEffect(Unit) { able = PageWeb.begins(context) }
    DisposableEffect(room, one.file) {
        room.visuals.comes(one.file, "large", written = false)
        onDispose { room.visuals.goes(one.file, "large") }
    }
    val web = large.web
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(web, lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                delay(ChatPages.ASKS)
                web?.asks()
            }
        }
    }
    LifecycleStartEffect(web) {
        web?.looked(true)
        onStopOrDispose { web?.looked(false) }
    }
    if (page != null && able == true && !large.stopped) SideEffect { large.shows(page, look, context, room.host.app.pageNet) }
    // One that stopped is loaded once more.
    LaunchedEffect(web?.stopped) { if (web?.stopped == true && page != null) large.shows(page, look, context, room.host.app.pageNet) }
    SideEffect { web?.link = { fleet.press(it, room.host, context) { asked -> pressed = asked } } }
    val title = visibleText(one.title)
    Column(Modifier.fillMaxSize().background(chatGround())) {
        PageHead(title, back = { fleet.back() }, tag = "page-large") {
            if (web != null) PageMenu("page-large-more") {
                group {
                    item(t(R.string.page_share), G.Share2, "page-share", enabled = web.drawn) {
                        scope.launch { hands(context, pageFile(one.title, "html")) { it.writeText(web.page.html) } }
                    }
                    item(t(R.string.page_picture), G.Image, "page-picture", enabled = web.drawn) {
                        scope.launch {
                            // Where all of it is too much for this phone, what is seen of it.
                            val picture = web.whole() ?: web.picture() ?: return@launch
                            hands(context, pageFile(one.title, "png")) { file -> file.outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) } }
                        }
                    }
                }
            }
        }
        Box(Modifier.fillMaxWidth().weight(1f), Alignment.Center) {
            when {
                able == false -> PageCard(one, t(R.string.web_missing), Modifier.align(Alignment.TopCenter).padding(Measure.margin))
                large.stopped -> PageCard(one, t(R.string.page_stopped), Modifier.align(Alignment.TopCenter).padding(Measure.margin), t(R.string.chat_try_again), large::again)
                else -> {
                    if (web?.drawn != true) PageTurns()
                    if (web != null) key(web) { PageView(web, Modifier.fillMaxSize().alpha(if (web.drawn) 1f else 0f).testTag(if (web.drawn) "page-large-web" else "page-loads")) }
                }
            }
        }
    }
    pressed?.let { LinkQuestion(it) { pressed = null } }
}

/** A page called [title] as the name of a file: without the signs that some system has a meaning for, and as short as a name has to be in any writing. */
internal fun pageFile(title: String, kind: String): String {
    val said = visibleText(title).map { if (it in "/\\:*?\"<>|\uFFFD") '-' else it }.joinToString("")
    val short = said.substring(0, said.offsetByCodePoints(0, min(FILE_SIGNS, said.codePointCount(0, said.length))))
    return short.trim(' ', '.').ifEmpty { "Moonship" } + "." + kind
}

/** So many signs of a title are in the name of its file. */
private const val FILE_SIGNS = 50

/** Gives a file called [name], which [write] makes, to an app that the person chooses. */
private suspend fun hands(context: Context, name: String, write: (File) -> Unit) = try {
    val shared = SharedDocument.create(context, name)
    withContext(Dispatchers.IO) { write(shared.file) }
    shared.present(context, share = true)
} catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {}
