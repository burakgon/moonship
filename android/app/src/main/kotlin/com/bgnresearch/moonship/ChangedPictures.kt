package com.bgnresearch.moonship

import android.content.Context
import android.graphics.BitmapFactory
import android.text.format.Formatter
import androidx.annotation.StringRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.bridge.Change
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.Repository
import com.bgnresearch.moonship.kit.Measure
import com.bgnresearch.moonship.kit.NameText
import com.bgnresearch.moonship.kit.Type
import java.io.File
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// A picture that changed has no lines to compare: it is seen as it was and as it is.

/** The two sides of a picture among a repository's changes, [first] as the last commit has it and [last] as it is now. */
internal class ChangedPicture private constructor(val name: String, private val first: Change, private val last: Change, val isNew: Boolean) {
    val isGone get() = last.status == 'D'

    /** Which sides it has: before, after. */
    val sides get() = listOf(false, true).filter { if (it) !isGone else !isNew }

    /** What the computer is asked for one of them by. */
    fun row(after: Boolean) = if (after) last else first

    companion object {
        private val KINDS = setOf("png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "avif", "ico", "bmp")

        /** That at the [path] of [repo]; none where it is not one that a phone draws. Staged in part it has two rows and is one picture all the same: what is
         * not staged of it, the last commit does not know by its name. */
        fun of(repo: Repository, path: String): ChangedPicture? {
            if (path.substringAfterLast('/').substringAfterLast('.', "").lowercase() !in KINDS) return null
            val rows = repo.changes.filter { it.path == path }
            val first = rows.firstOrNull { it.staged } ?: rows.firstOrNull() ?: return null
            return ChangedPicture(path.substringAfterLast('/'), first, rows.lastOrNull { !it.staged } ?: first, rows.any { it.untracked || it.status == 'A' })
        }
    }
}

/** What came of one side: the picture, or why there is none to see. */
private sealed interface PictureSide {
    class Shown(val file: File, val image: ImageBitmap, val wide: Int, val high: Int, val bytes: Long) : PictureSide
    class None(@StringRes val why: Int) : PictureSide
}

/** The page of a picture that changed, in the place of a file's lines. */
@Composable
internal fun ChangedPictureScreen(page: ReviewPage, view: PatchView, picture: ChangedPicture, expanded: Boolean, tools: @Composable () -> Unit, back: () -> Unit) {
    Column(Modifier.fillMaxSize()) {
        val folder = listOfNotNull(page.within, visibleText(view.file.path.substringBeforeLast('/', "")).ifEmpty { null }).joinToString(" · ")
        Top(visibleText(picture.name), folder.ifEmpty { null }, {
            Tool(if (expanded) G.X else G.ArrowLeft, t(R.string.back), enabled = !page.busy, onClick = back)
        }) { tools() }
        if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        ErrorNote(page.status?.let { t(it) }, if (page.uncertain) ({ page.refresh() }) else null)
        // Another connection has another word for the same picture: it is read by the page that is there.
        ChangedPictures(picture, { after -> page.picture(view, after) }, Modifier.weight(1f))
    }
}

/** As it was and as it is: beside each other where there is room, else under one another, each with its size in pixels and in bytes. A press looks at one
 * large, and a swipe there goes to the other. */
@Composable
private fun ChangedPictures(picture: ChangedPicture, read: suspend (Boolean) -> ByteArray?, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val longest = with(LocalDensity.current) { 1024.dp.roundToPx() }.coerceAtMost(3072)
    val folder = remember(picture) { File(File(context.cacheDir, "changed-pictures"), UUID.randomUUID().toString()) }
    val seen = remember(picture) { mutableStateMapOf<Boolean, PictureSide>() }
    var tries by remember(picture) { mutableIntStateOf(0) }
    var large by remember(picture) { mutableStateOf<Boolean?>(null) }
    DisposableEffect(folder) { onDispose { folder.deleteRecursively() } }
    LaunchedEffect(picture, tries) {
        for (after in picture.sides) if (seen[after] !is PictureSide.Shown) seen[after] = try {
            val bytes = read(after)
            if (bytes == null) PictureSide.None(R.string.changed_picture_none)
            else side(bytes, File(File(folder, if (after) "after" else "before"), picture.name), longest) ?: PictureSide.None(R.string.chat_picture_broken)
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: LinkException) {
            // One of before 0.54 does not know what it is asked.
            PictureSide.None(if (error.failure == Failure.Remote && error.detail == "malformed request") R.string.changed_picture_update else error.projectMessage())
        } catch (error: Exception) {
            PictureSide.None(error.projectMessage().let { if (it == R.string.project_old) R.string.changed_picture_update else it })
        }
    }
    @Composable fun Side(after: Boolean, place: Modifier) = Column(place, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val side = seen[after]
        Row(horizontalArrangement = Arrangement.spacedBy(Measure.gap), modifier = Modifier.semantics(mergeDescendants = true) { heading() }) {
            Text(t(title(picture, after)), Modifier.alignByBaseline(), color = ink.text, style = Type.heading)
            if (side is PictureSide.Shown) Text(measures(context, side), Modifier.alignByBaseline(), color = ink.muted, style = Type.small)
        }
        when (side) {
            is PictureSide.Shown -> Seen(side, t(R.string.chat_picture, visibleText(picture.name)), if (after) "changed-picture-after" else "changed-picture-before") { large = after }
            is PictureSide.None -> Column {
                NameText(t(side.why), color = ink.muted, style = Type.row)
                TextButton({ seen.remove(after); tries++ }, Modifier.heightIn(min = Measure.target).testTag("changed-picture-again")) { Text(t(R.string.retry)) }
            }
            null -> Box(Modifier.fillMaxWidth().heightIn(min = 120.dp), contentAlignment = Alignment.Center) { WorkSign(size = 22.dp) }
        }
    }
    BoxWithConstraints(modifier.fillMaxWidth().testTag("changed-pictures")) {
        val beside = picture.sides.size > 1 && maxWidth >= 560.dp
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = Measure.margin, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
            if (beside) Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) { for (after in picture.sides) Side(after, Modifier.weight(1f)) }
            else for ((at, after) in picture.sides.withIndex()) {
                if (at > 0) HorizontalDivider(color = ink.hairline)
                Side(after, Modifier.fillMaxWidth())
            }
        }
    }
    large?.let { first ->
        val there = remember(large) { picture.sides.filter { seen[it] is PictureSide.Shown } }
        if (first in there) ChangedLook(picture, there, first, { seen[it] as? PictureSide.Shown }) { large = null }
    }
}

@StringRes
private fun title(picture: ChangedPicture, after: Boolean) = when {
    picture.isNew -> R.string.step_lines_added
    picture.isGone -> R.string.changes_deleted
    after -> R.string.changed_picture_after
    else -> R.string.changed_picture_before
}

/** 1024 × 768 · 212 kB */
private fun measures(context: Context, side: PictureSide.Shown) = "${side.wide} × ${side.high} · " + Formatter.formatShortFileSize(context, side.bytes)

/** One side in the shape it has. One of a few pixels is not blown up. */
@Composable
private fun Seen(side: PictureSide.Shown, label: String, tag: String, open: () -> Unit) {
    val shape = RoundedCornerShape(8.dp)
    val shown = remember(side) { shownSize(side.wide, side.high) }
    Box(Modifier.widthIn(max = shown.first.dp).aspectRatio((side.wide.toFloat() / side.high).coerceIn(.05f, 20f)).clip(shape).seeThrough()
        .clickable(onClickLabel = t(R.string.foot_picture_open), role = Role.Button, onClick = open).semantics { contentDescription = label }.testTag(tag)
        .border(1.dp, ink.text.copy(alpha = .14f), shape), contentAlignment = Alignment.Center) {
        Image(side.image, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
    }
}

/** How large, at most, one of [wide] by [high] pixels stands on the page: as large as it is, no higher than 420, no smaller than 48. */
internal fun shownSize(wide: Int, high: Int): Pair<Float, Float> {
    val by = minOf(1f, 420f / high)
    val (w, h) = wide * by to high * by
    val up = maxOf(1f, 48f / maxOf(w, h))
    return w * up to h * up
}

/** What one sees through a picture that is clear in places: a grey between that of a light and of a dark page, so that neither black nor white lines are lost. */
private fun Modifier.seeThrough() = drawBehind {
    drawRect(Color(0xFF9E9E9E))
    val by = 8.dp.toPx()
    for (row in 0..(size.height / by).toInt()) for (column in (row % 2)..(size.width / by).toInt() step 2)
        drawRect(Color(0xFFB2B2B2), Offset(column * by, row * by), Size(by, by))
}

/** Written where Copy and Share find it, and read no larger than [longest]. None where it is nothing that this phone draws. */
private suspend fun side(bytes: ByteArray, file: File, longest: Int): PictureSide.Shown? {
    val size = withContext(Dispatchers.IO) {
        file.parentFile?.mkdirs()
        file.writeBytes(bytes)
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.path, bounds)
        if (bounds.outWidth < 1 || bounds.outHeight < 1) null else if (Darkroom.lies(file)) bounds.outHeight to bounds.outWidth else bounds.outWidth to bounds.outHeight
    } ?: return null
    val image = Darkroom.small(file, minOf(longest, maxOf(size.first, size.second))) ?: return null
    return PictureSide.Shown(file, image, size.first, size.second, bytes.size.toLong())
}

/** Those of the [sides] that are here, large over the app, the one that was pressed [first]. */
@Composable
private fun ChangedLook(picture: ChangedPicture, sides: List<Boolean>, first: Boolean, seen: (Boolean) -> PictureSide.Shown?, close: () -> Unit) {
    val pages = rememberPagerState(sides.indexOf(first).coerceAtLeast(0)) { sides.size }
    val scope = rememberCoroutineScope()
    var bars by remember { mutableStateOf(true) }
    var closer by remember { mutableStateOf(false) }
    val at = pages.currentPage.coerceIn(sides.indices)
    LaunchedEffect(at) { closer = false }
    LookFrame(closer, close, beside = { by -> scope.launch { pages.animateScrollToPage((at + by).coerceIn(sides.indices)) } },
        bar = { if (bars) LookBar(visibleText(picture.name), t(title(picture, sides[at])), seen(sides[at])?.file, close) }) {
        HorizontalPager(pages, Modifier.fillMaxSize(), userScrollEnabled = !closer) { page ->
            val side = seen(sides[page])
            var whole by remember { mutableStateOf(side?.image) }
            // Larger than the page needed it, for who comes closer.
            LaunchedEffect(side) { if (side != null && maxOf(side.wide, side.high) > maxOf(side.image.width, side.image.height)) Darkroom.large(side.file)?.let { whole = it } }
            LookZoom(whole, t(R.string.chat_picture, visibleText(picture.name)), "look-changed", side?.file, page == at, { closer = it }, { bars = !bars })
        }
    }
}
