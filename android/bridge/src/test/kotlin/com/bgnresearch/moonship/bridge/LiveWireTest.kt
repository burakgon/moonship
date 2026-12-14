package com.bgnresearch.moonship.bridge

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.nio.ByteBuffer
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class LiveWireTest {
    private val identity = "B76E2FA1-E77B-4672-BB68-E6E49827FC18"
    private fun headerData() = JSONObject().put("id", identity).put("width", 320).put("height", 180).put("rate", 60)
        .put("allowsInput", true).put("idleSignals", true)
    private fun header(json: JSONObject = headerData()) = VideoHeader.decode(json.toString().encodeToByteArray())
    private fun source(kind: String = "window", id: String = "window:4") =
        JSONObject().put("id", id).put("name", "Çalışma").put("title", "Build\nlog")
            .put("kind", kind).put("width", 3024).put("height", 1964)
    private fun catalog(list: JSONArray, state: String = "available") = ScreenCatalog.decode(
        JSONObject().put("state", state).put("sources", list).put("allowsInput", true).toString().encodeToByteArray())
    private fun decode(frame: ByteArray): String {
        val prefix = ByteBuffer.wrap(frame)
        assertEquals(frame.size - 4, prefix.int)
        return frame.decodeToString(startIndex = 4)
    }
    private fun invalid(block: () -> Unit) { assertThrows(LinkException::class.java) { block() } }

    @Test fun catalogKeepsAllFourKindsAndDoesNotExposeSourcesWhenDisabled() {
        val all = JSONArray()
        for (kind in listOf("display", "window", "browser", "simulator")) all.put(source(kind, "id-$kind"))
        val result = catalog(all)
        assertTrue(result.allowsInput)
        assertEquals(SharingState.Available, result.state)
        assertEquals(ScreenKind.entries, result.sources.map { it.kind })
        assertEquals("Build log", result.sources.first().title)
        assertEquals("Çalışma", result.sources.first().name)
        for (disabled in listOf("off", "permission")) {
            assertTrue(catalog(all, disabled).sources.isEmpty())
            assertFalse(catalog(all, disabled).allowsInput)
        }
    }

    @Test fun invalidIdentitiesDimensionsAndDuplicatesCannotOpenACapture() {
        invalid { catalog(JSONArray().put(source()).put(source())) }
        invalid { catalog(JSONArray().put(source("desktop"))) }
        invalid { catalog(JSONArray(), "other") }
        for ((name, value) in mapOf("name" to "ç".repeat(513), "title" to "a".repeat(4097),
            "width" to -1, "height" to 32769, "id" to "x\u0000y")
        ) invalid { catalog(JSONArray().put(source().put(name, value))) }
        val tooMany = JSONArray()
        repeat(513) { tooMany.put(source(id = it.toString())) }
        invalid { catalog(tooMany) }
        invalid { ScreenCatalog.decode(byteArrayOf(-1, 69)) }
    }

    @Test fun requestsRetainViewerButInputUsesTheCaptureAndNegotiatesIdleExplicitly() {
        val selected = catalog(JSONArray().put(source())).sources.single()
        val viewer = UUID.randomUUID()
        for ((index, quality) in VideoQuality.entries.withIndex()) {
            val json = JSONObject(decode(VideoRequest(selected, quality, viewer).encode()))
            assertEquals(4, json.length())
            assertEquals(viewer.toString(), json.getString("viewer"))
            assertTrue(json.getBoolean("idleSignals"))
            assertEquals("window:4", json.getString("source"))
            assertEquals(listOf("adaptive", "sharp", "lowData")[index], json.getString("quality"))
        }
        val accepted = header()
        assertEquals(60, accepted.rate)
        assertTrue(accepted.idleSignals)
        assertEquals("\"${identity.lowercase()}\"", decode(accepted.inputOpening()))
        assertFalse(header(headerData().apply { remove("idleSignals") }).idleSignals)
        for ((name, value) in mapOf("id" to "1-1-1-1-1", "height" to 181, "width" to 2050, "rate" to 61,
            "allowsInput" to 1, "idleSignals" to "true")
        ) invalid { header(headerData().put(name, value)) }
        invalid { header(headerData().put("rate", 0)) }
        invalid { header(headerData().put("width", "320")) }
    }

    // 320x180 progressive High profile, generated from an x264 test pattern.
    private fun octets(hex: String) = hex.chunked(2).map { it.toInt(16).toByte() }.toByteArray()
    private val setup = listOf(octets("6764000dacb202833f3e0220000003002000000791e28549"), octets("68ebc3cb22c0"))
    private val key = octets("658884")
    private val delta = octets("41988c")
    private fun record(
        number: Long = 1, micros: Long = 10, parameters: List<ByteArray> = setup,
        units: List<ByteArray> = listOf(key),
    ): ByteArray {
        val out = ByteArrayOutputStream()
        DataOutputStream(out).use { sink ->
            sink.writeLong(number)
            sink.writeLong(micros)
            sink.writeByte(parameters.size)
            for (item in parameters) { sink.writeShort(item.size); sink.write(item) }
            for (unit in units) { sink.writeInt(unit.size); sink.write(unit) }
        }
        return out.toByteArray()
    }
    private fun sized(body: ByteArray) = ByteBuffer.allocate(body.size + 4).putInt(body.size).put(body).array()
    private fun bytes(buffer: ByteBuffer) = ByteArray(buffer.remaining()).also(buffer::get)

    @Test fun verifyCroppedAvcDimensionsAndConvertLengthPrefixesOnce() {
        val source = record(units = listOf(octets("060801"), key))
        val frame = VideoFrame.decode(header(), source, 1, null)
        assertTrue(frame.sync)
        assertEquals(1, frame.number)
        assertEquals(10L, frame.micros)
        assertArrayEquals(octets("00000001") + setup.first(), bytes(frame.format.sequenceBuffer()))
        assertArrayEquals(octets("00000001") + setup.last(), bytes(frame.format.pictureBuffer()))
        val buffer = ByteBuffer.allocate(frame.size)
        frame.copyTo(buffer)
        assertArrayEquals(octets("0000000106080100000001658884"), buffer.array())
        invalid { frame.copyTo(ByteBuffer.allocate(frame.size - 1)) }
        val next = VideoFrame.decode(header(), record(2, 500, emptyList(), listOf(delta)), 2, frame.format)
        assertSame(frame.format, next.format)
        assertFalse(next.sync)
        val sync = VideoFrame.decode(header(), record(3), 3, next.format)
        assertSame(next.format, sync.format)
        invalid { VideoFrame.decode(header(headerData().put("height", 192)), record(), 1, null) }
    }

    @Test fun parseRealVideoToolboxSetupForAllThreeHostProfiles() {
        // The same test pattern is decoded end to end in the emulator.
        val profiles = listOf(
            Triple(1600, 900, "2764002aac1314701901cfe79a81010103c20109e0"),
            Triple(2048, 1152, "27640032ac1314300200091a6a0404040f08042320"),
            Triple(960, 540, "2764001fac1314240f0117ee6a0404040f08042260"),
        )
        for ((width, height, sequence) in profiles) {
            val screen = header(headerData().put("width", width).put("height", height))
            val sets = listOf(octets(sequence), octets("28ee3cb0"))
            val format = AvcFormat.parse(screen, sets, null)
            assertArrayEquals(octets("00000001") + sets.first(), bytes(format.sequenceBuffer()))
        }
    }

    @Test fun rejectTruncationSetupChangesHugeNalsAndSequenceViolations() {
        val source = record()
        for (end in source.indices) invalid { VideoFrame.decode(header(), source.copyOf(end), 1, null) }
        for (n in listOf(-1L, 0L, 2L)) invalid { VideoFrame.decode(header(), record(n), 1, null) }
        for (n in listOf(-1L, Long.MAX_VALUE)) invalid { VideoFrame.decode(header(), record(micros = n), 1, null) }
        val two = listOf(setup.last(), setup.last())
        for (bad in listOf(emptyList(), two, setup.drop(1), setup + setup, listOf(ByteArray(8193), setup.last()),
            List(9) { setup.first() }, listOf(byteArrayOf(103), setup.last()))
        ) invalid { VideoFrame.decode(header(), record(parameters = bad), 1, null) }
        for (bad in listOf(emptyList(), listOf(byteArrayOf()), listOf(byteArrayOf(127)), listOf(octets("0601")),
            listOf(octets("670001"), key), List(4097) { key })
        ) invalid { VideoFrame.decode(header(), record(units = bad), 1, null) }
        val malformed = record()
        ByteBuffer.wrap(malformed).putInt(malformed.size - key.size - 4, Int.MAX_VALUE)
        invalid { VideoFrame.decode(header(), malformed, 1, null) }
    }

    private class Fragments(bytes: ByteArray, val step: Int = 1) : BytePipe {
        val output = ByteArrayOutputStream()
        val source = ByteArrayInputStream(bytes)
        var reads = 0
        override fun read(target: ByteArray, offset: Int, count: Int): Int {
            reads++
            return source.read(target, offset, minOf(count, step))
        }
        override fun write(bytes: ByteArray, offset: Int, count: Int) = output.write(bytes, offset, count)
        override fun close() {}
    }

    @Test fun fragmentedFramesAcknowledgeEveryPictureAndIdleRecordInOrder() {
        val idle = ByteArray(4)
        for (width in listOf(1, 2, 3, 5, 40, 1024)) {
            val pipe = Fragments(sized(record()) + idle + idle + sized(record(2, 999, emptyList(), listOf(delta))), width)
            val reader = VideoReader(pipe, header()) { pipe.reads.toLong() }
            assertNull(reader.progress)
            val first = reader.next()
            val before = reader.progress!!
            assertEquals(0, pipe.output.size())
            invalid { reader.next() }
            reader.acknowledge(first)
            invalid { reader.acknowledge(first) }
            val second = reader.next()
            assertSame(first.format, second.format)
            assertTrue(reader.progress!! > before)
            invalid { reader.acknowledge(first) }
            reader.acknowledge(second)
            assertArrayEquals(ByteBuffer.allocate(32).putLong(1).putLong(0).putLong(0).putLong(2).array(),
                pipe.output.toByteArray())
        }
    }

    @Test fun idleIsRejectedBeforeFirstPictureOrOnAnOlderStreamAndEveryFragmentRenewsProgress() {
        val idle = ByteArray(4)
        invalid { VideoReader(Fragments(idle), header()).next() }
        val older = VideoReader(Fragments(sized(record()) + idle), header(headerData().put("idleSignals", false)))
        older.acknowledge(older.next())
        invalid { older.next() }
        for (length in listOf(-1, 1, VideoFrame.MAXIMUM + 1, Int.MAX_VALUE)) {
            val body = ByteBuffer.allocate(4).putInt(length).array()
            invalid { VideoReader(Fragments(body), header()).next() }
        }
        val partial = Fragments(sized(record()) + sized(record(2)).copyOf(11))
        val reader = VideoReader(partial, header()) { partial.reads.toLong() }
        reader.acknowledge(reader.next())
        val start = reader.progress!!
        invalid { reader.next() }
        assertEquals(11, reader.progress!! - start)
    }
}
