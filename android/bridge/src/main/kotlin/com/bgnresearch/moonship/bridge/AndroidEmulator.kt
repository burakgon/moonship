package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.withContext
import kotlinx.coroutines.ensureActive

/** Running virtual devices only. Each ADB call names an exact transport.
 * Never use a default device, serial alias or a network endpoint. */
class AndroidEmulator private constructor(
    override val id: String, override val name: String, internal val transport: ULong,
) : Simulation {
    override val canRotate = true

    private val inspection: String get() = path + $$"""
        avd() { adb -t $$transport "$@"; }
        [ "$(avd get-serialno)" = $${Shell.quote(id)} ] || exit 1
        [ "$(avd shell getprop ro.kernel.qemu)" = 1 ] || exit 1
        boot=$(avd shell cat /proc/sys/kernel/random/boot_id)
        display=$(avd shell dumpsys display | awk -F= '
          /^[[:space:]]*mCurrentOrientation=[0-3]$/ && !seen {orientation=$2; seen=1}
          /^[[:space:]]*mCurrentLayerStackRect=Rect\(0, 0 - [0-9]+, [0-9]+\)$/ && seen {
             size=$2; sub(/^.* - /, "", size); sub(/\)$/, "", size); sub(/, /, ":", size)
             print orientation ":" size; exit
          }')
        state="$boot:$display"

    """.trimIndent()

    internal fun decode(bytes: ByteArray): SimulationFrame {
        val end = bytes.indexOf(10)
        verify(end in 1..80)
        val state = bytes.copyOfRange(0, end).utf8Strict()
        verify(signature.matches(state))
        val image = bytes.copyOfRange(end + 1, bytes.size)
        verify(image.size >= 24 && PNG.indices.all { image[it] == PNG[it] })
        fun dimension(index: Int): Int {
            var value = 0L
            for (i in index until index + 4) value = value * 256 + (image[i].toInt() and 255)
            verify(value in 1..16_384, Failure.Overflow)
            return value.toInt()
        }
        val width = dimension(16)
        val height = dimension(20)
        verify(width * height <= 32_000_000, Failure.Overflow)
        verify(state.endsWith(":$width:$height"), Failure.Conflict)
        return SimulationFrame(this, image, state = state, width = width, height = height)
    }

    override suspend fun frame(ssh: SSH, display: Int?): SimulationFrame {
        verify(display == null)
        val capture = inspection + $$"""
            printf '%s\n' "$state"
            avd exec-out screencap -p
        """.trimIndent()
        val data = ssh.run(simulatorScript(capture), limit = 16 * MIB, millis = 12_000)
        return withContext(Dispatchers.Default) { decode(data) }
    }

    internal fun input(frame: SimulationFrame, action: SimulatorAction): String {
        verify(frame.device === this && frame.state != null && signature.matches(frame.state), Failure.Conflict)
        val command = action.androidInput(frame.width, frame.height)
        return simulatorScript(inspection + $$"""
            [ "$state" = $${Shell.quote(checkNotNull(frame.state))} ] || exit 1
            avd $$command
        """.trimIndent())
    }

    override suspend fun send(ssh: SSH, frame: SimulationFrame, action: SimulatorAction) {
        currentCoroutineContext().ensureActive()
        ssh.run(input(frame, action), limit = 8192, millis = 8000)
    }

    companion object {
        private val path = $$"""
            set -eu
            export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/Library/Android/sdk/platform-tools:$HOME/Android/Sdk/platform-tools"
            if [ -n "${ANDROID_HOME:-}" ]; then export PATH="$PATH:$ANDROID_HOME/platform-tools"; fi

        """.trimIndent()
        private val signature = Regex("$UUID_PATTERN:[0-3]:[1-9][0-9]{0,4}:[1-9][0-9]{0,4}")
        private val PNG = byteArrayOf(-119, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82)
        private val spaces = Regex("\\s+")

        internal fun parse(bytes: ByteArray): List<AndroidEmulator> {
            val devices = bytes.utf8Strict().lineSequence().mapNotNull { line ->
                val fields = line.trim().split(spaces)
                if (fields.size < 3 || fields[1] != "device") return@mapNotNull null
                val serial = fields.first()
                val port = serial.removePrefix("emulator-").toIntOrNull() ?: return@mapNotNull null
                if (port !in 1024..65535 || serial != "emulator-$port") return@mapNotNull null
                val field = fields.singleOrNull { it.startsWith("transport_id:") } ?: return@mapNotNull null
                val handle = field.removePrefix("transport_id:").toULongOrNull() ?: return@mapNotNull null
                if (handle == 0uL || field != "transport_id:$handle") return@mapNotNull null
                val model = fields.firstOrNull { it.startsWith("model:") }?.removePrefix("model:")
                    ?.takeIf { it.isNotBlank() && Shell.safe(it) }?.take(64)?.replace('_', ' ') ?: "Android"
                AndroidEmulator(serial, model, handle)
            }.toList()
            val serials = devices.groupingBy { it.id }.eachCount()
            val transports = devices.groupingBy { it.transport }.eachCount()
            return devices.filter { serials[it.id] == 1 && transports[it.transport] == 1 }
        }

        /** Explicit opt-in. Merely entering the simulator tool never starts ADB. */
        suspend fun running(ssh: SSH): List<AndroidEmulator> {
            val list = path + $$"""
                command -v adb >/dev/null || exit 127
                devices=$(adb devices -l)
                printf '%s\n' "$devices" | awk '$1 ~ /^emulator-[0-9]+$/ && $2 == "device"'
            """.trimIndent()
            return parse(ssh.run(simulatorScript(list), limit = 65_536, millis = 12_000))
        }
    }
}
