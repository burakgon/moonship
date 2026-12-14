package com.bgnresearch.moonship.bridge

import org.junit.Assert.*
import org.junit.Test

class UpgradeCheckTest {
    private fun layout(id: Int) = Writer().apply { tag(13, 1, 0, id, 0, 0, 0, id + 1) }.frame()
    private fun grid(count: Long) = Writer().apply { tag(8, 80 shl 16 or 24); long(count) }.frame()
    private fun output(size: Int) = Writer().apply { tag(6); blob(ByteArray(size)) }.frame()
    private fun UpgradeCheck.feed(id: Int, data: ByteArray) = accept(Packet(2, id, data))

    @Test fun completeReplacementRequiresTheSelectedListAndEveryGridByte() {
        val upgrade = UpgradeCheck(6)
        upgrade.feed(2, grid(4) + Writer().apply { tag(12); long(9) }.frame() + output(2))
        assertFalse(upgrade.complete)
        val entry = layout(6)
        upgrade.feed(1, entry.copyOf(5))
        upgrade.feed(2, output(2))
        assertFalse(upgrade.complete)
        upgrade.feed(1, entry.copyOfRange(5, entry.size))
        assertTrue(upgrade.complete)
        val next = output(16)
        upgrade.feed(2, next.copyOf(1))
        assertFalse(upgrade.complete)
        upgrade.feed(2, next.copyOfRange(1, next.size))
        assertTrue(upgrade.complete)
        upgrade.feed(2, grid(1))
        assertFalse(upgrade.complete)
        upgrade.feed(2, output(1))
        assertTrue(upgrade.complete)
    }

    @Test fun malformedUnrelatedAndOversizedRepliesCannotReplaceTheLiveView() {
        assertThrows(LinkException::class.java) { UpgradeCheck(6).feed(1, layout(7)) }
        assertThrows(LinkException::class.java) { UpgradeCheck(6).feed(2, output(2)) }
        assertThrows(LinkException::class.java) { UpgradeCheck(6).feed(2, grid(2) + output(3)) }
        assertThrows(LinkException::class.java) { UpgradeCheck(6).feed(2, grid(2) + grid(0)) }
        assertThrows(LinkException::class.java) { UpgradeCheck(6).feed(2, grid(2L * MIB + 1)) }
        assertThrows(LinkException::class.java) { UpgradeCheck(6).feed(3, grid(0)) }
        assertThrows(LinkException::class.java) { UpgradeCheck(6).accept(Packet(3, 1, byteArrayOf())) }
    }

    @Test fun recoveryCanAbandonReadOnlyQueriesButOptionalUpgradesMustWait() {
        for (request in listOf(Request.history("receipt"), Request.turn("receipt"), Request.inbox(2),
                Request.overview(), Request.programs(), Request.scroll(3, 0))) {
            assertFalse(request.blocksRecovery)
            assertTrue(request.blocksUpgrade)
        }
        for (request in listOf(Request.reply(2, "receipt", "answer", "once", true),
                Request.dismissQuestions(1, 7), Request.resume(2, "receipt"), Request.open())) {
            assertTrue(request.blocksRecovery)
            assertTrue(request.blocksUpgrade)
        }
        assertFalse(Request.focused(2, true).blocksUpgrade)
    }
}
