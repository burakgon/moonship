package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Credential
import com.bgnresearch.moonship.bridge.DeviceKind
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.NetworkAnswer
import com.bgnresearch.moonship.bridge.PhoneWish
import com.bgnresearch.moonship.bridge.base64
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

/** What becomes of the computers of a phone when one of them says which of its own are on it. */
class NeighboursTest {
    private val pin = "SHA256:" + ByteArray(32) { 4 }.base64().trimEnd('=')
    private val now = 1_800_000_000_000L

    /** An installation, as the messages have it and as it is kept here. */
    private fun digits(at: Int) = "%02x".format(at).repeat(16)
    private fun installation(at: Int) = ByteArray(16) { at.toByte() }.base64()

    private fun own(id: String, at: Int, name: String = id) =
        Profile(name, Endpoint("$id.local", "sam", 22, listOf(pin)), id, installation = installation(at), keeper = ByteArray(12).base64())
    private val mac = own("mac", 1, "MacBook Pro")

    private fun row(name: String, at: Int?, yours: Boolean = true, title: String = name, kind: String = "desktop") =
        JSONObject().put("name", name).put("id", at?.let(::digits)).put("title", title).put("kind", kind).put("state", "online").put("yours", yours)

    private fun answer(vararg rows: JSONObject, you: String? = "Pixel 10", all: Boolean = false, from: Int = 1): NetworkAnswer = NetworkAnswer.read(
        JSONObject().put("network", 1).put("revision", 7).put("here", JSONObject().put("id", digits(from)).put("name", "MacBook Pro").put("kind", "laptop"))
            .apply { if (you != null) put("you", JSONObject().put("name", you).put("all", all)).put("computers", JSONArray(rows.toList())) }.toString().encodeToByteArray())

    private fun List<Profile>.after(by: String, answer: NetworkAnswer): Changed {
        var made = 0
        return settled(by, answer, now) { "new-${++made}" }
    }

    @Test fun whatOneComputerGivesThisPhoneIsOnIt() {
        val changed = listOf(mac).after("mac", answer(row("studio", 2), row("mac-mini", 3, title = "Mac mini"), row("pc", 4, kind = "server"), row("lab", 5, yours = false), row("new", null)))
        assertEquals(listOf("mac", "new-1", "new-2", "new-3"), changed.computers.map { it.id })
        assertEquals(listOf("studio", "Mac mini", "pc"), changed.came.map { it.name })
        assertTrue(changed.went.isEmpty())
        for (one in changed.came) {
            assertFalse(one.own)
            assertTrue(one.valid && one.only("mac") && one.needsNothing())
        }
        assertEquals(DeviceKind.Server, changed.computers.last().kind)
        // Said once more it changes nothing.
        assertEquals(changed.computers, changed.computers.after("mac", answer(row("studio", 2), row("mac-mini", 3, title = "Mac mini"), row("pc", 4, kind = "server"))).computers)
    }

    /** It holds no sign-in and no way in of its own. */
    private fun Profile.needsNothing() = login == null && access == null && endpoint == Profile.NOWHERE

    @Test fun oneThatIsKnownByItselfStandsOnceAndKeepsItsAddress() {
        val studio = own("studio", 2, "My Studio").copy(login = Credential.password("fixture"))
        val changed = listOf(mac, studio).after("mac", answer(row("studio-1", 2, title = "studio")))
        assertEquals(listOf("mac", "studio"), changed.computers.map { it.id })
        assertTrue(changed.came.isEmpty())
        val now = changed.computers.last()
        assertEquals(listOf(Via("mac", "studio-1", "studio")), now.through)
        assertEquals("My Studio", now.name)
        assertTrue(now.own && now.login != null)
        // It loses the way over the other one and nothing else.
        val after = changed.computers.after("mac", answer())
        assertEquals(studio, after.computers.last().copy(kind = null))
        assertTrue(after.went.isEmpty())
    }

    @Test fun theComputerThatAnswersIsNotBehindItself() =
        assertEquals(listOf(mac), listOf(mac).after("mac", answer(row("itself", 1))).computers)

    @Test fun oneThatTwoComputersHaveStandsOnceAndStaysWithTheOther() {
        val second = own("mini", 9, "Mac mini")
        val one = listOf(mac, second).after("mac", answer(row("studio", 2))).computers
        val both = one.after("mini", answer(row("studio-b", 2, title = "studio"), from = 9)).computers
        assertEquals(3, both.size)
        assertEquals(listOf("mac", "mini"), both.last().through.map { it.by })
        val left = both.after("mac", answer())
        assertTrue(left.went.isEmpty())
        assertEquals(listOf("mini"), left.computers.last().through.map { it.by })
        assertEquals(both.last().id, left.computers.last().id)
        assertEquals(listOf("studio"), left.computers.after("mini", answer(from = 9)).went.map { it.name })
    }

    @Test fun whatWasTakenAwayRestsAndComesBackAsWhatItWas() {
        val before = listOf(mac).after("mac", answer(row("studio", 2))).computers.map { if (it.id == "mac") it else it.copy(name = "Upstairs", selected = 7) }
        val gone = before.after("mac", answer(row("studio", 2, yours = false)))
        assertEquals(listOf("Upstairs"), gone.went.map { it.name })
        assertEquals(listOf("mac"), gone.computers.here().map { it.id })
        assertEquals(now, gone.computers.last().rested)
        // Another answer in between does not begin its rest anew.
        assertEquals(gone.computers, gone.computers.settled("mac", answer(row("studio", 2, yours = false)), now + 5) { "new" }.computers)
        val back = gone.computers.after("mac", answer(row("studio-2", 2, title = "studio 2")))
        assertEquals(listOf(before.last().id), back.came.map { it.id })
        assertEquals("Upstairs", back.came.single().name)
        assertEquals(7, back.came.single().selected)
        assertNull(back.came.single().rested)
    }

    @Test fun itIsCalledAsThereUntilAPersonNamedItHere() {
        val before = listOf(mac).after("mac", answer(row("studio", 2))).computers
        assertEquals("Mac Studio", before.after("mac", answer(row("studio", 2, title = "Mac Studio"))).computers.last().name)
        val named = before.map { if (it.id == "mac") it else it.copy(name = "Upstairs") }
        assertEquals("Upstairs", named.after("mac", answer(row("studio", 2, title = "Mac Studio"))).computers.last().name)
        // Renamed there it is still the same one.
        assertEquals(1, before.after("mac", answer(row("big", 2, title = "big"))).computers.count { !it.own })
    }

    @Test fun aComputerThatNoLongerKnowsThePhoneTakesNothingAway() {
        val before = listOf(mac).after("mac", answer(row("studio", 2))).computers
        assertEquals(before, before.after("mac", answer(you = null)).computers)
        // Nor does one that is not on this phone.
        assertEquals(before, before.after("stranger", answer()).computers)
    }

    @Test fun oneThatWasTakenOffHereDoesNotComeBackBeforeTheOtherHeard() {
        val before = listOf(mac).after("mac", answer(row("studio", 2), row("pc", 4))).computers
        val studio = before.first { it.name == "studio" }
        val after = before.without(studio.id)
        assertEquals(setOf("studio"), after.first().told.leaves)
        assertEquals(listOf("mac", "pc"), after.map { it.through.firstOrNull()?.name ?: it.id })
        // The Mac was away and still says that it is on this phone.
        val late = after.after("mac", answer(row("studio", 2), row("pc", 4)))
        assertTrue(late.came.isEmpty())
        // It is offered again: a press brings it back.
        assertEquals(listOf("studio"), late.computers.missing("mac", answer(row("studio", 2), row("pc", 4))).map { it.name })
    }

    @Test fun removingTheOneInBetweenTakesAlongWhatNothingElseLeadsTo() {
        val known = own("pc", 4)
        val all = listOf(mac, known).after("mac", answer(row("studio", 2), row("mini", 3), row("pc", 4))).computers
        val after = all.without("mac")
        assertEquals(listOf("pc"), after.map { it.id })
        assertTrue(after.single().through.isEmpty() && after.single().own)
        assertEquals(all, all.without("nobody"))
    }

    @Test fun addedByItsAddressItStaysTheOneItWas() {
        val through = listOf(mac).after("mac", answer(row("studio", 2))).computers.map { if (it.id == "mac") it else it.copy(name = "Upstairs", selected = 3, keeper = ByteArray(12).base64()) }
        val now = through.joined(own("fresh", 2, "studio.local"))
        val before = through.last()
        assertEquals(before.id, now.id)
        assertEquals("Upstairs", now.name)
        assertEquals(before.through, now.through)
        assertTrue(now.own)
        assertEquals("What was written for it stays with it", before.account, now.account)
        assertEquals(3, now.selected)
        assertNull("Its Moonship was started anew", through.joined(own("fresh", 2).copy(keeper = ByteArray(12) { 1 }.base64())).selected)
        // Another computer at that address is another computer.
        assertEquals("fresh", through.joined(own("fresh", 8)).id)
        // One that rested is found again too, without the way that was taken back.
        val rested = through.map { if (it.id == "mac") it else it.copy(rested = 5) }
        assertEquals(before.id, rested.joined(own("fresh", 2)).id)
        assertTrue(rested.joined(own("fresh", 2)).through.isEmpty())
    }

    @Test fun onlyWhatThisPhoneHasNotIsOffered() {
        val said = answer(row("studio", 2, yours = false), row("pc", 4, yours = false), row("lab", 5), row("new", null, yours = false), row("self", 1, yours = false))
        assertEquals(listOf("studio", "pc"), listOf(mac).missing("mac", said).map { it.name })
        assertEquals("One that is here by itself needs no other way", listOf("pc"), listOf(mac, own("studio", 2)).missing("mac", said).map { it.name })
        assertTrue(listOf(mac).missing("mac", null).isEmpty())
        assertTrue(listOf(mac).missing("mac", answer(you = null)).isEmpty())
    }

    @Test fun aComputerHearsOnceWhatItHasNotHeardYet() {
        val first = PhoneThere()
        assertTrue("The name is told with every message", first.wishes(null, "Pixel 10").isEmpty())
        assertEquals(listOf(PhoneWish.Name("Work")), first.wishes("Work", "Pixel 10"))
        val told = first.heard(answer(you = "Work"), listOf(PhoneWish.Name("Work")))
        assertTrue(told.wishes("Work", "Pixel 10").isEmpty())
        // The person took the name back.
        assertEquals(listOf(PhoneWish.Name("Pixel 10")), told.wishes(null, "Pixel 10"))
        val left = PhoneThere(leaves = setOf("studio", "pc"), joins = true)
        assertEquals("It has to know the phone before anything else", listOf(PhoneWish.Join, PhoneWish.Leave(listOf("pc", "studio"))), left.wishes(null, "Pixel 10"))
        val wishes = left.wishes(null, "Pixel 10")
        val after = left.heard(answer(row("studio", 2, yours = false), row("pc", 4)), wishes)
        assertEquals("What it still has on the phone it is told again", setOf("pc"), after.leaves)
        assertFalse(after.joins)
        assertEquals("Where it does not know the phone nothing was done", left, left.heard(answer(you = null), wishes))
    }

    @Test fun aNameGivenOnAComputerIsThePhonesOwn() {
        fun PhoneThere.named(there: String, wishes: List<PhoneWish> = emptyList()) = renamed(answer(you = there), "Pixel 10", wishes)
        assertNull(PhoneThere().named("Pixel 10"))
        assertNull("The computer has two of them", PhoneThere().named("Pixel 10 2"))
        assertEquals("Pixel 10 Pro", PhoneThere().named("Pixel 10 Pro"))
        assertEquals("Sam’s phone", PhoneThere().named("Sam’s phone"))
        assertNull("It said so before", PhoneThere(known = "Work").named("Work"))
        assertNull("It was told a name just now", PhoneThere().named("Work", listOf(PhoneWish.Name("Work"))))
        assertNull(PhoneThere().renamed(answer(you = null), "Pixel 10", emptyList()))
    }

    @Test fun aComputerIsAskedOnceOnEveryConnectionOfItsOwnAndWhenItsNumberChanged() {
        fun due(number: Long?, own: Boolean = true, link: Long = 1, asked: Pair<Long, Long>? = 1L to 41L, fails: Boolean = false, revision: Long? = 41) =
            due(own, number, link, asked, fails, revision)
        assertEquals("It has to hear who this phone is", Due.Ask, due(41, asked = null, revision = null))
        assertEquals("Another connection", Due.Ask, due(41, link = 2))
        assertEquals("Something changed there", Due.Ask, due(42))
        assertEquals("It counts nothing", Due.Ask, due(40))
        assertEquals(Due.Nothing, due(41))
        assertEquals("The answer was already of now", Due.Nothing, due(43, revision = 43))
        assertEquals("Nobody answered yet", Due.Ask, due(41, fails = true))
        assertEquals("Its Moonship is older", Due.Older, due(null))
        // Over another computer nobody can ask it, whatever stands in its list.
        for (number in listOf(41L, 42L, null)) assertEquals("$number", Due.Nothing, due(number, own = false, asked = null, revision = null))
    }

    @Test fun itSaysWhatBecomesOfThePhoneOnAComputerThatIsRemoved() {
        assertEquals(After.Forgets, after(own = true, hears = true, online = true, listed = true))
        assertEquals(After.Away, after(own = true, hears = false, online = false, listed = true))
        assertEquals("Its Moonship is older", After.Older, after(own = true, hears = false, online = true, listed = true))
        // It has no row for this phone that somebody would have to remove.
        assertNull(after(own = true, hears = false, online = true, listed = false))
        assertNull(after(own = false, hears = false, online = false, listed = true))
    }

    /** The line over the list says that they come for as long as there is something to wait for. */
    @Test fun nothingMoreIsWaitedForOnceAllAreHereOrOneDoesNotCome() {
        fun over(stands: String) = stands.toList().brought({ it == 'h' }, { it == 'n' })
        assertFalse(over("..."))
        assertFalse(over("h.h"))
        assertTrue(over("hhh"))
        assertTrue(over("h.n"))
        // None was given.
        assertTrue(over(""))
    }
}
