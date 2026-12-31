package com.bgnresearch.moonship.bridge

import androidx.media3.common.util.UnstableApi
import androidx.media3.container.NalUnitUtil
import java.nio.ByteBuffer

/** Android expects distinct SPS and PPS buffers with Annex B start codes.
 * Validate every sequence against the approved header before configuring
 * a decoder, including any parameter sets repeated in a keyframe. */
class AvcFormat private constructor(
    private val setup: List<ByteArray>,
    private val sequence: ByteArray,
    private val picture: ByteArray,
    val width: Int,
    val height: Int,
) {
    private fun config(bytes: ByteArray): ByteBuffer = ByteBuffer.allocateDirect(bytes.size).apply {
        put(bytes)
        flip()
    }
    fun sequenceBuffer(): ByteBuffer = config(sequence)
    fun pictureBuffer(): ByteBuffer = config(picture)

    private fun matches(next: List<ByteArray>) =
        next.size == setup.size && next.indices.all { setup[it].contentEquals(next[it]) }

    internal fun includes(bytes: ByteArray, offset: Int, length: Int): Boolean = setup.any { value ->
        value.size == length && value.indices.all { value[it] == bytes[offset + it] }
    }

    companion object {
        private fun List<ByteArray>.annex(): ByteArray {
            val joined = ByteBuffer.allocate(sumOf { 4 + it.size })
            for (unit in this) joined.putInt(1).put(unit)
            return joined.array()
        }

        @androidx.annotation.OptIn(UnstableApi::class)
        internal fun parse(header: VideoHeader?, setup: List<ByteArray>, previous: AvcFormat?): AvcFormat {
            if (previous != null && (setup.isEmpty() || previous.matches(setup))) return previous
            val sps = mutableListOf<ByteArray>()
            val pps = mutableListOf<ByteArray>()
            val ids = mutableSetOf<Int>()
            val pictures = mutableSetOf<Int>()
            var (width, height) = (header?.width ?: 0) to (header?.height ?: 0)
            try {
                for (unit in setup) {
                    verify(unit.isNotEmpty() && unit[0] >= 0)
                    when (unit[0].toInt() and 31) {
                        7 -> {
                            val info = NalUnitUtil.parseSpsNalUnit(unit, 0, unit.size)
                            if (width == 0) {
                                width = info.width
                                height = info.height
                            }
                            verify(info.width == width && info.height == height && width in 16..4096 && height in 16..4096)
                            verify(info.seqParameterSetId in 0..31 && ids.add(info.seqParameterSetId))
                            verify(info.maxNumRefFrames in 0..16)
                            sps += unit
                        }
                        8 -> pps += unit
                        else -> throw LinkException(Failure.Invalid)
                    }
                }
                verify(sps.isNotEmpty() && pps.isNotEmpty())
                for (unit in pps) {
                    val info = NalUnitUtil.parsePpsNalUnit(unit, 0, unit.size)
                    verify(info.seqParameterSetId in ids && info.picParameterSetId in 0..255 && pictures.add(info.picParameterSetId))
                }
            } catch (_: RuntimeException) {
                throw LinkException(Failure.Invalid)
            }
            return AvcFormat(setup, sps.annex(), pps.annex(), width, height)
        }
    }
}

/** Owned, bounded access unit. Replace the four-byte AVCC lengths in
 * place so the only other full-frame copy is into the codec input buffer. */
class VideoFrame private constructor(
    val number: Long,
    val micros: Long,
    val format: AvcFormat,
    val sync: Boolean,
    private val bytes: ByteArray,
    private val start: Int,
) {
    val size get() = bytes.size - start
    fun copyTo(buffer: ByteBuffer) {
        verify(buffer.remaining() >= size, Failure.Overflow)
        buffer.put(bytes, start, size)
    }

    companion object {
        const val MAXIMUM = 6 * MIB
        /** Without a [header] the picture says itself how large it is, and whoever reads it which number it was to have ([DevicePictures]). */
        internal fun decode(
            header: VideoHeader?, bytes: ByteArray, expected: Long?, previous: AvcFormat?,
        ): VideoFrame {
            verify(bytes.size in 22..MAXIMUM)
            val body = ByteBuffer.wrap(bytes)
            val number = body.long
            val micros = body.long
            val count = body.get().toInt() and 0xff
            verify(number > 0 && (expected == null || number == expected) && micros in 0 until Long.MAX_VALUE)
            verify(count == 0 || count in 2..8)
            val setup = List(count) {
                verify(body.remaining() >= 2)
                val length = body.short.toInt() and 0xffff
                verify(length <= 8192, Failure.Overflow)
                verify(length in 1..body.remaining())
                ByteArray(length).also(body::get)
            }
            val format = AvcFormat.parse(header, setup, previous)
            val start = body.position()
            var units = 0
            var picture = false
            while (body.hasRemaining()) {
                verify(body.remaining() >= 5 && ++units <= 4096)
                val field = body.position()
                val length = body.int
                verify(length in 1..body.remaining())
                val offset = body.position()
                val nal = bytes[offset].toInt()
                verify(nal >= 0)
                when (nal and 31) {
                    1, 5 -> picture = true
                    6, 9, 10, 11, 12 -> Unit
                    7, 8 -> verify(format.includes(bytes, offset, length))
                    else -> throw LinkException(Failure.Invalid)
                }
                body.putInt(field, 1)
                body.position(offset + length)
            }
            verify(picture)
            return VideoFrame(number, micros, format, setup.isNotEmpty(), bytes, start)
        }
    }
}

internal class VideoReader(
    private val pipe: BytePipe, private val header: VideoHeader, private val clock: () -> Long = System::nanoTime,
) {
    private val prefix = ByteBuffer.allocate(4)
    private val receipt = ByteBuffer.allocate(8)
    private var format: AvcFormat? = null
    private var expected = 1L
    private var waiting: VideoFrame? = null
    @Volatile var progress: Long? = null
        private set

    private fun read(bytes: ByteArray) {
        var offset = 0
        while (offset < bytes.size) {
            val received = pipe.read(bytes, offset)
            verify(received in 1..bytes.size - offset, Failure.Ended)
            offset += received
            if (header.idleSignals && progress != null) progress = clock()
        }
    }

    private fun send(number: Long) = pipe.write(receipt.putLong(0, number).array())

    fun next(): VideoFrame {
        verify(waiting == null)
        while (true) {
            read(prefix.array())
            val size = prefix.getInt(0)
            if (size == 0) {
                verify(header.idleSignals && progress != null)
                send(0)
                continue
            }
            verify(size in 22..VideoFrame.MAXIMUM, Failure.Overflow)
            val data = ByteArray(size)
            read(data)
            val frame = VideoFrame.decode(header, data, expected, format)
            format = frame.format
            waiting = frame
            progress = clock()
            return frame
        }
    }

    /** The host requires one ordered acknowledgement per decoded frame.
     * Late paints may be skipped, reference frames and receipts may not. */
    fun acknowledge(frame: VideoFrame) {
        verify(frame === waiting && frame.number == expected)
        send(frame.number)
        waiting = null
        expected++
    }
}
