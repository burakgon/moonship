package com.bgnresearch.moonship

import java.io.File
import java.math.BigInteger
import java.security.MessageDigest
import java.util.Base64
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec
import org.json.JSONException
import org.json.JSONObject

/** What a computer locked for this phone alone, on its way through a relay and Google, who can read none of it: a byte of kind, twelve that no other box of its key has, the cipher of
 * ChaCha20-Poly1305 (RFC 8439) and its tag. */
internal class AlertBox private constructor(private val bytes: ByteArray) {
    /** When it was locked, in microseconds since 1970 by its sender's clock. For one key it only ever rises. */
    val count: Long = (1..8).fold(0L) { all, at -> all shl 8 or (bytes[at].toLong() and 0xff) }

    /** What is in it; none where [key] is not the one it was locked with, or a letter of it was changed. */
    fun open(key: ByteArray): JSONObject? = ChaChaBox.open(key, bytes.copyOfRange(1, 13), bytes.copyOfRange(13, bytes.size), bytes.copyOfRange(0, 1))?.let {
        try { JSONObject(it.decodeToString(throwOnInvalidSequence = true)) } catch (_: JSONException) { null } catch (_: java.nio.charset.CharacterCodingException) { null }
    }

    companion object {
        private val SIZES = setOf(541, 1_053, 2_077)

        fun of(text: String): AlertBox? {
            if (text.length > 4_096) return null
            val bytes = try { Base64.getDecoder().decode(text) } catch (_: IllegalArgumentException) { return null }
            return if (bytes.size in SIZES && bytes[0] == 1.toByte()) AlertBox(bytes) else null
        }

        /** What the alert of something is known by, so that a later one takes its place. */
        fun mark(key: ByteArray, of: String): String = Mac.getInstance("HmacSHA256").apply { init(SecretKeySpec(key, "HmacSHA256")) }.doFinal(of.encodeToByteArray()).take(16)
            .joinToString("") { "%02x".format(it.toInt() and 0xff) }
    }
}

/** ChaCha20-Poly1305 as RFC 8439 has it, to open with: Android's own came with its version 9. */
internal object ChaChaBox {
    fun open(key: ByteArray, nonce: ByteArray, sealed: ByteArray, beside: ByteArray): ByteArray? {
        if (key.size != 32 || nonce.size != 12 || sealed.size < 16) return null
        val cipher = sealed.copyOf(sealed.size - 16)
        val once = block(key, 0, nonce).copyOf(32)
        val tag = poly(once, padded(beside) + padded(cipher) + length(beside.size) + length(cipher.size))
        if (!MessageDigest.isEqual(tag, sealed.copyOfRange(sealed.size - 16, sealed.size))) return null
        val out = ByteArray(cipher.size)
        for (at in cipher.indices step 64) {
            val stream = block(key, at / 64 + 1, nonce)
            for (i in at until minOf(at + 64, cipher.size)) out[i] = (cipher[i].toInt() xor stream[i - at].toInt()).toByte()
        }
        return out
    }

    private fun padded(bytes: ByteArray) = bytes.copyOf((bytes.size + 15) / 16 * 16)
    private fun length(size: Int) = ByteArray(8) { (size.toLong() ushr (8 * it)).toByte() }
    private fun word(bytes: ByteArray, at: Int) = (0..3).fold(0) { all, i -> all or ((bytes[at + i].toInt() and 0xff) shl (8 * i)) }

    private fun block(key: ByteArray, counter: Int, nonce: ByteArray): ByteArray {
        val start = IntArray(16)
        intArrayOf(0x61707865, 0x3320646e, 0x79622d32, 0x6b206574).copyInto(start)
        for (i in 0..7) start[4 + i] = word(key, i * 4)
        start[12] = counter
        for (i in 0..2) start[13 + i] = word(nonce, i * 4)
        val now = start.copyOf()
        fun quarter(a: Int, b: Int, c: Int, d: Int) {
            now[a] += now[b]; now[d] = (now[d] xor now[a]).rotateLeft(16)
            now[c] += now[d]; now[b] = (now[b] xor now[c]).rotateLeft(12)
            now[a] += now[b]; now[d] = (now[d] xor now[a]).rotateLeft(8)
            now[c] += now[d]; now[b] = (now[b] xor now[c]).rotateLeft(7)
        }
        repeat(10) {
            quarter(0, 4, 8, 12); quarter(1, 5, 9, 13); quarter(2, 6, 10, 14); quarter(3, 7, 11, 15)
            quarter(0, 5, 10, 15); quarter(1, 6, 11, 12); quarter(2, 7, 8, 13); quarter(3, 4, 9, 14)
        }
        return ByteArray(64) { ((now[it / 4] + start[it / 4]) ushr (8 * (it % 4))).toByte() }
    }

    /** A box is two kilobytes at most, so that numbers of any length do. */
    private fun poly(key: ByteArray, text: ByteArray): ByteArray {
        fun number(bytes: ByteArray) = BigInteger(1, bytes.reversedArray())
        val prime = BigInteger.ONE.shiftLeft(130) - BigInteger.valueOf(5)
        val r = number(key.copyOf(16)).and(BigInteger("0ffffffc0ffffffc0ffffffc0fffffff", 16))
        var sum = BigInteger.ZERO
        for (at in text.indices step 16) sum = ((sum + number(text.copyOfRange(at, minOf(at + 16, text.size)) + 1.toByte())) * r).mod(prime)
        val bytes = (sum + number(key.copyOfRange(16, 32))).toByteArray().reversedArray()
        return ByteArray(16) { bytes.getOrElse(it) { 0 } }
    }
}

/** The boxes of one key that came already. Whoever kept one can hand it over again days later, and "needs your approval" would ring as new: one that was here before, or that is older than
 * the system goes on trying, is as good as one that no key opens. Looked up and written down in one step. */
internal class AlertCounts(private val folder: File) {
    /** Whether the box of this [count] is new for the key named [name], at [now] in microseconds by its sender's clock. Where that cannot be written down nobody can say so. */
    fun takes(name: String, count: Long, now: Long): Boolean = synchronized(LOCK) {
        val file = File(folder, name)
        val kept = try { if (file.isFile) file.readText().split(' ').mapNotNull(String::toLongOrNull) else emptyList() } catch (_: java.io.IOException) { return false }
        // The first is the highest that was let go of: what is not above it is too old, whatever this phone's clock says by now.
        val floor = kept.firstOrNull() ?: 0L
        val seen = kept.drop(1)
        if (count <= floor || count in seen || count < now - LATE) return false
        val all = (seen + count).sorted()
        val gone = all.filter { it < now - LATE } + all.filter { it >= now - LATE }.dropLast(MOST)
        val next = listOf(maxOf(floor, gone.maxOrNull() ?: 0L)) + all.filter { it > (gone.maxOrNull() ?: 0L) }
        try {
            folder.mkdirs()
            val new = File(folder, "$name.new")
            new.writeText(next.joinToString(" "))
            new.renameTo(file)
        } catch (_: java.io.IOException) { false }
    }

    fun forget(name: String) { synchronized(LOCK) { File(folder, name).delete() } }

    private companion object {
        val LOCK = Any()
        const val LATE = 25 * 3_600_000_000L
        const val MOST = 13_500
    }
}
