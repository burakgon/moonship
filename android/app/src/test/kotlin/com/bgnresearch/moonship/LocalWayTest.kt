package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.NetworkProxy
import com.bgnresearch.moonship.bridge.ProxyKind
import org.junit.Assert.assertEquals
import org.junit.Test

/** Who is asked for the local network: Android 17 keeps an app out of it until the person said yes, and a computer on the internet is
 * reached without it. */
class LocalWayTest {
    private fun computer(host: String, alternate: String = "", jump: String? = null, proxy: NetworkProxy? = null) =
        Profile("Computer", Endpoint(host, "me", 22), alternate = alternate, jump = jump, proxy = proxy)
    private fun Profile.way(vararg others: Profile) = localWay { id -> others.firstOrNull { it.id == id } }

    @Test fun aComputerOnTheInternetIsReachedWhateverWasAnswered() {
        assertEquals(LocalWay.No, computer("build.example.com").way())
        assertEquals(LocalWay.No, computer("203.0.113.7").way())
        assertEquals(LocalWay.No, computer("build.example.com", alternate = "203.0.113.7").way())
    }

    @Test fun aComputerAtHomeIsReachedOnlyThroughTheLocalNetwork() {
        assertEquals(LocalWay.Only, computer("studio.local").way())
        assertEquals(LocalWay.Only, computer("192.168.1.20").way())
        assertEquals(LocalWay.Only, computer("192.168.1.20", alternate = "studio.local").way())
    }

    @Test fun oneThatHasAnotherAddressIsReachedOverThatWhereTheLocalNetworkIsRefused() {
        assertEquals(LocalWay.One, computer("192.168.1.20", alternate = "home.example.com").way())
        assertEquals(LocalWay.One, computer("home.example.com", alternate = "studio.local").way())
    }

    @Test fun overAnotherComputerTheWayToThatOneCounts() {
        val near = computer("studio.local")
        val far = computer("gate.example.com")
        assertEquals(LocalWay.Only, computer("10.0.0.8", jump = near.id).way(near, far))
        // The address behind it is that computer's to reach, also where it looks like one at home.
        assertEquals(LocalWay.No, computer("10.0.0.8", jump = far.id).way(near, far))
    }

    @Test fun overAProxyTheWayToTheProxyCounts() {
        fun proxy(host: String) = NetworkProxy(ProxyKind.entries.first(), host, 1080, "", "")
        assertEquals(LocalWay.No, computer("studio.local", proxy = proxy("proxy.example.com")).way())
        assertEquals(LocalWay.Only, computer("build.example.com", proxy = proxy("192.168.1.1")).way())
    }
}
