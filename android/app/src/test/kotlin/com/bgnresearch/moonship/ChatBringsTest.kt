package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import java.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The files that a clone lacks, brought from the computer they stayed on by the phone that said yes (0.50). */
class ChatBringsTest {
    @get:Rule val folder = TemporaryFolder()

    /** What is on the other computer, by its path, or why it does not come. */
    private val there = HashMap<String, () -> ByteArray>()
    private val read = ArrayList<Pair<String, String>>()
    private var reached = true

    private fun question(vararg paths: String) = JSONObject().put("id", "t1").put("kind", "ask").put("at", 50).put("of", "allow").put("title", "Do you trust this folder?").put("state", "open")
        .put("folder", "/home/ada/Developer/gum").put("address", "github.com/charmbracelet/gum").put("from", "Studio").put("root", "/home/ada/gum")
        .put("private", JSONArray(paths.map { JSONObject().put("path", it).put("size", 12) }))
        .put("choices", JSONArray().put(JSONObject().put("id", "trust").put("name", "Trust and Go On").put("main", true)).put(JSONObject().put("id", "deny").put("name", "Don’t Trust").put("no", true)))

    private class Phone(val phone: ChatPhone, val brings: ChatBrings)
    private fun ChatCase.opens(): Phone {
        lateinit var brings: ChatBrings
        val phone = phone()
        brings = ChatBrings(phone.line, scope) { computer -> if (computer != "Studio" || !reached) null else { root, path ->
            read += root to path
            there.getValue(path)()
        } }
        val told = phone.line.onChange
        phone.line.onChange = { told(it); brings.told() }
        return Phone(phone, brings)
    }
    private fun ChatCase.wants(vararg paths: String) {
        program.tells.put("wants", JSONArray(paths.map { JSONObject().put("path", it) }))
        program.tellState()
    }
    private fun ChatCase.brought() = program.did("bring").map { it.getString("path") to if (it.has("failed")) "failed: " + it.getString("failed") else Base64.getDecoder().decode(it.getString("data")).decodeToString() }
    private fun Phone.trust() = phone.item("t1").trust!!
    private fun Phone.says(yes: Boolean = true) {
        val chosen = brings.chosen("t1", trust())
        if (yes) brings.begins(trust(), chosen)
        phone.asks.answer(phone.item("t1"), if (yes) "trust" else "deny", copy = if (yes) chosen else emptyList())
    }

    @Test fun whatIsTickedIsBroughtByThePhoneThatSaidYes() = played(folder.root) {
        there[".env"] = { "KEY=1".toByteArray() }
        there["config/keys.json"] = { "{}".toByteArray() }
        val one = opens()
        program.set(question(".env", "config/keys.json", ".env.local"))
        settled()
        assertTrue(one.brings.reaches(one.trust()))
        // Nothing is ticked beforehand; and what is, goes in the order it was named.
        assertEquals(emptyList<String>(), one.brings.chosen("t1", one.trust()))
        one.brings.tick("t1", "config/keys.json", true)
        one.brings.tick("t1", ".env.local", true)
        one.brings.tick("t1", ".env", true)
        one.brings.tick("t1", ".env.local", false)
        one.says()
        settled()
        assertEquals(listOf(".env", "config/keys.json"), program.did("answer").single().getJSONArray("copy").let { all -> (0 until all.length()).map(all::getString) })
        assertTrue("before the chat wants it nothing is read", read.isEmpty())
        wants(".env", "config/keys.json")
        settled()
        assertEquals(listOf(".env" to "KEY=1", "config/keys.json" to "{}"), brought())
        assertEquals("once each, by the one that was asked", listOf("/home/ada/gum" to ".env", "/home/ada/gum" to "config/keys.json"), read)
        // Said once more meanwhile nothing goes twice; and once nothing is wanted any more a later wish is not this phone's.
        wants("config/keys.json")
        settled()
        assertEquals(2, brought().size)
        wants()
        settled()
        wants(".env")
        settled()
        assertEquals(2, brought().size)
    }

    @Test fun whyAFileDoesNotComeIsToldToTheChat() = played(folder.root) {
        there[".env"] = { throw LinkException(Failure.Remote, "It is not there any more.") }
        there["b"] = { throw LinkException(Failure.Offline) }
        val one = opens()
        program.set(question(".env", "b"))
        settled()
        listOf(".env", "b").forEach { one.brings.tick("t1", it, true) }
        one.says()
        wants(".env", "b")
        settled()
        assertEquals(listOf(".env" to "failed: It is not there any more.", "b" to "failed: Studio did not send it"), brought())
        // Pressed once more it is read once more, though the question is over by then.
        there["b"] = { "2".toByteArray() }
        wants()
        settled()
        one.brings.again("b was not copied: Studio did not send it.")
        wants("b")
        settled()
        assertEquals("b" to "2", brought().last())
        // Its computer went meanwhile.
        wants()
        settled()
        reached = false
        one.brings.again("b was not copied: Studio did not send it.")
        wants("b")
        settled()
        assertEquals("b" to "failed: Studio is not connected", brought().last())
        assertFalse(one.brings.reaches(one.trust()))
    }

    /** The conversation is a program on that computer, and may say that it wants anything. */
    @Test fun onlyWhatWasTickedIsEverRead() = played(folder.root) {
        for (path in listOf(".env", "config/keys.json", "../bank/.env")) there[path] = { path.toByteArray() }
        val one = opens()
        program.set(question(".env", "config/keys.json"))
        settled()
        one.brings.tick("t1", ".env", true)
        one.says()
        wants("../bank/.env", "config/keys.json", ".env")
        settled()
        assertEquals(listOf("/home/ada/gum" to ".env"), read)
        assertEquals(listOf(".env" to ".env"), brought())
        // Try Again is for what it stands under, of what was offered.
        wants()
        settled()
        one.brings.again("config/keys.json was not copied: this repository would commit it.\n../bank/.env was not copied: Studio did not send it.")
        wants("../bank/.env", "config/keys.json", ".env")
        settled()
        assertEquals(listOf("/home/ada/gum" to ".env", "/home/ada/gum" to "config/keys.json"), read)
    }

    @Test fun aFileIsReadAnewWhereTheChatWasLostOnTheWay() = played(folder.root) {
        there[".env"] = { "KEY=1".toByteArray() }
        val one = opens()
        program.set(question(".env"))
        settled()
        one.brings.tick("t1", ".env", true)
        one.says()
        settled()
        program.slow = true
        wants(".env")
        settled()
        program.lose()
        program.slow = false
        settled()
        program.connect(one.phone.line)
        settled()
        assertEquals(listOf(".env" to "KEY=1"), brought())
        assertEquals("nothing of it was kept", 2, read.size)
    }

    @Test fun withoutAYesNothingIsReadFromTheOtherComputer() = played(folder.root) {
        there[".env"] = { "KEY=1".toByteArray() }
        val one = opens()
        program.set(question(".env"))
        settled()
        one.brings.tick("t1", ".env", true)
        one.says(yes = false)
        wants(".env")
        settled()
        assertTrue(read.isEmpty() && brought().isEmpty())
        assertFalse(program.did("answer").single().has("copy"))
    }
}
