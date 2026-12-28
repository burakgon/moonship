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
 * conversation, in a folder of its own in [root], by computer and conversation, and with it are the pictures of it that were seen; no backup takes any of it along. The words are sealed with a
 * [key] that this phone alone has. A copy that can't be read goes without a word: its computer has the conversation. */
internal class ChatCopies(private val root: File, private val key: suspend () -> SecretKey, private val io: CoroutineDispatcher = Dispatchers.IO.limitedParallelism(1),
    /** So much all of them take at most, and the pictures of one. */
    private val most: Long = BYTES, private val seen: Long = PICTURES) {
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
            require(file.length() in 30..LARGEST)
            val sealed = file.readBytes()
            require(sealed[0] == FORM)
            val cipher = Cipher.getInstance(SEAL)
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, sealed, 1, 12))
            cipher.updateAAD(name(computer, chat))
            val lines = InflaterInputStream(cipher.doFinal(sealed, 13, sealed.size - 13).inputStream()).bufferedReader().readLines()
            Copy(ChatHeld.of(lines), file.lastModified())
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            // Cut short, sealed for another phone, or of another form.
            file.delete()
            null
        }
    }

    /** Keeps what is [held] of [chat], as it was known [at] that time, in the place of what was kept before; that stays where this can't be written. */
    suspend fun write(computer: String, chat: String, held: ChatHeld, at: Long) {
        val lines = withContext(Dispatchers.Default) { held.lines(ITEMS, LETTERS) } ?: return
        withContext(io) {
            val file = said(computer, chat)
            val part = File(file.path + PART)
            try {
                val plain = ByteArrayOutputStream()
                DeflaterOutputStream(plain, Deflater(Deflater.BEST_SPEED)).bufferedWriter().use { out -> for (line in lines) out.append(line).append('\n') }
                val cipher = Cipher.getInstance(SEAL)
                cipher.init(Cipher.ENCRYPT_MODE, key())
                cipher.updateAAD(name(computer, chat))
                file.parentFile?.mkdirs()
                part.outputStream().use {
                    it.write(FORM.toInt())
                    it.write(cipher.iv)
                    it.write(cipher.doFinal(plain.toByteArray()))
                }
                part.setLastModified(at)
                val new = !file.exists()
                // The app may be ended at any moment: until here the one of before is there, and from here on this one.
                check(part.renameTo(file))
                if (new || first) letGo(place(computer, chat))
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                part.delete()
            }
        }
    }

    /** The copy of [chat] is how it still stood [at] that time. */
    suspend fun same(computer: String, chat: String, at: Long) = withContext(io) { said(computer, chat).let { if (it.isFile) it.setLastModified(at) } }

    /** Whether there is one of [chat]. */
    fun has(computer: String, chat: String): Boolean = said(computer, chat).isFile

    /** The file of what [chat] calls the picture [id], where that stayed here. */
    suspend fun picture(computer: String, chat: String, id: String): File? = withContext(io) { picturePlace(computer, chat, id).listFiles()?.singleOrNull() }

    /** Keeps the picture [id] of [chat], which came whole, as a file called [called]; none where it is too large for that, or can't be written. Those that came before it go once there are too many. */
    suspend fun keep(computer: String, chat: String, id: String, called: String, picture: ByteArrayOutputStream): File? = if (picture.size() > PICTURE) null else withContext(io) {
        val own = picturePlace(computer, chat, id)
        val part = File(own.path + PART)
        try {
            part.deleteRecursively()
            check(part.mkdirs())
            File(part, called).outputStream().use(picture::writeTo)
            own.deleteRecursively()
            check(part.renameTo(own))
            var room = seen
            for (one in own.parentFile?.listFiles().orEmpty().sortedByDescending { if (it == own) Long.MAX_VALUE else it.lastModified() }) {
                room -= bytes(one)
                if (room < 0) one.deleteRecursively()
            }
            letGo(place(computer, chat))
            File(own, called)
        } catch (_: Exception) {
            part.deleteRecursively()
            null
        }
    }

    /** Nothing of the conversations of [computer] stays on this phone. */
    suspend fun forget(computer: String) { withContext(io) { File(root, plain(computer)).deleteRecursively() } }

    /** Those of the longest ago go once there are too many of a computer, or all take too much, but never the [last] one; and what the app left half written as it was ended. */
    private fun letGo(last: File) {
        val all = root.listFiles().orEmpty().flatMap { computer -> computer.listFiles().orEmpty().toList() }
        if (first) for (one in all) (one.listFiles().orEmpty().toList() + File(one, SEEN).listFiles().orEmpty()).filter { it.name.endsWith(PART) }.forEach(File::deleteRecursively)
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
    /** What a copy is of: that of another conversation is not taken for it, wherever it lies. */
    private fun name(computer: String, chat: String) = "$computer/$chat".encodeToByteArray()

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
        /** No copy is as large: that is none. */
        private const val LARGEST = 32L shl 20
        private const val FORM: Byte = 1
        private const val SEAL = "AES/GCM/NoPadding"
        private const val SAID = "said"
        private const val SEEN = "pictures"
        private const val PART = ".new"

        private fun hash(name: String) = MessageDigest.getInstance("SHA-256").digest(name.encodeToByteArray()).joinToString("") { "%02x".format(it) }.take(32)

        /** A name for a folder: what is one already as it is. */
        fun plain(name: String): String = if (name.length in 1..80 && name.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it == '-' }) name else "x" + hash(name)
    }
}
