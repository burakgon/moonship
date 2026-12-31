package com.bgnresearch.moonship.bridge

import java.nio.ByteBuffer
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DevicesTest {
    /** A line whose far end a test plays. */
    private class Far(private val hears: Far.(JSONObject) -> Unit = {}) : BytePipe {
        private val says = LinkedBlockingQueue<Any>()
        private var rest = ByteArray(0)
        private var got = ByteArray(0)
        @Volatile var closed = false

        fun says(bytes: ByteArray) { says += bytes }
        fun says(told: JSONObject) = says(DeviceReader.frame(told))
        fun fails(error: LinkException) { says += error }
        override fun read(target: ByteArray, offset: Int, count: Int): Int {
            if (rest.isEmpty()) when (val next = says.take()) {
                is ByteArray -> rest = next
                is LinkException -> throw next
            }
            val size = minOf(count, rest.size)
            rest.copyInto(target, offset, 0, size)
            // Its end is an empty one, for good.
            if (rest.isEmpty()) says += rest
            rest = rest.copyOfRange(size, rest.size)
            return size
        }
        /** Whole messages that came, and only once each. */
        override fun write(bytes: ByteArray, offset: Int, count: Int) {
            got += bytes.copyOfRange(offset, offset + count)
            while (got.size >= 5) {
                val size = ByteBuffer.wrap(got).getInt()
                if (got.size < 5 + size) break
                assertEquals(1, got[4].toInt())
                hears(JSONObject(got.decodeToString(5, 5 + size)))
                got = got.copyOfRange(5 + size, got.size)
            }
        }
        override fun close() {
            closed = true
            says += ByteArray(0)
        }
    }

    private fun told(text: String) = JSONObject(text)
    private fun plain(value: Any?): Any? = when (value) {
        is JSONObject -> value.keys().asSequence().associateWith { plain(value.get(it)) }
        is JSONArray -> List(value.length()) { plain(value.get(it)) }
        is Number -> value.toDouble()
        else -> value
    }
    private fun same(expected: String, found: Any?) = assertEquals(plain(JSONTokener(expected).nextValue()), plain(found))
    private fun octets(hex: String) = hex.chunked(2).map { it.toInt(16).toByte() }.toByteArray()

    // As in LiveWireTest: 320x180 and 1600x900, both made by real encoders.
    private val small = listOf(octets("6764000dacb202833f3e0220000003002000000791e28549"), octets("68ebc3cb22c0"))
    private val large = listOf(octets("2764002aac1314701901cfe79a81010103c20109e0"), octets("28ee3cb0"))

    private fun packet(number: Long, setup: List<ByteArray>, unit: String = "658884"): ByteArray {
        val body = octets(unit)
        val out = ByteBuffer.allocate(17 + setup.sumOf { 2 + it.size } + 4 + body.size).putLong(number).putLong(number * 10).put(setup.size.toByte())
        for (item in setup) out.putShort(item.size.toShort()).put(item)
        return out.putInt(body.size).put(body).array()
    }
    private fun picture(watch: Int, packet: ByteArray) =
        ByteBuffer.allocate(5 + 8 + packet.size).putInt(8 + packet.size).put(2).putInt(watch).putInt(packet.size).put(packet).array()

    private fun refused(expected: Failure, detail: String = "", block: () -> Unit) {
        val error = runCatching(block).exceptionOrNull() as LinkException
        assertEquals(expected, error.failure)
        assertEquals(detail, error.detail.orEmpty())
    }

    @Test fun whatComesIsTakenApartHoweverItIsCut() {
        val hello = """{"is":"hello","edition":1}"""
        val first = packet(1, small)
        val line = "Last login: today\nMOONDV01".toByteArray() + DeviceReader.frame(told(hello)) +
            byteArrayOf(0, 0, 0, 2, 9, 1, 2) + // Of a kind that a later one has.
            picture(5, first) + DeviceReader.frame(told("""{"is":"drew"}"""))
        for (piece in listOf(1, 7, 60, 4096)) {
            val reader = DeviceReader()
            val said = (line.indices step piece).flatMap { reader.take(line.copyOfRange(it, minOf(line.size, it + piece))) }
            assertEquals(3, said.size)
            same(hello, (said[0] as DeviceLine.Said.Told).told)
            val shown = said[1] as DeviceLine.Said.Picture
            assertEquals(5, shown.watch)
            assertArrayEquals(first, shown.packet)
            assertEquals("drew", (said[2] as DeviceLine.Said.Told).told.getString("is"))
        }
        refused(Failure.Overflow) { DeviceReader().take("MOONDV01".toByteArray() + byteArrayOf(-1, 0, 0, 0, 1)) }
        refused(Failure.Invalid) { DeviceReader().take(ByteArray(70 shl 10) { 65 }) }
    }

    @Test fun picturesSayHowLargeTheyAreAndOneThatIsMissingIsTold() {
        val watch = DevicePictures()
        val first = watch.take(packet(1, small))
        assertEquals(320 to 180, first.format.width to first.format.height)
        assertFalse(watch.take(packet(2, emptyList(), "41988c")).sync)
        refused(Failure.Invalid) { watch.take(packet(4, emptyList(), "41988c")) }
        // The whole one that is asked for then may leave some out, and a device that was turned is of another size.
        val turned = watch.take(packet(9, large))
        assertEquals(1600 to 900, turned.format.width to turned.format.height)
        // One that was off begins anew, and counts from the beginning.
        assertEquals(1L, watch.take(packet(1, small)).number)
        refused(Failure.Invalid) { watch.take(packet(10, emptyList(), "41988c")) }
        assertEquals(2L, watch.take(packet(2, emptyList(), "41988c")).number)
        refused(Failure.Invalid) { DevicePictures().take(packet(1, emptyList(), "41988c")) }
    }

    @Test fun aLineStandsOnceItsWordsHaveComeAndMeasuresTheWay() = runBlocking {
        val far = Far { told -> if (told.getString("do") == "beat") says(JSONObject().put("answer", told.getInt("ask"))) }
        far.says("a banner\r\nMOON".toByteArray())
        far.says("DV01".toByteArray())
        val line = DeviceLine.open(DeviceWay { far }, 5_000)
        val trip = line.next().single() as DeviceLine.Said.Trip
        assertTrue(trip.millis in 0.0..2_000.0)
        far.says(ByteArray(0))
        assertTrue(line.next().isEmpty())
        line.close()
        assertTrue(!line.active && far.closed)
        assertTrue("nothing comes of one that ended", line.next().isEmpty())
    }

    @Test fun aComputerThatHasNoneSaysWhyOrNothing() {
        val told = Far().apply { fails(LinkException(Failure.Refused, "Update Moonship on studio for this.")) }
        refused(Failure.Refused, "Update Moonship on studio for this.") { runBlocking { DeviceLine.open(DeviceWay { told }, 5_000) } }
        assertTrue(told.closed)
        val older = Far().apply { says(ByteArray(0)) }
        refused(Failure.Refused) { runBlocking { DeviceLine.open(DeviceWay { older }, 5_000) } }
        val silent = Far()
        refused(Failure.Timeout) { runBlocking { DeviceLine.open(DeviceWay { silent }, 80) } }
        assertTrue(silent.closed)
    }

    @Test fun aHandIsToldInOrderAndInParts() = runBlocking {
        val heard = CopyOnWriteArrayList<JSONObject>()
        val far = Far { told -> if (told.getString("do") != "beat") heard += told }
        far.says("MOONDV01".toByteArray())
        val line = DeviceLine.open(DeviceWay { far }, 5_000)
        for (n in 0 until 40) line.touch("A", listOf(DeviceTouch(0, if (n == 0) DeviceTouch.Phase.Down else DeviceTouch.Phase.Moved, n / 30.0, -1.0)), n.toDouble())
        line.say("press", JSONObject().put("device", "A").put("button", "home"))
        line.saw(3, 12)
        line.whole(3)
        val until = System.nanoTime() + TimeUnit.SECONDS.toNanos(5)
        while (heard.size < 43 && System.nanoTime() < until) Thread.sleep(5)
        assertEquals(43, heard.size)
        assertEquals((0 until 40).map(Int::toDouble), heard.take(40).map { it.getDouble("when") })
        same("[[0,1,0.03333,0]]", heard[1].getJSONArray("at"))
        assertEquals("a finger outside stays at the edge", 1.0, heard[39].getJSONArray("at").getJSONArray(0).getDouble(2), 0.0)
        same("""{"do":"press","device":"A","button":"home"}""", heard[40])
        same("""{"do":"ack","watch":3,"number":12}""", heard[41])
        same("""{"do":"whole","watch":3}""", heard[42])
        line.close()
    }

    @Test fun theListHasThoseThatRunFirstAndThoseUsedLastAfterThem() {
        val list = DeviceList.of(told("""
            {"is":"devices","ios":{"able":true,"why":""},"android":{"able":false,"why":"Android Studio is missing."},
             "devices":[
              {"id":"A","system":"ios","form":"phone","name":"iPhone 17","version":"iOS 27.2","state":"off","last":5},
              {"id":"B","system":"ios","form":"foldable","name":"Duo","state":"on","hinge":100,"users":[3,4]},
              {"id":"C","system":"ios","form":"phone","name":"iPhone 17e","state":"off","last":9,"broken":"No runtime"},
              {"id":"avd:p","system":"android","form":"phone","name":"p","state":"starting"},
              {"id":"","system":"ios"},{"id":"X","system":"palm"}]}
        """))
        assertEquals(listOf("B", "avd:p"), list.running.map(Device::id))
        assertEquals(listOf("C", "A"), list.off(Device.System.Ios).map(Device::id))
        assertTrue(list.off(Device.System.Android).isEmpty() && list.means(Device.System.Ios).able)
        assertEquals("Android Studio is missing.", list.means(Device.System.Android).why)
        assertEquals(listOf(3, 4) to 100, list.devices[1].users to list.devices[1].hinge)
        assertEquals("No runtime", list.devices[2].broken)
        assertEquals(Device.Form.Foldable, list.devices[1].form)
        assertEquals(DeviceGlance(true, listOf("B")), DeviceGlance.of("""{"able":true,"running":["B"],"kept":false}"""))
        assertNull(DeviceGlance.of("no"))
        assertNull(DeviceGlance.of("{}"))
    }

    @Test fun aScreenAndWhyThereIsNoneAreRead() {
        val screen = DeviceScreen.of(told("""{"width":942,"height":2048,"quarter":3,"corners":[1,2,3,4],"points":[402,874]}"""))
        assertEquals(DeviceScreen(942, 2048, 3, listOf(1f, 2f, 3f, 4f), 402.0 to 874.0), screen)
        assertNull(DeviceScreen.of(told("""{"width":0,"height":2048}""")))
        assertEquals(DeviceWait.Starting, DeviceWait.of(told("""{"why":"starting"}""")))
        assertEquals(DeviceWait.Fault("It broke."), DeviceWait.of(told("""{"why":"fault","told":"It broke."}""")))
        val apps = DeviceApp.all(told("""{"apps":[{"id":"a.b","name":"","system":true},{"name":"no id"},{"id":"c","name":"C"}]}"""))
        assertEquals(listOf(DeviceApp("a.b", "a.b", true), DeviceApp("c", "C", false)), apps)
    }

    @Test fun aNewDeviceIsTheNewestAndHasAFreeName() {
        val kinds = DeviceKinds.of(told("""
            {"ios":[{"id":"w","name":"watchOS 27","kinds":[{"id":"w10","name":"Watch","family":"Apple Watch"}]},
                    {"id":"iOS-27","name":"iOS 27","kinds":[{"id":"ipad","name":"iPad Air","family":"iPad"},
                      {"id":"p17","name":"iPhone 17","family":"iPhone"},{"id":"duo","name":"iPhone Duo","family":"iPhone","system":"iOS-27-duo"}]},
                    {"id":"iOS-26","name":"iOS 26","kinds":[{"id":"p16","name":"iPhone 16","family":"iPhone"}]}],
             "android":[]}
        """))
        assertNull(DeviceDraft(Device.System.Ios).asked(kinds))
        var draft = DeviceDraft(Device.System.Ios).settled(kinds, listOf("iphone 17", "iPhone 17 2"))
        assertEquals(listOf("iOS-27", "p17", "iPhone 17 3"), listOf(draft.version, draft.kind, draft.name))
        same("""{"name":"iPhone 17 3","kind":"p17","system":"iOS-27"}""", draft.asked(kinds))
        // Another version has another phone, and that its own name.
        draft = draft.copy(version = "iOS-26").settled(kinds, emptyList())
        assertEquals("p16" to "iPhone 16", draft.kind to draft.name)
        // One that a person wrote stays.
        draft = draft.called("Mine").copy(version = "iOS-27", kind = "duo").settled(kinds, emptyList())
        same("""{"name":"Mine","kind":"duo","system":"iOS-27-duo"}""", draft.asked(kinds))
        assertNull(draft.called("  ").asked(kinds))
        assertNull(DeviceDraft(Device.System.Android).settled(kinds, emptyList()).asked(kinds))
    }

    @Test fun aLinkAndAPlaceAreReadAsAPersonWritesThem() {
        assertEquals("https://example.com/a", DeviceWords.link("example.com/a"))
        assertEquals("http://localhost:3000", DeviceWords.link(" localhost:3000 "))
        assertEquals("myapp://profile/1", DeviceWords.link("myapp://profile/1"))
        assertNull(DeviceWords.link(" "))
        assertEquals(41.0082 to 28.9784, DeviceWords.place("41.0082° 28.9784°"))
        for (words in listOf("41", "91, 3", "1, 2, 3", "NaN 3")) assertNull(DeviceWords.place(words))
        assertNull(DeviceWords.notification(" ", ""))
        assertEquals("Hi", DeviceWords.notification("Hi", "")!!.getJSONObject("aps").getJSONObject("alert").getString("title"))
    }

    @Test fun aLightLookIsAskedForByItsNumberAndHoldsNothingUp() {
        assertArrayEquals(Writer().apply { tag(78); int(1) }.frame(), Request.devices.frame)
        assertFalse(Request.devices.blocksRecovery)
    }
}
