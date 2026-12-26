package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Tailnet
import com.bgnresearch.moonship.bridge.Tailnet.Stands
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the pages say of the network and ask a person for, and which of its computers are on this phone already. */
class TailnetStandTest {
    private fun stand(stands: Stands, signedIn: Boolean = true, paused: Boolean = false, broken: Int? = null) = TailnetStand(Tailnet.State(stands = stands, signedIn = signedIn), paused = paused, broken = broken)
    private fun says(words: Int) = AppWords.english.one(words) to AppWords.turkish.one(words)
    private fun one(name: String, online: Boolean = true, address: String = "100.64.0.7") = Tailnet.Machine(name, name, "$name.example.ts.net", address, "linux", online)

    @Test fun eachWayItStandsHasItsWordsAndAsksForWhatHelps() {
        fun of(stand: TailnetStand) = says(stand.words).first to stand.need
        assertEquals("Not signed in" to null, of(stand(Stands.Off, signedIn = false)))
        assertEquals("On" to null, of(stand(Stands.On)))
        assertEquals("Connecting" to null, of(stand(Stands.Starting)))
        assertEquals("Off" to null, of(stand(Stands.Off, paused = true)))
        assertEquals("Waiting for approval" to TailnetNeed.Approval, of(stand(Stands.Approval)))
        assertEquals("Waiting for a signature" to TailnetNeed.Signature, of(stand(Stands.Locked)))
        assertEquals("Sign in again" to TailnetNeed.SignIn, of(stand(Stands.Expired)))
        assertEquals("Not connected" to TailnetNeed.Again, of(stand(Stands.Failed)))
        // The library could not be begun at all; in the network all the same, there is nothing to do.
        assertEquals("Not connected" to TailnetNeed.Again, of(stand(Stands.Off, broken = R.string.tailscale_unreached)))
        assertNull(stand(Stands.On, broken = R.string.tailscale_unreached).need)
        // Switched off by a person it asks for nothing.
        assertNull(stand(Stands.Expired, paused = true).need)
        assertEquals("Waiting for your sign-in", says(stand(Stands.SignIn, signedIn = false).copy(signingIn = true).words).first)
    }

    @Test fun onlyWhatAPersonHasToDoIsMarkedAndTheButtonSaysWhichSignInItIs() {
        assertTrue(listOf(Stands.Approval, Stands.Locked, Stands.Expired).all { stand(it).asks })
        assertFalse(listOf(Stands.On, Stands.Starting, Stands.Failed, Stands.Off).any { stand(it).asks })
        assertEquals("Sign In to Tailscale" to "Tailscale’e Giriş Yap", says(stand(Stands.Off, signedIn = false).signIn))
        assertEquals("Sign In Again" to "Yeniden Giriş Yap", says(stand(Stands.Expired).signIn))
        assertEquals("Waiting for Your Sign-In" to "Girişiniz Bekleniyor", says(stand(Stands.Expired).copy(signingIn = true).signIn))
        // A first sign-in that failed says why, too.
        assertEquals(R.string.tailscale_unreached, stand(Stands.Failed, signedIn = false).trouble)
        assertEquals(R.string.tailscale_no_page, stand(Stands.Off, signedIn = false, broken = R.string.tailscale_no_page).trouble)
        assertNull(stand(Stands.Off, signedIn = false).trouble)
    }

    @Test fun thoseOnlineComeFirstAndNoneIsShownWhileThePhoneIsAway() {
        val state = Tailnet.State(stands = Stands.On, signedIn = true, computers = listOf(one("attic", online = false), one("pc"), one("studio")))
        assertEquals(listOf("pc", "studio", "attic"), state.choices.map { it.name })
        assertEquals(emptyList<Tailnet.Machine>(), state.copy(stands = Stands.Starting).choices)
        assertEquals(listOf("Already here", "Online", "Not online"), listOf(one("a").words(here = true), one("a").words(here = false), one("a", online = false).words(here = false)).map { says(it).first })
        // One that has no name in the network is reached by its address.
        assertEquals(listOf("pc.example.ts.net", "100.64.0.7"), listOf(one("pc"), one("pc").copy(host = "")).map { it.at })
    }

    @Test fun aComputerOfThisPhoneIsKnownByEveryAddressThatLeadsThere() {
        val studio = one("studio")
        for (address in listOf("100.64.0.7", "studio.example.ts.net", "Studio.Example.ts.net.", "studio")) assertTrue(address, studio.isAt(listOf("192.0.2.4", address)))
        for (address in listOf("100.64.0.70", "studio.local", "studio.other.ts.net", "")) assertFalse(address, studio.isAt(listOf(address)))
        assertFalse(studio.isAt(emptyList()))
        // Without a name in the network an empty one leads to nobody.
        assertFalse(studio.copy(host = "").isAt(listOf("")))
        assertTrue(one("pc", address = "fd7a:115c:a1e0::7").isAt(listOf("[FD7A:115C:A1E0:0:0:0:0:7]")))
    }
}
