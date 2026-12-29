package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.ChatHeld
import java.io.ByteArrayOutputStream
import java.io.File
import java.security.MessageDigest
import java.util.zip.Deflater
import java.util.zip.DeflaterOutputStream
import java.util.zip.InflaterInputStream
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** The conversations of which this phone keeps a copy: one stands there as it is opened, before its computer has said a word, and also where that is not reached. A copy is the last part of a
 * conversation, in a folder of its own in [root], by computer and conversation, and with it are the pictures and the pages of it that were seen; no backup takes any of it along. All of it is
 * sealed with a [key] that this phone alone has. A copy that can't be read goes without a word: its computer has the conversation. */
internal class ChatCopies(private val root: File, private val key: suspend () -> SecretKey, private val io: CoroutineDispatcher = Dispatchers.IO.limitedParallelism(1),
    /** So much all of them take at most, and the pictures of one, and its pages. */
    private val most: Long = BYTES, private val seen: Long = PICTURES, private val drawn: Long = PAGES) {
    /** What was [held] of a conversation, and since [at], in ms, nothing more of it is known here. */
    class Copy(val held: ChatHeld, val at: Long)

    private val opens = Mutex()
    private var opened: SecretKey? = null
    private suspend fun key(): SecretKey = opens.withLock { opened ?: key.invoke().also { opened = it } }
    /** Nothing was looked through yet since the app began. */
    private var first = true

    /** The copy of [chat]; none where there is none, or none that can be read. */
    suspend fun read(computer: String, chat: String): Copy? = withContext(io) {
        val file = said(computer, chat)
        if (!file.isFile) return@withContext null
        try {
            Copy(ChatHeld.of(InflaterInputStream(file.opens(name(computer, chat)).inputStream()).bufferedReader().readLines()), file.lastModified())
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            // Cut short, sealed for another phone, or of another form.
            file.delete()
            null
        }
    }

    /** What was sealed in this file as the [name]; it throws where that is none of it, or was cut short, or is of another phone or another form. */
    private suspend fun File.opens(name: String): ByteArray {
        require(length() in 30..LARGEST)
        val sealed = readBytes()
        require(sealed[0] == FORM)
        val cipher = Cipher.getInstance(SEAL)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, sealed, 1, 12))
        cipher.updateAAD(name.encodeToByteArray())
        return cipher.doFinal(sealed, 13, sealed.size - 13)
    }

    private suspend fun File.seals(plain: ByteArray, name: String) {
        val cipher = Cipher.getInstance(SEAL)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        cipher.updateAAD(name.encodeToByteArray())
        parentFile?.mkdirs()
        outputStream().use {
            it.write(FORM.toInt())
            it.write(cipher.iv)
            it.write(cipher.doFinal(plain))
        }
    }

    /** Keeps what is [held] of [chat], as it was known [at] that time, in the place of what was kept before, and whether it does: that stays where this can't be written. */
    suspend fun write(computer: String, chat: String, held: ChatHeld, at: Long): Boolean {
        val lines = withContext(Dispatchers.Default) { held.lines(ITEMS, LETTERS) } ?: return false
        return withContext(io) {
            val file = said(computer, chat)
            val part = File(file.path + PART)
            try {
                val plain = ByteArrayOutputStream()
                DeflaterOutputStream(plain, Deflater(Deflater.BEST_SPEED)).bufferedWriter().use { out -> for (line in lines) out.append(line).append('\n') }
                part.seals(plain.toByteArray(), name(computer, chat))
                part.setLastModified(at)
                val new = !file.exists()
                // The app may be ended at any moment: until here the one of before is there, and from here on this one.
                check(part.renameTo(file))
                if (new || first) letGo(place(computer, chat))
                true
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                part.delete()
                false
            }
        }
    }

    /** The copy of [chat] is how it still stood [at] that time. */
    suspend fun same(computer: String, chat: String, at: Long) = withContext(io) { said(computer, chat).let { if (it.isFile) it.setLastModified(at) } }

    /** Whether there is one of [chat]. */
    fun has(computer: String, chat: String): Boolean = said(computer, chat).isFile

    /** What [chat] calls the picture [id], where that stayed here, opened as a file in the folder [into]: that one is for as long as it is looked at, and goes as whoever asked for it sees to that. */
    suspend fun picture(computer: String, chat: String, id: String, into: File): File? = withContext(io) {
        val own = picturePlace(computer, chat, id)
        if (!own.isFile) return@withContext null
        val plain = try { own.opens(name(computer, chat, id)) } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) {
            own.delete()
            return@withContext null
        }
        val name = plain.indexOf('\n'.code.toByte())
        try {
            into.mkdirs()
            File(into, String(plain, 0, name)).apply { outputStream().use { it.write(plain, name + 1, plain.size - name - 1) } }
        } catch (_: Exception) { null }
    }

    /** Keeps the picture [id] of [chat], which came whole and is [called] so; not where it is too large for that, or can't be written. Those that came before it go once there are too many. */
    suspend fun keep(computer: String, chat: String, id: String, called: String, picture: ByteArrayOutputStream): Unit = if (picture.size() > PICTURE) Unit else withContext(io) {
        val plain = ByteArrayOutputStream(picture.size() + 200)
        plain.write((called + "\n").encodeToByteArray())
        picture.writeTo(plain)
        puts(computer, chat, picturePlace(computer, chat, id), plain.toByteArray(), id, seen)
    }

    /** What stays of the pages of [chat] by the name [called], as it was given; nothing where that isn't here, or can't be read. */
    suspend fun page(computer: String, chat: String, called: String): ByteArray? = withContext(io) {
        val own = pagePlace(computer, chat, called)
        if (!own.isFile) return@withContext null
        try {
            InflaterInputStream(own.opens(name(computer, chat, "page $called")).inputStream()).readBytes().also { own.setLastModified(System.currentTimeMillis()) }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            own.delete()
            null
        }
    }

    /** Keeps [page] as what is [called] so of the pages of [chat]; not where it is too large for that, or can't be written. Those that were seen before it go once they are too many. */
    suspend fun keepPage(computer: String, chat: String, called: String, page: ByteArray): Unit = if (page.size > PAGE) Unit else withContext(io) {
        val plain = ByteArrayOutputStream()
        DeflaterOutputStream(plain, Deflater(Deflater.BEST_SPEED)).use { it.write(page) }
        puts(computer, chat, pagePlace(computer, chat, called), plain.toByteArray(), "page $called", drawn)
    }

    /** Seals [plain] as what is [called] so of [chat] in the file [own]. All that lie there have so much [space]. */
    private suspend fun puts(computer: String, chat: String, own: File, plain: ByteArray, called: String, space: Long) {
        val part = File(own.path + PART)
        try {
            part.seals(plain, name(computer, chat, called))
            check(part.renameTo(own))
            var room = space
            for (one in own.parentFile?.listFiles().orEmpty().sortedByDescending { if (it == own) Long.MAX_VALUE else it.lastModified() }) {
                room -= bytes(one)
                if (room < 0) one.deleteRecursively()
            }
            letGo(place(computer, chat))
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            part.delete()
        }
    }

    /** How much all of them take here. */
    suspend fun size(): Long = withContext(io) { bytes(root) }
    /** None stays; one that is opened again is kept again. Whether all are gone. */
    suspend fun clear(): Boolean = withContext(io) { root.listFiles().orEmpty().map(File::deleteRecursively).all { it } }

    /** Nothing of the conversations of [computer] stays on this phone. */
    suspend fun forget(computer: String) { withContext(io) { File(root, plain(computer)).deleteRecursively() } }

    /** Those of the longest ago go once there are too many of a computer, or all take too much, but never the [last] one; and what the app left half written as it was ended. */
    private fun letGo(last: File) {
        val all = root.listFiles().orEmpty().flatMap { computer -> computer.listFiles().orEmpty().toList() }
        if (first) for (one in all) for (place in listOf(one, File(one, SEEN), File(one, DRAWN))) place.listFiles().orEmpty().filter { it.name.endsWith(PART) }.forEach(File::deleteRecursively)
        first = false
        fun at(one: File) = if (one == last) Long.MAX_VALUE else File(one, SAID).lastModified()
        val count = HashMap<File?, Int>()
        var room = most
        for (one in all.sortedByDescending(::at)) {
            val number = (count[one.parentFile] ?: 0) + 1
            count[one.parentFile] = number
            room -= bytes(one)
            if (one != last && (number > MOST || room < 0)) one.deleteRecursively()
        }
    }

    private fun bytes(of: File) = of.walkBottomUp().filter { it.isFile }.sumOf { it.length() }

    private fun place(computer: String, chat: String) = File(File(root, plain(computer)), plain(chat))
    private fun said(computer: String, chat: String) = File(place(computer, chat), SAID)
    private fun picturePlace(computer: String, chat: String, id: String) = File(File(place(computer, chat), SEEN), hash(id))
    private fun pagePlace(computer: String, chat: String, called: String) = File(File(place(computer, chat), DRAWN), hash(called))
    /** What a copy is of, or [what] is with it, a picture or a page: that of another conversation is not taken for it, wherever it lies. */
    private fun name(computer: String, chat: String, what: String? = null) = "$computer/$chat" + if (what == null) "" else "/$what"

    companion object {
        /** So many of the last items of a conversation are kept, and so many letters of them. */
        const val ITEMS = 500
        const val LETTERS = 4 shl 20
        /** So many conversations of a computer, and so much of all. */
        const val MOST = 60
        const val BYTES = 384L shl 20
        /** So large a picture at most, and so much of those of one conversation. */
        const val PICTURE = 8 shl 20
        const val PICTURES = 64L shl 20
        /** So large a page at most, with its own pictures in it, and so much of those of one conversation as they lie here. */
        const val PAGE = 32 shl 20
        const val PAGES = 48L shl 20
        /** No copy is as large: that is none. */
        private const val LARGEST = 32L shl 20
        private const val FORM: Byte = 1
        private const val SEAL = "AES/GCM/NoPadding"
        private const val SAID = "said"
        private const val SEEN = "pictures"
        private const val DRAWN = "pages"
        private const val PART = ".new"

        private fun hash(name: String) = MessageDigest.getInstance("SHA-256").digest(name.encodeToByteArray()).joinToString("") { "%02x".format(it) }.take(32)

        /** A name for a folder: what is one already as it is. */
        fun plain(name: String): String = if (name.length in 1..80 && name.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it == '-' }) name else "x" + hash(name)
    }
}
