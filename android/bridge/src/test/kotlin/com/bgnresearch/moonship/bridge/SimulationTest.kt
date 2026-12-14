package com.bgnresearch.moonship.bridge

import java.nio.ByteBuffer
import org.junit.Assert.*
import org.junit.Test

class SimulationTest {
    private val serial = "emulator-5760"
    private val uuid = "cd67bc66-41f0-4fcc-bbe1-7e2f86f1a902"
    private val display = "$uuid:1:1080:2400"
    private val avd = "$serial device product:generic model:Pixel_9 transport_id:18446744073709551615"
    private val apple = """{"udid":"$uuid","state":"Booted","isAvailable":true,"name":"Ava","deviceTypeIdentifier":"iPhone-Duo"}"""
    private val screen = """{"displayId":3,"name":"Inner","primary":false,"active":true,"currentOrientation":"Portrait","nativeSize":[1080,2400]}"""

    private fun device() = AndroidEmulator.parse(avd.toByteArray()).single()

    private fun simulators(items: String) =
        AppleSimulator.parse("""{"devices":{"com.apple.CoreSimulator.SimRuntime.iOS-27-1-beta":[$items]}}""".toByteArray())

    private fun panels(items: String) = """{"result":{"displays":[$items]}}""".toByteArray()

    private fun image(state: String = display, w: Int = 1080, h: Int = 2400): ByteArray {
        val png = ByteBuffer.allocate(24)
        png.put(byteArrayOf(-119, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82))
        png.putInt(w).putInt(h)
        return "$state\n".toByteArray() + png.array()
    }

    private fun denied(block: () -> Unit) {
        assertThrows(LinkException::class.java) { block() }
    }

    @Test fun adbListsOnlyUnambiguousCanonicalOnlineEmulatorTransports() {
        val rows = listOf(
            "List of devices attached", avd,
            "0123456789ABCDEF device usb:4-2 transport_id:2",
            "10.0.2.2:5555 device transport_id:3", "emulator-5554 unauthorized transport_id:4",
            "emulator-5554 offline transport_id:4", "emulator-05554 device transport_id:4",
            "emulator-+5554 device transport_id:4", "emulator-99999 device transport_id:5",
            "emulator-22 device transport_id:6", "emulator-5556 device transport_id:0",
            "emulator-5558 device transport_id:7 transport_id:8", "emulator-5560 device transport_id:2;exit",
            "emulator-5562 device transport_id:9", "emulator-5562 device transport_id:10",
            "emulator-5564 device transport_id:11", "emulator-5566 device transport_id:11",
        )
        val device = AndroidEmulator.parse(rows.joinToString("\n").toByteArray()).single()
        assertEquals(serial, device.id)
        assertEquals("Pixel 9", device.name)
        assertEquals(ULong.MAX_VALUE, device.transport)
    }

    @Test fun transportSerialEmulatorBootOrientationAndBoundsPrecedeEveryAction() {
        val device = device()
        val frame = device.decode(image())
        assertTrue(frame.active)
        assertTrue(frame.sameDisplay(device.decode(image())))
        assertFalse(frame.sameDisplay(device().decode(image())))
        assertFalse(frame.sameDisplay(device.decode(image(display.replace(":1:", ":2:")))))
        assertFalse(frame.sameDisplay(device.decode(image(display.replace(uuid, uuid.uppercase())))))
        assertFalse(frame.sameDisplay(device.decode(image("$uuid:1:1080:1800", h = 1800))))
        denied { device().input(frame, SimulatorAction.Home) }
        val command = device.input(frame, SimulatorAction.Home)
        val checks = listOf("adb -t ${ULong.MAX_VALUE}", "get-serialno", serial, "ro.kernel.qemu", "boot_id",
            "mCurrentOrientation", "mCurrentLayerStackRect", display, "avd shell input keyevent KEYCODE_HOME")
        var previous = -1
        for (check in checks) {
            val next = command.indexOf(check)
            assertTrue(check, previous < next)
            previous = next
        }
    }

    @Test fun malformedOrOversizeScreensAreNeverUsedForControl() {
        for (bytes in listOf(image("x:0:1080:2400"), image("$uuid:9:1080:2400"), image("$display;exit"),
            image().dropLast(2).toByteArray(), image().also { it[it.size - 24] = 0 }, byteArrayOf(),
            image(w = 0), image(h = -1), image(w = 16385), image(h = 2000),
            image("$uuid:1:8192:8192", w = 8192, h = 8192),
        )) denied { device().decode(bytes) }
    }

    @Test fun touchAndHoldUseNativePixelBoundsAndCappedDuration() {
        val a = ScreenPoint(1.0, 0.5)
        val b = ScreenPoint(0.0, 1.0)
        fun touch(ms: Long, end: ScreenPoint = a) = SimulatorAction.Touch(a, end, ms).androidInput(320, 480)
        assertEquals("shell input tap 319 240", touch(419))
        assertEquals("shell input swipe 319 240 319 240 420", touch(420))
        assertEquals("shell input swipe 319 240 0 479 2500", touch(Long.MAX_VALUE, b))
        assertEquals("shell input swipe 319 240 0 479 60", touch(0, b))
        assertEquals("emu rotate", SimulatorAction.Rotate.androidInput(320, 480))
        assertEquals("shell input keyevent KEYCODE_BACK", SimulatorAction.Back.androidInput(320, 480))
        denied { touch(-1) }
        denied { SimulatorAction.Posture.Open.androidInput(320, 480) }
        denied { SimulatorAction.Pinch(a, 2.0).androidInput(320, 480) }
    }

    @Test fun neverTargetAnAliasPhysicalDeviceOrUnavailableSimulator() {
        val sim = simulators(listOf(apple, apple.replace("true", "false"),
            apple.replace("Booted", "Shutdown")).joinToString(",")).single()
        assertEquals(uuid.uppercase(), sim.id)
        assertTrue(sim.hasHinge && sim.canRotate)
        assertEquals("iOS 27.1", sim.runtime)
        val command = sim.capture(4)
        for (fragment in listOf("umask 077", "mktemp -d", "trap ", "simctl io ${sim.id} screenshot",
            "--mask=black", "--display=4", "frame.jpg")) assertTrue(fragment, fragment in command)
        assertFalse("booted" in command)
        denied { sim.capture(-1) }
        denied { sim.capture(65536) }
        denied { simulators(apple.replace(uuid, "booted")) }
        denied { simulators(apple.replace(uuid, "x;echo")) }
        denied { simulators("$apple,$apple") }
    }

    @Test fun activePanelAndOrientationMustStillMatchIncludingCoverState() {
        val sim = simulators(apple).single()
        val inside = sim.parseDisplays(panels(screen)).single()
        val point = ScreenPoint(0.35, 0.5)
        val tap = SimulatorAction.Touch(point, point, 0)
        val command = sim.input(inside, listOf(inside), tap)
        assertTrue("devicehubctl ${sim.id} touch 0.35 0.5 0.06 --display inner" in command)
        val outer = inside.copy(primary = true)
        assertTrue("hinge 122 0.6 --display outer" in sim.input(outer, listOf(outer), SimulatorAction.Posture.Book))
        assertTrue("device orientation rotate --timeout 8 --device ${sim.id} right" in
            sim.input(inside, listOf(inside), SimulatorAction.Rotate))
        for (next in listOf(outer, inside.copy(id = 4), inside.copy(active = false),
            inside.copy(orientation = "LandscapeLeft"), inside.copy(nativeSize = listOf(1200, 2000))))
            denied { sim.input(inside, listOf(next), tap) }
        val dark = outer.copy(active = false)
        denied { sim.input(dark, listOf(dark), tap) }
        denied { sim.parseDisplays(panels("$screen,$screen")) }
        denied { sim.parseDisplays(panels(screen.replace(":3,", ":65536,"))) }
    }

    @Test fun inferActivityOnlyForOneLitPrimaryOnNonFoldingDevices() {
        val panel = panels("""{"displayId":0,"primary":true,"name":"Watch","backlightState":"activeOn"}""")
        assertFalse(simulators(apple).single().parseDisplays(panel).single().active)
        val sim = simulators(apple.replace("iPhone-Duo", "iPad")).single()
        val lit = sim.parseDisplays(panel).single()
        assertTrue(lit.active)
        denied { sim.input(lit, listOf(lit), SimulatorAction.Posture.Closed) }
    }

    @Test fun strictFractionsAndPinchLimitsApplyToBothPlatforms() {
        val center = ScreenPoint(0.5, 0.5)
        val pinch = SimulatorAction.Pinch(center, 900.0)
        assertEquals("pinch 0.5 0.5 0.32 0.624 0.35", pinch.appleInput(false))
        val drag = SimulatorAction.Touch(center, ScreenPoint(0.3, 0.0), 315)
        assertEquals("drag 0.5 0.5 0.3 0.0 0.315", drag.appleInput(false))
        for (bad in listOf(Double.NaN, Double.POSITIVE_INFINITY, -0.1, 1.01)) {
            val point = ScreenPoint(bad, 0.5)
            denied { drag.copy(end = point).appleInput(true) }
            denied { drag.copy(start = point).androidInput(300, 400) }
            denied { pinch.copy(center = point).appleInput(true) }
        }
        denied { pinch.copy(center = ScreenPoint(0.98, 0.5)).appleInput(true) }
        denied { pinch.copy(factor = Double.POSITIVE_INFINITY).appleInput(true) }
        denied { SimulatorAction.Back.appleInput(false) }
    }
}
