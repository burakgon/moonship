package com.bgnresearch.moonship.bridge

import java.io.File
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** Read and written against the samples that the tests of the computer's program read as well. */
class PhoneNetworkTest {
    private fun sample(name: String) = File("../../crates/moonship/tests/network/$name").readBytes()
    private fun answer(name: String) = NetworkAnswer.read(sample(name))
    private fun rejects(text: String) = assertThrows(text, LinkException::class.java) { NetworkAnswer.read(text.toByteArray()) }

    /** The same JSON, however it is spaced and in whatever order its members stand. */
    private fun same(file: String, written: String) = assertEquals(file, plain(JSONObject(sample(file).decodeToString())), plain(JSONObject(written)))

    private fun plain(value: Any): Any = when (value) {
        is JSONObject -> value.keys().asSequence().associateWith { plain(value.get(it)) }
        is JSONArray -> List(value.length()) { plain(value.get(it)) }
        is Number -> value.toLong()
        else -> value
    }

    private val phone = PhoneCard("8f1c02d47ab95e3360cc1f2a9b7e54d1", "iPhone 17 Pro", "iPhone 17 Pro", DeviceKind.Phone, "iOS 27.3", "0.42.4",
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFhmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZm",
        "BGsX0fLhLEJH+Lzm5WOkQPJ3A32BLeszoPShOUXYmMKWT+NC4v4af5uO5+tKfA+eFivOM1drMV7Oy7ZAaDe/UfU=", "5f0c9e1b7a3d42688e6f1c2b90d4a7e35c8b6f1d2e3a49578c0b1d6e7f2a3b4c")

    @Test fun thePhoneTellsWhatItIsAndWhatWasDoneOnIt() {
        same("phone.json", networkQuestion(phone, listOf(PhoneWish.Use(listOf("studio", "mac-mini")), PhoneWish.UseAll, PhoneWish.Leave(listOf("studio")),
            PhoneWish.Name("Alex's iPhone"), PhoneWish.Answer(7, true), PhoneWish.Join)))
        val bare = phone.copy(key = null, direct = null, link = null)
        same("phone-again.json", networkQuestion(bare, listOf(PhoneWish.Join, PhoneWish.Use(listOf("studio", "attic")))))
        same("phone-forget.json", networkQuestion(bare, listOf(PhoneWish.Forget)))
        // It only asks where nothing was done.
        assertFalse(JSONObject(networkQuestion(phone, emptyList())).has("do"))
        assertEquals("PhoneCard", phone.toString())
    }

    @Test fun theAnswerSaysWhatThePhoneHasAndWhatItCouldHave() {
        val told = answer("answer.json")
        assertEquals(1798227000041L, told.revision)
        assertEquals(NetworkAnswer.Here(ByteArray(16) { intArrayOf(0x3d, 0x9a, 0x41, 0xf0, 0x7c, 0x2b, 0x48, 0xe6, 0xa1, 0x5f, 0x0e, 0x77, 0x88, 0xc1, 0xb2, 0xd4)[it].toByte() }
            .base64(), "MacBook Pro", DeviceKind.Laptop, "macOS", "0.42.4", RoadWay("c1d2e3f405162738495a6b7c8d9eafb0c1d2e3f405162738495a6b7c8d9eafb0",
            listOf("192.0.2.1:47762", "[2001:db8::7]:47762"), listOf("macbook-pro.local:47762"), "https://relay.example")), told.here)
        assertNull("Its Moonship is older than the road", answer("answer-alone.json").here.link)
        val known = told.known!!
        assertEquals("iPhone 17 Pro" to true, known.name to known.all)
        assertEquals(listOf("studio", "mac-mini", "attic"), known.computers.map { it.name })
        assertEquals(listOf(Neighbour.Standing.Online, Neighbour.Standing.Away, Neighbour.Standing.Off), known.computers.map { it.standing })
        assertEquals(listOf(true, true, false), known.computers.map { it.yours })
        assertEquals("mac-mini does not answer.", known.computers[1].why)
        assertEquals(listOf(DeviceKind.Desktop, DeviceKind.Server, DeviceKind.Desktop), known.computers.map { it.kind })
        assertEquals(16, known.computers[0].installation!!.fromBase64().size)
        assertNull("One that was never reached", known.computers[2].installation)
        assertEquals(NetworkAsk(7, "Claude Code", "moonship", "Pixel 10", false, listOf("studio", "mac-mini"), emptyList(), false), told.asks.single())
        assertTrue(told.failed.isEmpty())
    }

    @Test fun oneThatIsConnectedWithNoOtherIsNoneThatForgotThePhone() {
        assertEquals(emptyList<Neighbour>(), answer("answer-alone.json").known!!.computers)
        assertNull(answer("answer-removed.json").known)
        assertEquals("MacBook Pro", answer("answer-removed.json").here.name)
    }

    @Test fun whatCouldNotBeDoneIsSaidInASentence() {
        assertEquals(listOf(NetworkFailure("use", "attic", "MacBook Pro has no computer called attic any more.")), answer("answer-failed.json").failed)
    }

    @Test fun aLaterComputerIsUnderstood() {
        val told = answer("answer-later.json")
        assertEquals(DeviceKind.Desktop, told.here.kind)
        assertEquals(Neighbour.Standing.Away to DeviceKind.Desktop, told.known!!.computers.single().let { it.standing to it.kind })
        assertEquals(NetworkAsk(9, "Claude Code", "", "iPhone 17 Pro", true, emptyList(), listOf("studio"), false), told.asks.single())
        assertEquals("wave", told.failed.single().what)
    }

    /** Nothing that cannot be read is taken for "none": the computers would leave the phone. */
    @Test fun anAnswerThatLacksWhatItNeedsIsNone() {
        val whole = sample("answer.json").decodeToString()
        fun without(member: String) = JSONObject(whole).apply { remove(member) }.toString()
        for (member in listOf("network", "revision", "here", "you", "computers")) rejects(without(member))
        for (text in listOf("", "[]", "7", whole.dropLast(2), whole.replace("\"revision\":1798227000041", "\"revision\":-1"),
            whole.replace("\"network\":1", "\"network\":0"), JSONObject(whole).put("computers", "all").toString())) rejects(text)
        // What an agent asks and what failed may be missing: they take nothing away.
        assertTrue(NetworkAnswer.read(without("asks").toByteArray()).asks.isEmpty())
        assertTrue(NetworkAnswer.read(without("failed").toByteArray()).failed.isEmpty())
    }

    @Test fun ofSeveralOneNameIsOneComputerAndANameThatIsNoneIsLeftOut() {
        fun computers(vararg rows: String) = NetworkAnswer.read(JSONObject(sample("answer.json").decodeToString()).put("computers", JSONArray("[${rows.joinToString()}]"))
            .toString().toByteArray()).known!!.computers
        assertEquals(listOf("studio"), computers("""{"name":"studio","yours":true}""", """{"name":"studio","yours":false}""", "7", """{"title":"x"}""",
            """{"name":"a b"}""", """{"name":"-v"}""", """{"name":"x;reboot"}""").map { it.name })
        val bare = computers("""{"name":"studio","title":" ","id":"B7705C1E94D24FA38E61D0C95A3F1277"}""").single()
        assertEquals("What it is called where nothing else was told", "studio", bare.title)
        assertNull("No sixteen bytes", bare.installation)
        assertFalse(bare.yours)
    }

    /** A person says yes to what is read: an ask that cannot be read whole is not shown. */
    @Test fun anAskThatCannotBeReadWholeIsNotAsked() {
        fun asks(row: String) = NetworkAnswer.read(JSONObject(sample("answer.json").decodeToString()).put("asks", JSONArray("[$row]")).toString().toByteArray()).asks
        val whole = """{"id":3,"by":"Codex","project":"","phone":"Pixel 10","you":true,"adds":["studio"],"leaves":[]}"""
        assertEquals(1, asks(whole).size)
        assertEquals("The same question twice", 1, asks("$whole,$whole").size)
        assertTrue(asks(whole.replace("\"adds\":[\"studio\"]", "\"adds\":[],\"all\":true")).single().all)
        for (bad in listOf(whole.replace("[\"studio\"]", "[\"studio\",7]"), whole.replace("[\"studio\"]", "\"studio\""), whole.replace("[\"studio\"]", "[]"),
            whole.replace("3", "\"3\""), whole.replace("true", "false").replace("Pixel 10", ""))) assertTrue(bad, asks(bad).isEmpty())
    }

    @Test fun whatAnotherDeviceSaysTurnsNothingRound() {
        assertEquals("Alex’s 📱 phone", oneLine(" Alex’s \u202e📱\u2066\n\tphone\u0000 "))
        assertEquals("👩‍💻", oneLine("👩‍💻"))
        assertEquals("ab📱", oneLine("ab📱c", 3))
        assertEquals("ab", oneLine("ab c", 3))
        assertEquals("", oneLine("\u200b\u2028 "))
    }

    /** An account's shell may greet on every sign-in. */
    @Test fun theMessageOfACommandIsFoundBehindAGreeting() {
        val json = sample("answer-alone.json").decodeToString().trim()
        assertEquals(json, written(linkMessage(json)).decodeToString())
        assertEquals(json, written("Welcome {to} [studio]\r\n".toByteArray() + linkMessage(json)).decodeToString())
        for (bad in listOf(byteArrayOf(), "Welcome".toByteArray(), linkMessage(json).dropLast(1).toByteArray(), linkMessage(json) + 10))
            assertThrows(LinkException::class.java) { written(bad) }
    }

    private fun Through.Purpose.opening() = Through.opening("studio", this).decodeToString().drop(4)

    @Test fun aWayToAnotherComputerIsAskedForAsTheComputerReadsIt() {
        val id = "8f1c02d47ab95e3360cc1f2a9b7e54d1"
        for ((purpose, file, words) in listOf(
            Triple(Through.Purpose.Terminal, "through-terminal.json", "bridge through studio --phone $id"),
            Triple(Through.Purpose.Files, "through-files.json", "bridge through studio files --phone $id"),
            Triple(Through.Purpose.Web(5173), "through-web.json", "bridge through studio web 5173 --phone $id"),
            Triple(Through.Purpose.Reach(FarPlace("wiki.acme.example", 8443)), "through-reach.json", "bridge through studio reach wiki.acme.example 8443 --phone $id"),
            Triple(Through.Purpose.Servers, "through-servers.json", "bridge through studio servers --phone $id"),
            Triple(Through.Purpose.Devices, "through-devices.json", "bridge through studio devices --phone $id"),
        )) {
            same(file, purpose.opening())
            assertEquals(words, Through.command("studio", purpose, id))
        }
        assertEquals(listOf(DevelopmentServer(5173, "Vite"), DevelopmentServer(8000, "Python", true)), DevelopmentServer.decode(sample("servers.json")))
        for (name in listOf("studio", "mac-mini", "pc2", "A.b_c", "x".repeat(48))) assertTrue(name, Through.names(name))
        for (name in listOf("", "-v", ".ssh", "a b", "a;b", "a/b", "é", "$(x)", "x".repeat(49))) assertFalse(name, Through.names(name))
    }

    @Test fun aRefusalIsTheLastThingThatWasSaid() {
        assertEquals("studio does not answer.", Through.sentence("Welcome to macOS\n\nmoonship: studio does not answer.\n"))
        assertEquals("studio does not answer.", Through.sentence(JSONObject(sample("through-refused.json").decodeToString()).getString("why")))
        assertEquals("", Through.sentence("\n"))
    }

    @Test fun theListOfProjectsSaysWhetherTheComputerCanBeAsked() = runBlocking {
        val whole = sample("list.json").decodeToString()
        suspend fun told(text: String) = ProjectDirectory { Reply.Text(text) }.list()!!.network
        assertEquals(1798227000041L, told(whole))
        assertEquals("Nothing changed yet: that is a number too, and no older Moonship", 0L, told(whole.replace("1798227000041", "0")))
        assertNull(told(whole.replace("\"network\":1798227000041,", "")))
        for (bad in listOf("\"41\"", "-1", "null", "{}", "4.5")) assertNull(bad, told(whole.replace("1798227000041", bad)))
        val list = ProjectDirectory { Reply.Text(whole) }.list()!!
        assertEquals(1798227000041L, list.with(workspaces = emptyList()).network)
    }
}
