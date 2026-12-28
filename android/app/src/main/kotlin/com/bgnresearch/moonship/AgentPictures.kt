package com.bgnresearch.moonship

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.os.Build
import androidx.core.graphics.createBitmap
import androidx.core.graphics.scale
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** Pictures as an agent is shown them (0.48). No model is shown a HEIC, as many phones keep their photos, nor an AVIF, a TIFF or a BMP, and a
 * provider refuses the whole message that has one: a JPEG of it leaves the phone, upright. A PNG, a JPEG or a WebP goes as it is, and one that is too large as a smaller one of its
 * kind (0.51); a GIF, which may move, in any case. */
internal object AgentPictures {
    /** The longest edge of one, in pixels: with more than twenty pictures in a conversation a provider refuses all that is said there from then on where one of them is larger. A smaller
     * picture is not made larger. */
    private const val LONGEST = 2000
    /** None is made of a picture with more pixels. */
    private const val MOST = 64L shl 20
    private const val QUALITY = 85
    private val HEIC = setOf("heic", "heix", "heim", "heis", "hevc", "hevx", "mif1", "msf1")
    private val AVIF = setOf("avif", "avis")
    /** How long the head of a BMP says that it is. */
    private val BMP = setOf(12, 40, 52, 56, 64, 108, 124)
    private val one = Mutex()

    /** Whether no model is shown a picture that begins so, whatever its name says. False for any other file, too. */
    fun unshown(head: ByteArray): Boolean {
        fun says(from: Int, words: String) = head.size >= from + words.length && words.indices.all { head[from + it] == words[it].code.toByte() }
        return when {
            says(4, "ftyp") -> {
                // Its own name, and after a number those it goes by, too.
                val end = minOf(head.size, ByteBuffer.wrap(head).int)
                (8..end - 4 step 4).any { String(head, it, 4, Charsets.ISO_8859_1) in HEIC + AVIF }
            }
            says(0, "BM") -> head.size >= 18 && ByteBuffer.wrap(head).order(ByteOrder.LITTLE_ENDIAN).getInt(14) in BMP
            else -> says(0, "II*\u0000") || says(0, "MM\u0000*")
        }
    }

    fun unshown(file: File): Boolean = unshown(head(file))

    /** The kind of a picture that is made smaller here, by how it begins. One that moves would stand still then. */
    fun kind(head: ByteArray): Bitmap.CompressFormat? {
        fun says(from: Int, vararg bytes: Int) = head.size >= from + bytes.size && bytes.indices.all { head[from + it] == bytes[it].toByte() }
        fun says(from: Int, words: String) = says(from, *words.map(Char::code).toIntArray())
        return when {
            says(0, 0x89, 0x50, 0x4e, 0x47) -> Bitmap.CompressFormat.PNG
            says(0, 0xff, 0xd8, 0xff) -> Bitmap.CompressFormat.JPEG
            says(0, "RIFF") && says(8, "WEBP") -> if (says(12, "VP8X") && head.size > 20 && head[20].toInt() and MOVES != 0) null else
                if (Build.VERSION.SDK_INT >= 30) Bitmap.CompressFormat.WEBP_LOSSY else @Suppress("DEPRECATION") Bitmap.CompressFormat.WEBP
            else -> null
        }
    }

    private fun head(file: File) = file.inputStream().use { input ->
        val head = ByteArray(256)
        var got = 0
        while (got < head.size) got += input.read(head, got, head.size - got).takeIf { it > 0 } ?: break
        head.copyOf(got)
    }

    /** How large the one is that is made of a picture; null where it has too many pixels to be read here. */
    fun size(width: Int, height: Int): Pair<Int, Int>? {
        val longest = maxOf(width, height)
        if (longest < 1 || width.toLong() * height > MOST) return null
        if (longest <= LONGEST) return width to height
        fun part(edge: Int) = ((edge.toLong() * LONGEST + longest / 2) / longest).toInt().coerceAtLeast(1)
        return part(width) to part(height)
    }

    /** Makes the JPEG of the picture in [from] at [to], beside the screen's own work and one at a time. False where none can be made. */
    suspend fun jpeg(from: File, to: File): Boolean = one.withLock {
        withContext(Dispatchers.Default) {
            try { make(from, to) } catch (_: Exception) { false } catch (_: OutOfMemoryError) { false }
        }
    }

    /** Makes a smaller one of its kind at [to] of a picture that is too large. False where it is not, or where none can be made: then it goes as it is. */
    suspend fun smaller(from: File, to: File): Boolean = one.withLock {
        withContext(Dispatchers.Default) {
            try { shrink(from, to) } catch (_: Exception) { false } catch (_: OutOfMemoryError) { false }
        }
    }

    private fun shrink(from: File, to: File): Boolean {
        val kind = kind(head(from)) ?: return false
        val told = bounds(from)
        if (maxOf(told.outWidth, told.outHeight) <= LONGEST) return false
        val seen = read(from) ?: return false
        return to.outputStream().use { seen.compress(kind, QUALITY, it) }
    }

    private fun make(from: File, to: File): Boolean {
        val seen = read(from) ?: return false
        // On white where one can see through it.
        val flat = if (!seen.hasAlpha()) seen else createBitmap(seen.width, seen.height).also { paper ->
            Canvas(paper).run {
                drawColor(Color.WHITE)
                drawBitmap(seen, 0f, 0f, null)
            }
        }
        return to.outputStream().use { flat.compress(Bitmap.CompressFormat.JPEG, QUALITY, it) }
    }

    /** The main picture of a file, as it is seen. */
    private fun read(file: File): Bitmap? {
        if (Build.VERSION.SDK_INT >= 28) return ImageDecoder.decodeBitmap(ImageDecoder.createSource(file)) { decoder, info, _ ->
            val (width, height) = size(info.size.width, info.size.height) ?: throw IOException()
            decoder.setTargetSize(width, height)
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
        }
        val told = bounds(file)
        val (width, height) = size(told.outWidth, told.outHeight) ?: return null
        var part = 1
        while (told.outWidth / (part * 2) >= width) part *= 2
        val seen = BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = part })?.scale(width, height) ?: return null
        // As it was held: what tells of that is not in the one that is made.
        val turned = Darkroom.turned(file)
        return if (turned.isIdentity) seen else Bitmap.createBitmap(seen, 0, 0, seen.width, seen.height, turned, true)
    }

    private fun bounds(file: File) = BitmapFactory.Options().apply {
        inJustDecodeBounds = true
        BitmapFactory.decodeFile(file.path, this)
    }

    /** The bit of a WebP's head that says it moves. */
    private const val MOVES = 2
}
