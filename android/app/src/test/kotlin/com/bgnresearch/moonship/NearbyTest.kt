package com.bgnresearch.moonship

import java.net.InetAddress
import org.junit.Assert.*
import org.junit.Test

class NearbyTest {
    @Test fun addressesRequireAUsableLocalInterfaceOrSingleLocalDnsLabel() {
        val v4 = InetAddress.getByName("192.168.7.2")
        val v6 = InetAddress.getByName("fd00::34")
        val unusable = listOf("0.0.0.0", "127.0.0.1", "224.0.0.1", "::", "::1", "fe80::12", "2001:db8::1")
            .map(InetAddress::getByName)
        assertEquals("192.168.7.2", localAddress(unusable + v6 + v4, null))
        assertEquals(v6.hostAddress, localAddress(unusable + v6, null))
        assertNull(localAddress(unusable, null))
        assertNull(localAddress(unusable, "outside.example"))
        assertNull(localAddress(unusable, "remote#"))
        assertEquals("mac-mini.local", localAddress(unusable, "mac-mini"))
    }

    @Test fun serviceNamesAllowHumanNamesButNotDirectionOverridesOrNewlines() {
        assertTrue(visibleServiceName("Mira’nın Mac’i"))
        for (name in listOf(null, "", "  ", "hidden\r\n", "computer\u200B", "a\u202Ebad", "ö".repeat(65)))
            assertFalse(visibleServiceName(name))
    }
}
