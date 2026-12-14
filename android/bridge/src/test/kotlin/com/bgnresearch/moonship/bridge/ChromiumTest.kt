package com.bgnresearch.moonship.bridge

import java.nio.ByteBuffer
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.junit.Assert.*
import org.junit.Test

class ChromiumTest {
    private val sample = """{"page":4294967295,"terminal":12,"title":"Travel","url":"https://example.test/a?private=1","selected":true,"visible":1,"recording":false,"feedback":0}"""

    @Test fun exactNavigationIdentityAndPlatformFlagEncodings() {
        fun read(value: String) = ChromiumPage.decode("[$value]".toByteArray()).single()
        val item = read(sample)
        assertEquals(0xffffffffL, item.id)
        assertEquals("example.test", item.site)
        assertTrue(item.selected && item.visible && !item.feedback && !item.recording)
        assertFalse("private" in item.toString())
        assertTrue(item.matches(read(sample.replace("Travel", "Atlas"))))
        assertFalse(item.matches(read(sample.replace("private=1", "private=2"))))
        assertFalse(item.matches(read(sample.replace(":12", ":13"))))
        for (data in listOf("$sample,$sample", sample.replace(":12", ":0"), sample.replace(":12", ":4294967296"),
            sample.replace(":true", ":\"true\""), sample.replace(":1,", ":2,"), sample.replace(":0}", ":0.0}"))) {
            assertThrows(LinkException::class.java) { read(data) }
        }
    }

    @Test fun acceptOnlyNamedEnabledEditableRolesAndLiveNodeFlags() {
        fun field(extra: String = "") = ChromiumNode.decode(
            """[{"id":"@9","name":"Name","role":"textbox"$extra}]""".toByteArray()
        ).single()
        val row = field()
        assertEquals(NodeField.Text, row.field)
        assertTrue(row.accepts(""))
        assertTrue(row.accepts("🛫".repeat(512)))
        assertFalse(row.accepts("🛫".repeat(513)))
        for (value in listOf("line\nbreak", "\u0000", "\u2028", "\u008a", "\ud801")) assertFalse(row.accepts(value))
        for (disabled in listOf(field(",\"disabled\":true"), field(",\"readonly\":1"), field(",\"disabled\":\"mixed\""),
            row.copy(name = " "), row.copy(role = "password"), row.copy(id = "@09"), row.copy(id = "9"),
            row.copy(id = "@2147483648"), row.copy(id = "@-1"))) {
            assertNull(disabled.field)
            assertFalse(disabled.actionable)
            assertThrows(LinkException::class.java) { ChromiumAction.Edit(disabled, "value").arguments() }
        }
        val choice = row.copy(role = "combobox")
        assertTrue(choice.accepts("Atlas"))
        assertFalse(choice.accepts(""))
        assertEquals("select", ChromiumAction.Edit(choice, "Atlas").arguments().first())
        val button = row.copy(role = "link")
        assertTrue(button.actionable)
        assertFalse(button.copy(disabled = NodeState.Mixed).actionable)
        assertEquals(listOf("hover", "@9"), ChromiumAction.Click(button, true).arguments())
        assertEquals(NodeState.Off, field(",\"checked\":\"false\"").checked)
        assertNotEquals(row, field(",\"checked\":false"))
        assertThrows(LinkException::class.java) { field(",\"checked\":\"unknown\"") }
    }

    @Test fun fieldsTravelInOneJsonLineOnly() {
        val input = "Ä中文 \"text\" \\ / '"
        val wire = DesktopBrowser.command(listOf("fill", "@4", input), 77)
        val payload = wire.decodeToString()
        assertEquals(1, payload.count { it == '\n' })
        assertTrue(payload.endsWith('\n'))
        val row = JSONArray(payload)
        assertEquals(listOf("fill", "77", "@4", input), List(row.length()) { row.getString(it) })
        assertEquals(listOf("viewport", "390", "844"), ChromiumAction.Page.Phone.arguments())
        assertEquals(listOf("record", "start"), ChromiumAction.Page.Record.arguments())
        assertEquals(listOf("scroll", "0", "-480"), ChromiumAction.Page.Up.arguments())
    }

    private class Bytes(private val data: ByteArray) : BytePipe {
        var index = 0
        override fun read(target: ByteArray, offset: Int, count: Int): Int {
            if (index == data.size) return 0
            target[offset] = data[index++]
            return 1
        }
        override fun write(bytes: ByteArray, offset: Int, count: Int) = error("no writes")
        override fun close() {}
    }

    @Test fun rejectUnknownProofOverflowAndTruncatedPacketsWithoutReflectingPrivateFields() {
        fun frame(kind: Char, size: Int) = Bytes(ByteBuffer.allocate(5).put(kind.code.toByte()).putInt(size).array() +
            "private".toByteArray())
        assertEquals("private", frame('D', 7).chromiumBody('D', 7).decodeToString())
        for ((packet, failure) in listOf(frame('T', 1) to Failure.Invalid, frame('D', -1) to Failure.Overflow,
            frame('D', 2049) to Failure.Overflow, frame('D', 9) to Failure.Ended, frame('E', 7) to Failure.Remote)) {
            val error = assertThrows(LinkException::class.java) { packet.chromiumBody('D', 2048) }
            assertEquals(failure, error.failure)
            assertNull(error.detail)
        }
    }

    @Test fun deadlineClosesBlockingStream() = runBlocking {
        val released = CountDownLatch(1)
        val pipe = object : BytePipe {
            override fun read(target: ByteArray, offset: Int, count: Int): Int {
                released.await(1000, TimeUnit.MILLISECONDS)
                return 0
            }
            override fun write(bytes: ByteArray, offset: Int, count: Int) = error("no writes")
            override fun close() = released.countDown()
        }
        val error = runCatching { pipe.withDeadline(40) { chromiumBody('D', 0) } }.exceptionOrNull() as LinkException
        assertEquals(Failure.Timeout, error.failure)
        assertEquals(0L, released.count)
    }
}
