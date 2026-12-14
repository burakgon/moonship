package com.bgnresearch.moonship.bridge

import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.withContext
import kotlinx.coroutines.ensureActive
import org.json.JSONObject

/** Select only available, booted Xcode simulators and always pass an
 * explicit UDID. A dark cover display cannot receive a touch. */
class AppleSimulator private constructor(
    override val id: String,
    override val name: String,
    val runtime: String,
    val deviceType: String,
) : Simulation {
    val hasHinge get() = deviceType.contains("duo", ignoreCase = true)
    override val canRotate get() = runtime.startsWith("iOS")

    internal fun parseDisplays(bytes: ByteArray): List<SimulatorDisplay> = validated {
        val panels = JSONObject(bytes.utf8Strict()).getJSONObject("result").getJSONArray("displays")
        verify(panels.length() <= 64, Failure.Overflow)
        val seen = mutableSetOf<Int>()
        List(panels.length()) { index ->
            val panel = panels.getJSONObject(index)
            val number = panel.number("displayId")
            verify(number in 0..65_535 && seen.add(number.toInt()))
            val primary = panel.booleanIfPresent("primary")
            val single = !hasHinge && panels.length() == 1 && primary == true &&
                panel.opt("backlightState") == "activeOn"
            val orientation = if (panel.isNull("currentOrientation")) null else panel.text("currentOrientation")
            val size = if (panel.isNull("nativeSize")) null else {
                val dimensions = panel.getJSONArray("nativeSize")
                verify(dimensions.length() == 2)
                List(2) { i ->
                    val n = dimensions.get(i)
                    verify(n is Int && n in 1..65_535)
                    n as Int
                }
            }
            SimulatorDisplay(number.toInt(), panel.text("name"), panel.booleanIfPresent("active") ?: single,
                primary, orientation, size)
        }
    }

    private suspend fun displays(ssh: SSH): List<SimulatorDisplay> {
        val query = "exec xcrun devicectl device info displays --timeout 5 --device $id --json-output -"
        val bytes = ssh.run(query, limit = MIB, millis = 7000)
        return withContext(Dispatchers.Default) { parseDisplays(bytes) }
    }

    internal fun capture(display: Int?): String {
        verify(display == null || display in 0..65_535)
        val option = display?.let { "--display=$it" }.orEmpty()
        // simctl writes to a file even for "-". One private directory per
        // frame, including cleanup when the SSH channel is cancelled.
        return simulatorScript($$"""
            set -eu
            umask 077
            dir=$(mktemp -d "${TMPDIR:-/tmp}/moonship-view.XXXXXXXX")
            trap 'rm -f "$dir/frame.jpg"; rmdir "$dir"' EXIT
            trap 'exit 1' HUP INT TERM
            xcrun simctl io $$id screenshot --type=jpeg --mask=black $$option "$dir/frame.jpg" >/dev/null
            cat "$dir/frame.jpg"
        """.trimIndent())
    }

    override suspend fun frame(ssh: SSH, display: Int?): SimulationFrame {
        val panels = try { displays(ssh) } catch (error: LinkException) {
            // Older Xcode can take a single, view-only screenshot.
            if (hasHinge || display != null || error.failure != Failure.Remote) throw error
            emptyList()
        }
        val panel = panels.firstOrNull { if (display == null) it.active else it.id == display }
        verify(panel != null || display == null && !hasHinge, Failure.Conflict)
        currentCoroutineContext().ensureActive()
        val data = ssh.run(capture(panel?.id), limit = 12 * MIB, millis = 10_000)
        verify(data.size >= 3 && data[0] == (-1).toByte() && data[1] == (-40).toByte() && data[2] == (-1).toByte())
        return SimulationFrame(this, data, panels, panel)
    }

    suspend fun supportsTouch(ssh: SSH): Boolean {
        val check = path + "if command -v devicehubctl >/dev/null; then printf yes; fi"
        return ssh.run(simulatorScript(check), limit = 128, millis = 4000).contentEquals("yes".toByteArray())
    }

    internal fun input(panel: SimulatorDisplay, latest: List<SimulatorDisplay>, action: SimulatorAction): String {
        verify(panel.active && panel == latest.singleOrNull { it.id == panel.id }, Failure.Conflict)
        if (action == SimulatorAction.Rotate) {
            verify(canRotate, Failure.Unsupported)
            return "exec xcrun devicectl device orientation rotate --timeout 8 --device $id right"
        }
        val option = if (!hasHinge) "" else when (panel.primary) {
            true -> " --display outer"
            false -> " --display inner"
            null -> throw LinkException(Failure.Conflict)
        }
        return simulatorScript(path + "exec devicehubctl $id ${action.appleInput(hasHinge)}$option")
    }

    override suspend fun send(ssh: SSH, frame: SimulationFrame, action: SimulatorAction) {
        verify(frame.device === this, Failure.Conflict)
        val panel = frame.panel ?: throw LinkException(Failure.Conflict)
        val command = input(panel, displays(ssh), action)
        currentCoroutineContext().ensureActive()
        ssh.run(command, limit = 32_768, millis = if (action == SimulatorAction.Rotate) 10_000 else 15_000)
    }

    companion object {
        private val path = $$"""
            export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/.local/bin:$HOME/Library/Application Support/Moonship/Tools"

        """.trimIndent()
        private val uuid = Regex(UUID_PATTERN)

        private fun JSONObject.booleanIfPresent(name: String): Boolean? =
            if (isNull(name)) null else get(name) as? Boolean ?: throw LinkException(Failure.Invalid)

        internal fun parse(bytes: ByteArray): List<AppleSimulator> = validated {
            val runtimes = JSONObject(bytes.utf8Strict()).getJSONObject("devices")
            val devices = mutableListOf<AppleSimulator>()
            val seen = mutableSetOf<String>()
            for (key in runtimes.keys()) {
                val parts = key.substringAfterLast('.').split('-')
                val version = parts.drop(1).takeWhile { it.toIntOrNull() != null }.joinToString(".")
                val runtime = (parts.first() + " " + version).trim()
                val items = runtimes.getJSONArray(key)
                for (index in 0 until items.length()) {
                    val row = items.getJSONObject(index)
                    if (row.booleanIfPresent("isAvailable") != true || row.text("state") != "Booted") continue
                    val id = row.text("udid").uppercase(Locale.ROOT)
                    verify(uuid.matches(id) && seen.add(id))
                    val type = if (row.isNull("deviceTypeIdentifier")) "" else row.text("deviceTypeIdentifier")
                    devices.add(AppleSimulator(id, row.text("name"), runtime, type))
                }
            }
            devices.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.name })
        }

        suspend fun running(ssh: SSH): List<AppleSimulator> {
            val bytes = ssh.run("exec xcrun simctl list devices booted -j", limit = 4 * MIB, millis = 10_000)
            return withContext(Dispatchers.Default) { parse(bytes) }
        }
    }
}
