package com.bgnresearch.moonship

import android.annotation.SuppressLint
import android.content.Context
import android.view.ViewGroup
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.compose.LifecycleStartEffect
import com.bgnresearch.moonship.bridge.ChatItem
import kotlinx.coroutines.delay

/* The simulator or emulator that a chat's agent works with (0.61): under the step that did, and small over the chat, live, where the page of the browser stands. */

/** What a step did with one: by `moonship device`, by Xcode's own `simctl`, by `adb`, or in a test that runs on one. [name] is it as the step names it: by its name,
 * its id or an emulator's number; none where that is left open. */
internal class DeviceCommand(val name: String?) {
    /** What a person calls it, where the step has more than its number. */
    val called: String? get() = name?.takeUnless { ID.matches(it) || it.startsWith("emulator-") }?.removePrefix("avd:")

    companion object {
        private const val TOOL = "moonship_device_"
        /** Nobody looks at a device by these. */
        private val APART = setOf("list", "kinds", "help", "delete", "runtime", "runtimes", "pair", "devices", "version", "start-server", "kill-server", "connect", "disconnect")
        /** What `moonship device` does to the one that is named next. */
        private val BEGINS = setOf("start", "stop", "restart", "erase", "create", "rename")
        /** What each of them is called by, or has in its line. */
        private val SIGNS = listOf("simctl", "adb", "device", "emulator", "xcodebuild")
        private val ID = Regex("[0-9A-Fa-f]{8}(-[0-9A-Fa-f]{4}){3}-[0-9A-Fa-f]{12}")

        /** The last one of a [step]; none where it did something else. */
        fun of(step: ChatItem): DeviceCommand? {
            if (step.kind != "step") return null
            val line = step.json.optString("what")
            // A tool of the agent's says its name alone.
            for (said in listOf(line, step.title)) said.substringAfter(TOOL, "").takeWhile { it.isLetter() || it == '_' }.takeIf { it.isNotEmpty() && it !in APART }?.let { return DeviceCommand(null) }
            // Most lines have nothing of it, and a long turn has many.
            if (step.json.optString("verb") != "run" || SIGNS.none { it in line }) return null
            return BrowserCommand.parts(line).asReversed().firstNotNullOfOrNull(::read)
        }

        private fun read(words: List<String>): DeviceCommand? {
            val rest = words.drop(1)
            fun after(option: String) = rest.indexOf(option).takeIf { it >= 0 }?.let { rest.getOrNull(it + 1) }
            return when (BrowserCommand.fileName(words.firstOrNull() ?: return null)) {
                "xcrun" -> read(rest)
                "moonship" -> {
                    // One of another computer is not in the list of this one.
                    val what = rest.getOrNull(1)?.takeIf { rest[0] == "device" && it !in APART } ?: return null
                    val own = rest.getOrNull(2)?.takeIf { what in BEGINS && !it.startsWith("-") } ?: return DeviceCommand(after("--on"))
                    DeviceCommand(if (what == "rename") rest.getOrNull(3) ?: own else own)
                }
                "simctl" -> if (rest.isEmpty() || rest[0] in APART) null else DeviceCommand(rest.drop(1).firstOrNull { !it.startsWith("-") }?.takeIf { it != "booted" })
                "adb" -> {
                    val serial = after("-s")
                    val what = rest.firstOrNull { !it.startsWith("-") && it != serial }
                    if (what == null || what in APART) null else DeviceCommand(serial)
                }
                "emulator" -> (after("-avd") ?: rest.firstOrNull { it.startsWith("@") }?.drop(1))?.let(::DeviceCommand)
                "xcodebuild" -> {
                    val place = after("-destination")?.takeIf { "Simulator" in it && rest.any { word -> word.startsWith("test") } } ?: return null
                    val told = place.split(",").associate { it.substringBefore("=").trim() to it.substringAfter("=", "") }
                    DeviceCommand((told["id"] ?: told["name"])?.ifEmpty { null })
                }
                else -> null
            }
        }
    }
}

/** Opens the device that a step worked with, live, on this phone. */
@Composable
internal fun StepDevice(fleet: Fleet, host: Computer, session: Session, item: ChatItem) {
    val command = remember(item) { DeviceCommand.of(item) } ?: return
    LaunchedEffect(host.connectionId) { host.lookForDevices() }
    if (host.hasDevices) WordButton(command.called?.let { t(R.string.dev_show_one, visibleText(it)) } ?: t(R.string.dev_show), "step-device-${item.id}", Modifier.padding(start = Work.words), arrow = true) {
        fleet.openDevices(host, command.name, session.id, straight = true)
    }
}

/** The device that a chat's agent worked with last, in the turn under way or not long before. [name] is it as the last of the steps names it that says so, [until] when it goes by itself. */
internal data class LittleDevice(val turn: String, val name: String?, val until: Long?) {
    companion object {
        /** What was made on one is looked at as the turn ends, and stays while the next one goes on with it: so long, in milliseconds. */
        private const val STAYS = 600_000L

        /** Of a conversation's [items] at [now]; none where the browser came after it. */
        fun of(items: List<ChatItem>, now: Long): LittleDevice? {
            var before = items.size
            repeat(3) {
                val from = (before - 1 downTo 0).firstOrNull { items[it].kind == "turn" } ?: return null
                val turn = items[from]
                val until = if (turn.json.has("end")) (endedAt(turn) ?: 0) + STAYS else null
                if (until != null && until < now) return null
                var met = false
                var name: String? = null
                for (at in before - 1 downTo from) {
                    val item = items[at].takeIf { it.kind == "step" && it.turn == turn.id } ?: continue
                    val command = DeviceCommand.of(item)
                    if (command != null) {
                        met = true
                        name = command.name ?: continue
                        break
                    } else if (!met && BrowserCommand.of(item) != null) return null
                }
                if (met) return LittleDevice(turn.id, name, until)
                before = from
            }
            return null
        }
    }
}

/** What stands small over a chat: what its agent worked with last, a device or a page of the browser. */
internal class LittleSight private constructor(val turn: String, val page: LittlePage?, val device: LittleDevice?) {
    /** How large it stands there; none of a device until its screen is to be seen. */
    fun size(room: ChatRoom): LittleSize? = if (device == null) Little.PAGE else room.littleScreen?.let { Little.of(it.width, it.height) }

    companion object {
        fun of(items: List<ChatItem>, now: Long): LittleSight? = LittleDevice.of(items, now)?.let { LittleSight(it.turn, null, it) } ?: LittlePage.of(items)?.let { LittleSight(it.turn, it, null) }
    }
}

/** The screen of it that is seen: which device it is of, and how large that is. */
internal data class LittleScreen(val id: String, val name: String, val width: Int, val height: Int)

/** Its screen, watched while the chat is in front. There is nothing to be seen of it until that is here, so one that is off, or that is not there, takes no room. */
@Composable
internal fun LittleDeviceView(room: ChatRoom, device: LittleDevice) {
    val host = room.host
    val model = remember(room) { DevicesModel(host, small = true) { _, _ -> } }
    LifecycleStartEffect(model) {
        model.begins()
        onStopOrDispose { model.rests() }
    }
    LaunchedEffect(model.list, device.name) { model.follows(device.name, room.terminal) }
    val one = model.device
    val screen = model.playback.screen
    val live = model.playback.live
    val gone = model.front == null
    LaunchedEffect(one?.id, one?.name, screen, live, gone) {
        // The last picture stays while the line is gone, as behind the page of the device itself.
        if (gone) room.littleScreen = null else if (live && one != null && screen != null) room.littleScreen = LittleScreen(one.id, one.name, screen.width, screen.height)
    }
    LaunchedEffect(device.turn, device.until) {
        delay(((device.until ?: return@LaunchedEffect) - host.clockNow * 1000).coerceAtLeast(0))
        room.littleGone = device.turn
    }
    AndroidView({ DeviceStamp(it, model.playback) }, Modifier.fillMaxSize().clearAndSetSemantics { }, onRelease = {
        it.shows(null)
        room.littleScreen = null
        model.close()
    }) { it.shows(model.playback.glass) }
}

/** The picture of a device alone, over all of its place: nothing here takes a finger. */
@SuppressLint("ViewConstructor")
internal class DeviceStamp(context: Context, private val playback: DevicePlayback) : ViewGroup(context) {
    private var shown: DeviceGlassView? = null
    /** It takes the place of [shown] once it is on the glass. */
    private var coming: DeviceGlassView? = null

    fun shows(glass: DeviceGlass?) {
        if (glass == null) {
            listOfNotNull(shown, coming).forEach(DeviceGlassView::leaves)
            shown = null
            coming = null
        } else if (glass !== shown?.glass && glass !== coming?.glass) {
            coming?.leaves()
            coming = DeviceGlassView(context, glass, playback) {
                if (coming !== it) return@DeviceGlassView
                shown?.leaves()
                shown = it
                coming = null
            }.also(::addView)
        }
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), MeasureSpec.getSize(heightMeasureSpec))
        for (at in 0 until childCount) getChildAt(at).measure(MeasureSpec.makeMeasureSpec(measuredWidth, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(measuredHeight, MeasureSpec.EXACTLY))
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) { for (at in 0 until childCount) getChildAt(at).layout(0, 0, right - left, bottom - top) }
}
