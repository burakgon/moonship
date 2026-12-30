package com.bgnresearch.moonship

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.DeviceKind
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.PhoneCard
import com.bgnresearch.moonship.bridge.Road
import com.bgnresearch.moonship.bridge.SSH
import com.bgnresearch.moonship.bridge.isDeviceId
import java.security.SecureRandom
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject

/** What this phone is to every computer of the person: made once for this installation of the app, and kept sealed as they are. */
internal data class PhoneRecord(
    /** 32 random hexadecimal digits. They say nothing of the phone. */
    val id: String,
    /** What a person called it, in the app or on a computer. */
    val name: String? = null,
    /** One key for all computers that are signed in to, and one for those that let the phone in themselves: the secret half as the vault has it, and the public one. */
    val key: String,
    val publicKey: String,
    val direct: String,
    val publicDirect: String,
    /** The one for the road, on which every computer knows it (ADR-0087). A phone that was one before there was a road gets it as it is asked for first. */
    val road: String? = null,
    val publicRoad: String? = null,
) {
    fun storage(): String = JSONObject().put("id", id).put("name", name).put("key", key).put("publicKey", publicKey).put("direct", direct)
        .put("publicDirect", publicDirect).put("road", road).put("publicRoad", publicRoad).toString()

    override fun toString() = "PhoneRecord"

    companion object {
        fun restored(json: String): PhoneRecord {
            val item = JSONObject(json)
            return PhoneRecord(item.getString("id"), if (item.isNull("name")) null else item.getString("name"), item.getString("key"), item.getString("publicKey"),
                item.getString("direct"), item.getString("publicDirect"), item.optString("road").ifEmpty { null }, item.optString("publicRoad").ifEmpty { null })
                .also { require(isDeviceId(it.id)) }
        }

        suspend fun made(): PhoneRecord {
            val id = ByteArray(16).also(SecureRandom()::nextBytes).joinToString("") { "%02x".format(java.util.Locale.ROOT, it) }
            val (key, line) = SSH.generateKey()
            val (direct, public) = Direct.generateKey()
            // The line ends in a remark: a computer writes the phone's name there.
            return PhoneRecord(id, null, key.storage(), line.split(' ').take(2).joinToString(" "), direct, public)
        }
    }
}

/** Who this phone is, the same in every window of the app and on every connection. */
internal class ThisPhone(
    private val store: Sealed, private val device: DeviceWords, private val make: suspend () -> PhoneRecord = PhoneRecord::made,
    private val makeRoad: suspend () -> Pair<String, String> = Road::generateKey,
) {
    private var record by mutableStateOf<PhoneRecord?>(null)
    private val lock = Mutex()

    /** The name a person gave it; none where it goes by its own. */
    val given get() = record?.name
    /** What it calls itself where nobody named it. */
    val own get() = device.name
    val name get() = given ?: own
    val kind get() = device.kind

    /** As it is kept, made where there is none yet and kept before anybody hears of it. One that cannot be read now is an error and never "none": with a new one
     * this would be another phone to all its computers. */
    suspend fun known(): PhoneRecord = lock.withLock {
        record ?: whole(store.read(RECORD)?.let(PhoneRecord::restored) ?: make().also { store.write(RECORD, it.storage()) }).also { record = it }
    }

    /** With its key for the road. */
    private suspend fun whole(record: PhoneRecord): PhoneRecord {
        if (record.road != null && record.publicRoad != null) return record
        val (secret, public) = makeRoad()
        return record.copy(road = secret, publicRoad = public).also { store.write(RECORD, it.storage()) }
    }

    /** The secret half of that key. */
    suspend fun road(): String = checkNotNull(known().road)

    /** It is called so from now on; with nothing written, or its own name, it goes by that again. */
    suspend fun call(name: String) {
        val before = known()
        lock.withLock {
            val next = (record ?: before).copy(name = phoneName(name).takeUnless { it.isEmpty() || it == own })
            if (next == record) return@withLock
            store.write(RECORD, next.storage())
            record = next
        }
    }

    /** What a computer is told of it. */
    suspend fun card(): PhoneCard = known().let {
        PhoneCard(it.id, it.name ?: own, device.model, device.kind, device.system, BuildConfig.VERSION_NAME, it.publicKey, it.publicDirect, it.publicRoad)
    }

    private companion object { const val RECORD = "phone" }
}

/** What the device says of itself. */
internal class DeviceWords(val name: String, val model: String, val kind: DeviceKind, val system: String) {
    companion object {
        fun of(context: Context): DeviceWords {
            val wide = context.resources.configuration.smallestScreenWidthDp >= 600
            val kind = when {
                context.packageManager.hasSystemFeature(PackageManager.FEATURE_SENSOR_HINGE_ANGLE) -> DeviceKind.Fold
                wide -> DeviceKind.Tablet
                else -> DeviceKind.Phone
            }
            val model = modelName(Build.MANUFACTURER.orEmpty(), Build.MODEL.orEmpty(), kind)
            val told = try { Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME) } catch (_: SecurityException) { null }
            return DeviceWords(deviceName(told, Build.MODEL.orEmpty()) ?: model, model, kind, "Android " + Build.VERSION.RELEASE)
        }
    }
}

/** The most characters that a computer keeps of a phone's name. */
internal const val LONGEST_NAME = 64

/** A name on one line, as long as a computer keeps it. */
internal fun phoneName(text: String) = com.bgnresearch.moonship.bridge.oneLine(text, LONGEST_NAME)

/** The name that the device was given in its settings. None where that is only the maker's number for it, which nobody knows their phone by. */
internal fun deviceName(told: String?, model: String): String? =
    told?.let(::phoneName)?.takeIf { it.isNotEmpty() && !(it == model.trim() && coded(it)) }

/** What the maker calls the device: "Pixel 10". Where that is a number, "SM-S938B" or "ONEPLUS A6003", only who made it. */
internal fun modelName(maker: String, model: String, kind: DeviceKind): String {
    val name = phoneName(model)
    if (name.isNotEmpty() && !coded(name)) return name
    val from = phoneName(maker).let { if (it.any(Char::isUpperCase)) it else it.replaceFirstChar(Char::uppercaseChar) }
    return listOf(from, if (kind == DeviceKind.Tablet) "tablet" else "phone").filter(String::isNotEmpty).joinToString(" ").replaceFirstChar(Char::uppercaseChar)
}

private fun coded(name: String) = ' ' !in name && name.any(Char::isDigit) && name.none(Char::isLowerCase) ||
    name.split(' ').any { word -> word.count(Char::isDigit) >= 4 && word.any(Char::isLetter) && word.none(Char::isLowerCase) }
