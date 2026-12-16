package com.bgnresearch.moonship

import android.content.Context
import androidx.core.content.edit
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.terminal.TerminalCursor

/** Only non-secret preferences. All connection and draft data lives in Vault. */
class Preferences(context: Context) {
    internal val file = context.getSharedPreferences("appearance", Context.MODE_PRIVATE)

    var theme by mutableStateOf(file.getString("theme", "system") ?: "system")
        private set
    var fontSize by mutableFloatStateOf(file.getFloat("size", 13f).coerceIn(8f, 30f))
        private set
    var lineSpacing by mutableFloatStateOf(file.getFloat("spacing", 1.18f).coerceIn(1f, 1.8f))
        private set
    var cursor by mutableStateOf(TerminalCursor.entries.getOrNull(file.getInt("cursor", 1)) ?: TerminalCursor.UNDERLINE)
        private set
    var bright by mutableStateOf(file.getBoolean("bright", true))
        private set
    var contrast by mutableStateOf(file.getBoolean("contrast", true))
        private set
    var blink by mutableStateOf(file.getBoolean("blink", false))
        private set
    // Follows the system's "remove animations" as well as an earlier choice here.
    var reduceMotion by mutableStateOf(file.getBoolean("reduceMotion", false) ||
        android.provider.Settings.Global.getFloat(context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f)
        private set
    var haptics by mutableStateOf(file.getBoolean("haptics", true))
        private set
    var keepKeyboard by mutableStateOf(file.getBoolean("keepKeyboard", true))
        private set
    internal var keyLayout by mutableStateOf(KeyLayout.decode(file.getString("keyLayout.v1", null)))
        private set
    var locked by mutableStateOf(file.getBoolean("lock", false))
        private set
    var alerts by mutableStateOf(file.getBoolean("alerts", false))
        private set

    internal var unreadRelease by mutableStateOf(file.getInt("readRelease", 0) < BuildConfig.VERSION_CODE)
        private set

    internal fun markReleaseRead() {
        if (!unreadRelease) return
        file.edit { putInt("readRelease", BuildConfig.VERSION_CODE) }
        unreadRelease = false
    }

    internal fun keys(layout: KeyLayout) {
        keyLayout = layout.safe()
        file.edit { putString("keyLayout.v1", keyLayout.encode()) }
    }

    fun selectTheme(name: String) { theme = name; file.edit { putString("theme", name) } }
    fun size(value: Float) { fontSize = value.coerceIn(8f, 30f); file.edit { putFloat("size", fontSize) } }
    fun spacing(value: Float) {
        lineSpacing = value.coerceIn(1f, 1.8f)
        file.edit { putFloat("spacing", lineSpacing) }
    }
    fun cursor(value: TerminalCursor) { cursor = value; file.edit { putInt("cursor", value.ordinal) } }
    fun toggle(key: String, value: Boolean) {
        when (key) {
            "bright" -> bright = value
            "contrast" -> contrast = value
            "blink" -> blink = value
            "reduceMotion" -> reduceMotion = value
            "haptics" -> haptics = value
            "keepKeyboard" -> keepKeyboard = value
            "lock" -> locked = value
            "alerts" -> alerts = value
            else -> error("Unknown option")
        }
        file.edit { putBoolean(key, value) }
    }
}

fun Throwable.failure(): Failure = (this as? LinkException)?.failure ?: Failure.Invalid

fun Failure.message(): Int = when (this) {
    Failure.Invalid -> R.string.failure_invalid
    Failure.Incompatible -> R.string.failure_incompatible
    Failure.Offline -> R.string.failure_offline
    Failure.Ended -> R.string.failure_ended
    Failure.Timeout -> R.string.failure_timeout
    Failure.Overflow -> R.string.failure_overflow
    Failure.Denied -> R.string.failure_denied
    Failure.Identity -> R.string.failure_identity
    Failure.Expired -> R.string.failure_expired
    Failure.Authentication -> R.string.failure_auth
    Failure.HostKey -> R.string.failure_host_key
    Failure.Keeper -> R.string.failure_keeper
    Failure.Installation -> R.string.failure_installation
    Failure.BadKey -> R.string.failure_key
    Failure.Proxy -> R.string.failure_proxy
    Failure.Channel -> R.string.failure_channel
    Failure.Unsupported -> R.string.failure_unsupported
    Failure.Remote -> R.string.failure_remote
    Failure.Conflict -> R.string.failure_conflict
    Failure.FileChanged -> R.string.failure_changed
    Failure.CannotRead -> R.string.failure_read
    Failure.CannotWrite -> R.string.failure_write
    Failure.NotFound -> R.string.failure_not_found
}
