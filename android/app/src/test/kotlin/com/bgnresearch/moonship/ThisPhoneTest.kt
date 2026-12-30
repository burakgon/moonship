package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.DeviceKind
import java.io.File
import java.io.IOException
import javax.xml.parsers.DocumentBuilderFactory
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import org.w3c.dom.Element

/** Who this phone is to the computers. */
class ThisPhoneTest {
    private class Store : Sealed {
        val held = HashMap<String, String?>()
        var shut = false
        override suspend fun names(start: String) = held.keys.filter { it.startsWith(start) }
        override suspend fun read(name: String): String? { if (shut) throw IOException("cannot be opened") else return held[name] }
        override suspend fun write(name: String, content: String?) { if (shut) throw IOException("cannot be kept") else held[name] = content }
    }

    private val device = DeviceWords("Pixel 10", "Pixel 10", DeviceKind.Phone, "Android 17")
    private val store = Store()
    private var made = 0
    private var roads = 0
    private fun phone() = ThisPhone(store, device, {
        made++
        PhoneRecord("%032x".format(made), null, "secret", "ssh-ed25519 AAAA", "sealed", "BASE64")
    }) { roads++; "road $roads" to "%064x".format(roads) }

    @Test fun itIsMadeOnceAndStaysTheSame() = runBlocking {
        val first = phone()
        assertEquals(1, List(8) { async { first.known().id } }.awaitAll().toSet().size)
        assertEquals("The app was ended and began anew", first.known().id, phone().known().id)
        assertEquals(1, made)
        assertEquals(first.known(), PhoneRecord.restored(first.known().storage()))
    }

    @Test fun oneThatWasHereBeforeTheRoadGetsItsKeyForThatOnce() = runBlocking {
        val before = PhoneRecord("%032x".format(9), "Work", "secret", "ssh-ed25519 AAAA", "sealed", "BASE64")
        store.held["phone"] = before.storage()
        val phone = phone()
        assertEquals(before.copy(road = "road 1", publicRoad = "%064x".format(1)), phone.known())
        assertEquals("%064x".format(1), phone.card().link)
        assertEquals("The app was ended and began anew", "road 1", phone().road())
        assertEquals(0 to 1, made to roads)
        store.shut = true
        val later = phone()
        try { later.road(); fail("It is somewhere, only not now") } catch (_: IOException) {}
        store.shut = false
        assertEquals("road 1", later.road())
    }

    @Test fun oneThatCannotBeReadIsNoNewPhone() = runBlocking {
        val id = phone().known().id
        store.shut = true
        val later = phone()
        try { later.known(); fail("It is somewhere, only not now") } catch (_: IOException) {}
        store.shut = false
        assertEquals(id, later.known().id)
        assertEquals(1, made)
    }

    @Test fun itGoesByItsOwnNameUntilAPersonGaveItOne() = runBlocking {
        val phone = phone()
        assertEquals("Pixel 10", phone.name)
        phone.call("  Work\n phone ")
        assertEquals("Work phone", phone.name)
        assertEquals("Work phone", phone().also { it.known() }.given)
        assertEquals("Work phone", phone.card().name)
        phone.call("Pixel 10")
        assertNull("That is its own", phone.given)
        phone.call("x".repeat(200))
        assertEquals(LONGEST_NAME, phone.name.length)
        phone.call("   ")
        assertNull(phone.given)
        assertEquals("Pixel 10", phone.name)
        store.shut = true
        try { phone.call("Other"); fail("It was not kept") } catch (_: IOException) {}
        assertEquals("Pixel 10", phone.name)
    }

    @Test fun nobodyKnowsTheirPhoneByTheMakersNumber() {
        assertEquals("Pixel 10 Pro", modelName("Google", "Pixel 10 Pro", DeviceKind.Phone))
        assertEquals("Samsung phone", modelName("samsung", "SM-S938B", DeviceKind.Phone))
        assertEquals("Samsung tablet", modelName("samsung", "SM-X910", DeviceKind.Tablet))
        assertEquals("OnePlus phone", modelName("OnePlus", "CPH2653", DeviceKind.Phone))
        assertEquals("Phone", modelName("", "", DeviceKind.Phone))
        assertEquals("Galaxy S26", deviceName("Galaxy S26", "SM-S938B"))
        assertNull(deviceName("SM-S938B", "SM-S938B"))
        assertNull(deviceName("  ", "Pixel 10"))
        assertNull(deviceName(null, "Pixel 10"))
        assertEquals("Its model is a name", "Pixel 10", deviceName("Pixel 10", "Pixel 10"))
    }

    @Test fun nothingOfItGoesToAnotherDevice() {
        val main = File("src/main")
        fun root(path: String): Element = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(File(main, path)).documentElement
        val app = root("AndroidManifest.xml").getElementsByTagName("application").item(0) as Element
        assertEquals("false", app.getAttribute("android:allowBackup"))
        assertEquals("false", app.getAttribute("android:fullBackupContent"))
        assertEquals("@xml/data_extraction_rules", app.getAttribute("android:dataExtractionRules"))
        val rules = root("res/xml/data_extraction_rules.xml")
        for (part in listOf("cloud-backup", "device-transfer")) {
            val section = rules.getElementsByTagName(part).item(0) as Element
            assertEquals("Nothing is taken in again", 0, section.getElementsByTagName("include").length)
            val out = section.getElementsByTagName("exclude")
            val whole = List(out.length) { out.item(it) as Element }.filter { it.getAttribute("path") == "." }.map { it.getAttribute("domain") }.toSet()
            val all = setOf("root", "file", "database", "sharedpref", "external", "device_root", "device_file", "device_database", "device_sharedpref")
            assertEquals(part, all, whole)
        }
    }
}
