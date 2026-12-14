package com.bgnresearch.moonship.bridge

import java.nio.ByteBuffer
import java.nio.ByteOrder

/** The outer stream has a one-byte kind and two little-endian words. */
internal class Packet(val kind: Int, val id: Int, val body: ByteArray) {
    companion object {
        const val CHUNK = 32 * 1024

        fun make(kind: Int, id: Int, bytes: ByteArray = byteArrayOf()): ByteArray =
            ByteBuffer.allocate(9 + bytes.size).order(ByteOrder.LITTLE_ENDIAN)
                .put(kind.toByte()).putInt(id).putInt(bytes.size).put(bytes).array()

        fun request(request: Request, id: Int, open: Boolean = true): ByteArray {
            val frame = request.frame
            val parts = (frame.size + CHUNK - 1) / CHUNK
            val bytes = ByteBuffer.allocate(frame.size + 9 * (parts + if (open) 1 else 0))
                .order(ByteOrder.LITTLE_ENDIAN)
            if (open) bytes.put(1).putInt(id).putInt(0)
            var i = 0
            while (i < frame.size) {
                val n = minOf(CHUNK, frame.size - i)
                bytes.put(2).putInt(id).putInt(n).put(frame, i, n)
                i += n
            }
            return bytes.array()
        }
    }
}

/** Grow from received bytes. Never allocate a peer's advertised frame size up front. */
internal class ByteQueue {
    private var buffer = ByteArray(0)
    private var head = 0
    var available: Int = 0
        private set

    fun append(bytes: ByteArray, size: Int = bytes.size) {
        val used = size + available
        verify(size in 0..bytes.size && used in 0..(65 * MIB), Failure.Overflow)
        if (buffer.size < used) {
            val next = ByteArray(minOf(65 * MIB, maxOf(used, buffer.size * 2, 256)))
            buffer.copyInto(next, 0, head, head + available)
            buffer = next
            head = 0
        } else if (buffer.size - head < used) {
            buffer.copyInto(buffer, 0, head, head + available)
            head = 0
        }
        bytes.copyInto(buffer, head + available, 0, size)
        available = used
    }

    private fun int(at: Int): Int {
        val i = head + at
        return (buffer[i].toInt() and 255) or ((buffer[i + 1].toInt() and 255) shl 8) or
            ((buffer[i + 2].toInt() and 255) shl 16) or (buffer[i + 3].toInt() shl 24)
    }

    private fun take(header: Int, size: Int): ByteArray {
        val result = buffer.copyOfRange(head + header, head + header + size)
        head += header + size
        available -= header + size
        if (available == 0) {
            head = 0
            if (buffer.size > 256 * 1024) buffer = ByteArray(0)
        }
        return result
    }

    fun packet(): Packet? {
        if (available < 9) return null
        val size = int(5)
        verify(size in 0..Packet.CHUNK)
        if (available < size + 9) return null
        return Packet(buffer[head].toInt() and 255, int(1), take(9, size))
    }

    fun frame(maximum: Int = 64 * MIB): ByteArray? {
        if (available < 4) return null
        val size = int(0)
        verify(size in 1..maximum)
        if (available < size + 4) return null
        return take(4, size)
    }
}
