package com.bgnresearch.moonship

import android.graphics.BitmapFactory
import android.text.format.Formatter
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity

import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.kit.lowWindow
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// A picture that goes with words is seen for what it is: large enough to be told from another one, and whole at a press, before it is sent.

/** Whether [file] is one that this phone draws. */
internal val ChatFile.isPicture get() = pasted == null && type.startsWith("image/")

/** How large a picture stands over the words: so [high], and as wide as it is, between a tall one that is cut and one that lies. */
internal fun attachedWidth(wide: Int, high: Int, tile: Dp): Dp = if (wide <= 0 || high <= 0) tile else (tile * (wide.toFloat() / high)).coerceIn(tile * .75f, tile * 1.5f)

/** One of them, with its way out in its corner. */
@Composable
internal fun AttachedPicture(file: ChatFile, open: () -> Unit, remove: () -> Unit) {
    val large = Formatter.formatShortFileSize(LocalContext.current, file.size)
    val longest = with(LocalDensity.current) { (TILE * 2.5f).roundToPx() }
    val picture by produceState<Seen?>(null, file) { value = Seen(Darkroom.small(file.file, longest)) }
    val opens = t(R.string.foot_picture_open)
    // A phone that lies keeps its height for the words: there it is no higher than a file is, with its name and its way out beside it.
    if (lowWindow) return Enclosed(file.name, large, { Drawn(picture) }, Modifier.testTag("picture-${file.name}"), open, opens, remove)
    val size by produceState(0 to 0, file) { value = withContext(Dispatchers.IO) { pixels(file.file) } }
    AttachedTile(file, t(R.string.chat_picture, visibleText(file.name)) + ", " + large, size.first, size.second, "picture", remove,
        Modifier.clickable(onClickLabel = opens, role = Role.Button, onClick = open)) { Drawn(picture) }
}

/** What goes with the words as it looks, in the shape it has, [wide] by [high], and [said] to who hears the screen; its way out is in its corner. */
@Composable
internal fun AttachedTile(file: ChatFile, said: String, wide: Int, high: Int, tag: String, remove: () -> Unit, press: Modifier = Modifier, look: @Composable BoxScope.() -> Unit) {
    val takesOut = t(R.string.foot_remove, file.name)
    Box(Modifier.size(attachedWidth(wide, high, TILE), TILE)) {
        Box(Modifier.fillMaxSize().clip(RoundedCornerShape(CORNER)).background(ink.text.copy(alpha = .08f)).then(press).testTag("$tag-${file.name}")
            .clearAndSetSemantics { contentDescription = said }, contentAlignment = Alignment.Center, content = look)
        // Small to the eye, over the picture's corner, and a finger wide.
        Box(Modifier.align(Alignment.TopEnd).size(OUT).clickable(role = Role.Button, onClick = remove).semantics { contentDescription = takesOut }.testTag("$tag-out-${file.name}"),
            contentAlignment = Alignment.TopEnd) {
            Box(Modifier.padding(4.dp).size(20.dp).clip(CircleShape).background(Color.Black.copy(alpha = .62f)), contentAlignment = Alignment.Center) { Glyph(G.X, tint = Color.White, size = 12.dp) }
        }
    }
}

/** One that was read, or could not be. */
private class Seen(val picture: ImageBitmap?)

@Composable
private fun Drawn(seen: Seen?) {
    if (seen == null) return
    if (seen.picture == null) Glyph(G.File, tint = ink.muted, size = 18.dp) else Image(seen.picture, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
}

/** Those of [files] that are pictures, large over the app, the one that was pressed [first]: a swipe goes to the next, two fingers come closer, down closes. */
@Composable
internal fun AttachedLook(files: List<ChatFile>, first: ChatFile, close: () -> Unit) {
    // Those there were when it was pressed: one that goes meanwhile moves none of the others.
    val pictures = remember { files.filter { it.isPicture }.ifEmpty { listOf(first) } }
    val pages = rememberPagerState(pictures.indexOf(first).coerceAtLeast(0)) { pictures.size }
    val scope = rememberCoroutineScope()
    var bars by remember { mutableStateOf(true) }
    var closer by remember { mutableStateOf(false) }
    val at = pages.currentPage.coerceIn(pictures.indices)
    LaunchedEffect(at) { closer = false }
    LookFrame(closer, close, beside = { by -> scope.launch { pages.animateScrollToPage((at + by).coerceIn(pictures.indices)) } },
        bar = { if (bars) LookBar(visibleText(pictures[at].name), if (pictures.size > 1) t(R.string.chat_picture_place, at + 1, pictures.size) else null, pictures[at].file, close) }) {
        HorizontalPager(pages, Modifier.fillMaxSize(), userScrollEnabled = !closer) { page ->
            val file = pictures[page]
            var image by remember { mutableStateOf<ImageBitmap?>(null) }
            var broken by remember { mutableStateOf(false) }
            LaunchedEffect(file) {
                image = Darkroom.large(file.file)
                broken = image == null
            }
            LookZoom(image, t(R.string.chat_picture, visibleText(file.name)), "look-attached", file.file, page == at, { closer = it }, { bars = !bars }, if (broken) t(R.string.chat_picture_broken) else null)
        }
    }
}

/** How wide and how high it is as it was held. */
private fun pixels(file: File): Pair<Int, Int> {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file.path, bounds)
    return if (Darkroom.lies(file)) bounds.outHeight to bounds.outWidth else bounds.outWidth to bounds.outHeight
}

private val TILE = 64.dp

private val OUT = 36.dp
private val CORNER = 14.dp
