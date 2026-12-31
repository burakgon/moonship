package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Device
import com.bgnresearch.moonship.bridge.DeviceList
import com.bgnresearch.moonship.bridge.DeviceWait
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The simulator or emulator that an agent works with: which one a step names, and the one that stands small over its chat. */
class ChatDeviceTest {
    private fun step(id: String, what: String, verb: String = "run", turn: String = "t", title: String = "Ran") =
        toldItem(JSONObject("""{"id":"$id","kind":"step","turn":"$turn","at":2,"verb":"$verb","state":"done"}""").put("what", what).put("title", title))
    private fun turn(id: String = "t", more: String = "") = toldItem(JSONObject("""{"id":"$id","kind":"turn","at":1,"began":1$more}"""))
    private fun name(what: String) = DeviceCommand.of(step("a", what)).let { if (it == null) "none" else it.name }

    @Test fun aCommandNamesItsDevice() {
        assertEquals("iPhone 17", name("""moonship device tap Count --on "iPhone 17""""))
        assertEquals("the one that is begun with", "Pixel 9", name("moonship device start 'Pixel 9' && sleep 2"))
        assertEquals("by its name from now on", "Tour", name("moonship device rename 'iPhone 17' Tour"))
        assertNull("left open, and there all the same", DeviceCommand.of(step("a", "moonship device picture"))!!.name)
        assertEquals("8C3D11B6-0000-4000-8000-0123456789AB", name("xcrun simctl launch 8C3D11B6-0000-4000-8000-0123456789AB com.example.app"))
        assertNull(DeviceCommand.of(step("a", "xcrun simctl openurl booted https://example.com"))!!.name)
        assertEquals("emulator-5554", name("adb -s emulator-5554 shell input tap 5 5"))
        assertEquals("Pixel_9", name("emulator -avd Pixel_9 -no-window"))
        assertEquals("iPhone 17", name("xcodebuild test -scheme App -destination 'platform=iOS Simulator,name=iPhone 17'"))
        for (none in listOf("moonship device list", "moonship browser open x", "xcrun simctl list", "adb devices", "adb start-server", "xcodebuild build -destination 'platform=iOS Simulator,name=iPhone 17'",
            "xcodebuild test -destination 'platform=macOS'", "echo adb shell", "grep device notes.txt")) assertEquals(none, "none", name(none))
        assertEquals("the last one of a line", "B", name("moonship device start A; moonship device start B"))
    }

    @Test fun anAgentsOwnToolIsKnownAsWell() {
        assertNotNull(DeviceCommand.of(step("a", "moonship_device_tap", "tool", title = "Used moonship")))
        assertNotNull("the way Claude names it", DeviceCommand.of(step("a", "", "tool", title = "mcp__moonship__moonship_device_screen")))
        assertNull(DeviceCommand.of(step("a", "moonship_device_list", "tool")))
        assertNull("nobody looks at a page there", DeviceCommand.of(step("a", "moonship_browser_open", "tool")))
    }

    @Test fun aPersonReadsANameAndNoNumber() {
        assertEquals("Pixel 9", DeviceCommand("avd:Pixel 9").called)
        assertNull(DeviceCommand("emulator-5554").called)
        assertNull(DeviceCommand("8C3D11B6-0000-4000-8000-0123456789AB").called)
    }

    @Test fun itIsTheOneOfTheTurnUnderWay() {
        val tap = step("a", "moonship device tap Count --on Tour")
        assertEquals(LittleDevice("t", "Tour", null), LittleDevice.of(listOf(turn(), tap), 0))
        assertNull("nothing was done with one", LittleDevice.of(listOf(turn(), step("a", "make")), 0))
        // The last of them leaves open which one it is, and the one before says so.
        assertEquals("Tour", LittleDevice.of(listOf(turn(), tap, step("b", "moonship_device_screen", "tool")), 0)!!.name)
        assertNull("the browser came after it", LittleDevice.of(listOf(turn(), tap, step("b", "moonship browser open example.com")), 0))
        assertEquals("and it after the browser", "Tour", LittleDevice.of(listOf(turn(), step("b", "moonship browser open example.com"), tap), 0)!!.name)
    }

    @Test fun itStaysForAWhileAfterTheTurn() {
        val tap = step("a", "moonship device tap Count --on Tour")
        val over = toldItem(JSONObject("""{"id":"t","kind":"turn","at":1,"began":1798735000000,"ms":61000,"end":"done"}"""))
        val ended = endedAt(over)!!
        assertEquals(ended + 600_000, LittleDevice.of(listOf(over, tap), ended)!!.until)
        assertNull("ten minutes later", LittleDevice.of(listOf(over, tap), ended + 600_001))
        assertEquals("the next turn goes on with it", "t", LittleDevice.of(listOf(over, tap, turn("u"), step("b", "make", turn = "u")), ended)!!.turn)
    }

    @Test fun itStandsInItsOwnShape() {
        assertEquals(LittleSize(72, 156), Little.of(1206, 2622))
        assertEquals("on its side", LittleSize(156, 72), Little.of(2622, 1206))
        assertEquals("never too small for a finger", LittleSize(56, 156), Little.of(100, 2000))
        assertTrue(Little.fits(346f, Little.of(1206, 2622)))
        assertFalse(Little.fits(345f, Little.of(1206, 2622)))
        assertEquals(12f, Little.top(LittleCorner.UpperEnd, 700f, 0f, Little.of(1206, 2622)))
    }

    private fun device(id: String, state: String, name: String = id, more: String = "") =
        Device.of(JSONObject("""{"id":"$id","system":"ios","form":"phone","name":"$name","state":"$state","last":${id.length}$more}"""))!!
    private fun list(vararg devices: Device) = DeviceList.of(JSONObject("{}")).copy(devices = devices.toList())

    @Test fun theOneThatIsLookedForComesToTheFront() {
        val all = list(device("one", "off", "Tour"), device("four", "on", "tour"), device("five5", "on", more = ""","users":[7]"""), device("avd:Pixel", "on", more = ""","serial":"emulator-5554""""))
        assertEquals("one that runs before one that is off", "four", all.seeks("Tour", null))
        assertEquals("one", all.seeks("one", null))
        assertEquals("avd:Pixel", all.seeks("Pixel", null))
        assertEquals("avd:Pixel", all.seeks("emulator-5554", null))
        assertEquals("it has another name by now", "five5", all.seeks("gone", 7))
        assertNull(all.seeks("gone", 8))
        assertNull(all.seeks("", null))
        assertEquals("looked at before", "four", all.chosen("four"))
        assertEquals("else the one an agent uses", "five5", all.chosen("one"))
        assertEquals("else the one that was used last", "threes", list(device("two", "on"), device("threes", "on"), device("the longest", "off")).chosen(null))
        assertNull(list(device("one", "off")).chosen("one"))
    }

    @Test fun whatIsNotSeenIsExplained() {
        val on = device("a", "on")
        assertNull("it is seen", DeviceSilence.of(on, null, live = true, seen = true))
        assertEquals(DeviceSilence.Coming, DeviceSilence.of(on, null, live = false, seen = false))
        assertEquals(DeviceSilence.Starting, DeviceSilence.of(device("a", "starting"), null, live = false, seen = false))
        assertEquals("the last picture of before stays", DeviceSilence.Coming, DeviceSilence.of(device("a", "starting"), null, live = false, seen = true))
        assertEquals("the list knows it first", DeviceSilence.Off, DeviceSilence.of(device("a", "off"), null, live = true, seen = true))
        assertEquals(DeviceSilence.Stopping, DeviceSilence.of(device("a", "stopping"), null, live = true, seen = true))
        assertEquals("it was restarted and is on again", DeviceSilence.Coming, DeviceSilence.of(on, DeviceWait.Off, live = false, seen = true))
        assertEquals(0f, DeviceSilence.of(on, DeviceWait.Dark, live = true, seen = true)!!.dim)
        assertEquals(DeviceSilence.Fault("Why"), DeviceSilence.of(on, DeviceWait.Fault("Why"), live = false, seen = true))
        assertEquals(DeviceSilence.Broken("Gone"), DeviceSilence.of(device("a", "off", more = ""","broken":"Gone""""), null, live = false, seen = false))
    }

    @Test fun itsKindIsSaidOnlyWhereItsNameDoesNotSayIt() {
        assertEquals("iPhone 17 · iOS 27.2", device("a", "on", "Tour", ""","model":"iPhone 17","version":"iOS 27.2"""").about)
        assertEquals("iOS 27.2", device("a", "on", "iPhone 17", ""","model":"iPhone 17","version":"iOS 27.2"""").about)
        assertEquals("Tour of it 2026-12-31 19.07.05", DevicesModel.named(device("a", "on", "Tour/of:it"), java.time.LocalDateTime.of(2026, 12, 31, 19, 7, 5)))
    }
}
