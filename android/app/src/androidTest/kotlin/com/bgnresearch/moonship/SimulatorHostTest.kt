package com.bgnresearch.moonship

import androidx.test.ext.junit.runners.AndroidJUnit4
import com.bgnresearch.moonship.bridge.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
internal class SimulatorHostTest : EmulatorClient() {
    private val start = ScreenPoint(0.5, 0.65)
    private val end = ScreenPoint(0.5, 0.25)
    private val tap = SimulatorAction.Touch(start, start, 120)

    @Test fun sshScriptsPinPanelsAndRejectOldCaptures() {
        assumeTrue(options.getString("avd") != "yes")
        loginSSH()
        runBlocking(Dispatchers.Main) {
            val service = host.service()
            val phone = AppleSimulator.running(service).single()
            assertTrue(phone.supportsTouch(service) && phone.hasHinge)
            val original = phone.frame(service)
            assertTrue(original.active)
            assertEquals(960, RemotePicture.decode(original.bytes).width)
            val cover = phone.frame(service, 0)
            assertFalse(cover.active)
            assertEquals(440, RemotePicture.decode(cover.bytes).width)
            phone.send(service, original, tap)
            phone.send(service, original, SimulatorAction.Touch(start, end, 600))
            phone.send(service, original, SimulatorAction.Pinch(start, 1.2))
            phone.send(service, original, SimulatorAction.Rotate)
            val stale = runCatching { phone.send(service, original, tap) }.exceptionOrNull()
            assertEquals(Failure.Conflict, (stale as LinkException).failure)
            phone.send(service, phone.frame(service), SimulatorAction.Posture.Closed)
            assertEquals(0, phone.frame(service).panel?.id)
            val before = host.files().list("/home/guest")
            assertTrue(before.files.none { it.name == "adb-requested" })
            val android = AndroidEmulator.running(service).single()
            val first = android.frame(service)
            assertEquals(480, RemotePicture.decode(first.bytes).width)
            android.send(service, first, tap)
            android.send(service, first, SimulatorAction.Rotate)
            val outdated = runCatching { android.send(service, first, tap) }.exceptionOrNull()
            assertEquals(Failure.Remote, (outdated as LinkException).failure)
            val events = host.files().revision("/home/guest/simulator-events").bytes().decodeToString().lines()
            assertEquals(1, events.count { it.startsWith("touch") })
            assertEquals(1, events.count { it == "shell input tap 240 572" })
            assertEquals(4, events.count { it.endsWith("--display inner") })
        }
    }

    @Test fun sshRealAndroidEmulatorWithSeparateAdbServer() {
        assumeTrue(options.getString("avd") == "yes")
        loginSSH()
        runBlocking(Dispatchers.Main) {
            val service = host.service()
            val device = AndroidEmulator.running(service).single()
            assertEquals("emulator-5760", device.id)
            assertTrue(device.name.startsWith("sdk gphone"))
            val first = device.frame(service)
            assertTrue(first.active)
            val bitmap = RemotePicture.decode(first.bytes)
            assertEquals(setOf(1080, 2400), setOf(bitmap.width, bitmap.height))
            device.send(service, first, SimulatorAction.Home)
            device.send(service, first, SimulatorAction.Touch(start, end, 250))
            delay(500)
            val drawer = device.frame(service)
            assertTrue(drawer.sameDisplay(first))
            assertFalse(first.bytes.contentEquals(drawer.bytes))
            device.send(service, drawer, SimulatorAction.Back)
            device.send(service, drawer, SimulatorAction.Rotate)
            delay(700)
            assertTrue(device.frame(service).active)
            device.send(service, device.frame(service), SimulatorAction.Home)
        }
    }
}
