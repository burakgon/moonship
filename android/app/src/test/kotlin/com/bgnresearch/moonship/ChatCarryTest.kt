package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.CarryLook
import com.bgnresearch.moonship.bridge.ChatCarried
import com.bgnresearch.moonship.bridge.ChatCarry
import com.bgnresearch.moonship.bridge.carryOrder
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** All of a conversation goes on under another account or on another computer: what is said of it, and what is asked. */
class ChatCarryTest {
    @get:Rule val folder = TemporaryFolder()

    private fun there(at: String) = ChatCarry("studio", true, at, null, null, false, "")

    @Test fun onlyWhatCanBeCalledBackOffersToStay() {
        for (at in listOf("waits", "packs", "sends")) assertEquals(at, listOf(CarryAct.Stay), carrySays(there(at), null)!!.acts)
        assertEquals("it is there already", emptyList<CarryAct>(), carrySays(there("opens"), null)!!.acts)
        assertEquals(emptyList<CarryAct>(), carrySays(there("packs").copy(to = "Work", computer = false), null)!!.acts)
        val part = carrySays(there("sends").copy(part = .4), null)!!
        assertEquals(R.string.carry_sends to .4, part.words to part.sent)
        val failed = carrySays(there("sends").copy(failed = "studio did not answer."), null)!!
        assertEquals(listOf(CarryAct.Stay, CarryAct.Again) to "studio did not answer.", failed.acts to failed.said)
        assertEquals(listOf(CarryAct.NotNow, CarryAct.Choose), carrySays(there("asked").copy(why = "This needs a Mac."), null)!!.acts)
    }

    @Test fun whereItWentIsSaidUntilItGoesElsewhereAgain() {
        val carried = ChatCarried("Work", false, "s1", 5, "")
        assertNull(carrySays(null, null))
        assertEquals(R.string.carried_as to listOf(CarryAct.Open), carrySays(null, carried)!!.let { it.words to it.acts })
        assertEquals(R.string.carry_waits, carrySays(there("waits"), carried)!!.words)
    }

    @Test fun oneThatNamesNoConversationCannotBeOpened() = played(folder.root) {
        val phone = phone()
        program.tells = JSONObject("""{"carried":{"to":"Work","of":"account"},"carry":{"to":"studio","of":"computer","at":"sends","part":0.4}}""")
        program.tellState()
        assertNull(phone.line.state!!.carried)
        assertEquals(there("sends").copy(part = .4), phone.line.state!!.carry)
    }

    @Test fun whatMayHoldAKeyGoesOnlyWhereItIsNamed() {
        val plain = JSONObject(carryOrder("", 7, "studio", null))
        assertEquals("" to 7, plain.getJSONObject("from").let { it.getString("on") to it.getInt("terminal") })
        assertFalse(plain.has("private") || plain.has("go") || plain.getJSONObject("to").has("profile"))
        val order = JSONObject(carryOrder("", 7, "studio", "claude@work", listOf(".env"), go = true))
        assertEquals("""[".env"]""", order.getJSONArray("private").toString())
        assertTrue(order.getBoolean("go") && order.getJSONObject("to").getString("profile") == "claude@work")
    }

    @Test fun whatWouldGoAlongIsRead() {
        val look = CarryLook.of(JSONObject("""{"version":1,"agent":"claude","size":81000000,"behind":["npm run dev"],"code":{"name":"orbit","branch":"feature/login","commits":2,"changed":1,
            "private":[{"path":".env","size":12}]},"place":{"how":"made","folder":"~/orbit"}}"""))
        assertEquals(CarryLook(81_000_000, listOf("npm run dev"), CarryLook.Code("orbit", "feature/login", 2, 1, listOf(".env")), "~/orbit", true, null), look)
        val none = CarryLook.of(JSONObject("""{"version":1,"why":"studio has no Claude Code."}"""))
        assertEquals("studio has no Claude Code." to null, none.why to none.code)
    }

    @Test fun anAccountIsAskedForOnce() = played(folder.root) {
        val phone = phone()
        phone.line.carry("claude@work", go = false)
        val asked = program.did("carry").single()
        assertEquals("claude@work", asked.getString("profile"))
        assertTrue(asked.getString("key").isNotEmpty() && !asked.has("go"))
    }
}
