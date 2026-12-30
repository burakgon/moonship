package com.bgnresearch.moonship

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import android.util.Base64
import com.bgnresearch.moonship.bridge.NetworkAnswer
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.PhoneWish
import com.bgnresearch.moonship.bridge.Road
import java.io.File
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray

/** The AES key cannot be exported. Bind each file name to its authentication
 * tag so a copied draft or profile cannot be opened as another record. */
class Vault(context: Context, private val draftKey: java.util.UUID? = null) : Sealed {
    private val folder = context.noBackupFilesDir
    private val alias = context.packageName + (draftKey?.let { ".draft.$it.v1" } ?: ".local.v1")
    private val io = Dispatchers.IO.limitedParallelism(1)
    private val key: SecretKey by lazy {
        val provider = "AndroidKeyStore"
        val keys = KeyStore.getInstance(provider).apply { load(null) }
        keys.getKey(alias, null) as? SecretKey ?: KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, provider)
            .apply {
                init(
                    KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                        .setKeySize(256).setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build(),
                )
            }.generateKey()
    }

    private fun file(name: String): AtomicFile {
        require(name.matches(Regex("[A-Za-z0-9-]{1,96}")))
        return AtomicFile(File(folder, "$name.vault"))
    }

    /** Also one whose writing was cut short, of which only what was there before is left, or only what was to come. */
    override suspend fun names(start: String): List<String> = withContext(io) {
        folder.list().orEmpty().filter { it.startsWith(start) }.mapNotNull { file ->
            file.removeSuffix(".bak").removeSuffix(".new").takeIf { it.endsWith(".vault") }?.removeSuffix(".vault")
        }.distinct()
    }

    override suspend fun read(name: String): String? = withContext(io) {
        val store = file(name)
        val data = try {
            store.openRead().use { input ->
                require(input.channel.size() in 29..(MAX + 29L))
                input.readBytes()
            }
        } catch (_: java.io.FileNotFoundException) {
            return@withContext null
        }
        require(data.first().toInt() == 1)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, data, 1, 12))
        cipher.updateAAD("$alias/$name".encodeToByteArray())
        val plain = cipher.doFinal(data, 13, data.size - 13)
        try { plain.decodeToString(throwOnInvalidSequence = true) } finally { plain.fill(0) }
    }

    override suspend fun write(name: String, content: String?) = withContext(io) {
        val store = file(name)
        if (content == null) {
            store.delete()
            return@withContext
        }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key)
        cipher.updateAAD("$alias/$name".encodeToByteArray())
        require(cipher.iv.size == 12)
        val plain = content.encodeToByteArray()
        val sealed = try { require(plain.size <= MAX); cipher.doFinal(plain) } finally { plain.fill(0) }
        val output = store.startWrite()
        try {
            output.write(1)
            output.write(cipher.iv)
            output.write(sealed)
            store.finishWrite(output)
        } catch (error: Throwable) {
            store.failWrite(output)
            throw error
        }
    }

    internal suspend fun eraseDrafts() = withContext(io) {
        require(draftKey != null)
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        if (store.containsAlias(alias)) store.deleteEntry(alias)
        file("drafts").delete()
    }

    private companion object { const val MAX = 16 * 1024 * 1024 }
}

/** Window-local sessions observe a common set of saved profiles. Serialized
 * writes outlive an activity rotation or a desktop-mode window closing. */
class MoonshipApp : Application() {
    val vault by lazy { Vault(this) }
    val settings by lazy { Preferences(this) }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    internal val drafts by lazy { DraftCenter(this, scope) }
    /** The new work that is written on this phone and has not started, the same for all windows. */
    internal val starts by lazy { StartDrafts(StartPreferences(this), java.io.File(filesDir, "new-work"), scope).also { it.follow() } }
    /** The film or the sound of a chat that was begun last: one plays at a time, of all of them. */
    internal var playing by mutableStateOf<ChatPlayed?>(null)
    /** The sign-ins that a person goes through in this phone's own browser for an agent on a computer. */
    internal val signIns by lazy { SignInLeads(this, scope) }
    /** This phone in the person's Tailscale network, by the app itself. */
    internal val tailnet by lazy { PhoneTailnet(this, scope) }
    /** What the system shows of agents, and who hears them while the app is out of sight. */
    internal val alerts by lazy { AgentAlerts(this) }
    internal val workNotes by lazy { WorkNotes(this) }
    internal val glances by lazy { Glances(this) }
    internal val lookouts by lazy { Lookouts(this, scope) }
    internal val push by lazy { PushAlerts(this, scope) }
    private val fileDrafts by lazy { FileArchive(vault) }
    private val shelves = HashMap<String, FileShelf>()
    /** Who this phone is, as every computer is told. */
    internal val phone by lazy { ThisPhone(vault, DeviceWords.of(this)) }
    /** The conversations that stand on this phone itself. */
    internal val copies by lazy { ChatCopies(File(noBackupFilesDir, "chats"), ::copiesKey) }
    /** What the pages of answers load from the few places they may, for a while. */
    internal val pageNet by lazy { PageNet(File(cacheDir, "page-files")) }

    /** What the copies are sealed with. The phone's keystore seals this, and not them: it takes its time with much, and they are to be there at once. */
    private suspend fun copiesKey(): SecretKey {
        val kept = try { vault.read(COPIES)?.let { Base64.decode(it, Base64.NO_WRAP) }?.takeIf { it.size == 32 } } catch (cancelled: CancellationException) { throw cancelled } catch (_: Exception) { null }
        return SecretKeySpec(kept ?: ByteArray(32).also(SecureRandom()::nextBytes).also { vault.write(COPIES, Base64.encodeToString(it, Base64.NO_WRAP)) }, "AES")
    }

    /** Whether something of the computer [id] may be kept: it is on this phone. */
    internal fun has(id: String) = records.orEmpty().any { it.id == id }
    /** All that is kept, with the computers that are not on this phone any more and may come back. */
    private var records: List<Profile>? = null
    private val shown = MutableStateFlow<List<Profile>?>(null)
    val profiles = shown.asStateFlow()
    val storageError = MutableStateFlow(false)
    private var canSave = false

    override fun onCreate() {
        super.onCreate()
        Road.key = { phone.road() }
        scope.launch(Dispatchers.IO) {
            SharedDocument.prune(this@MoonshipApp)
            Attachment.prune(this@MoonshipApp)
            // Page recordings left with 0.17; their leftover clips go once.
            java.io.File(cacheDir, "recordings").deleteRecursively()
        }
        readProfiles()
        push.begin()
        scope.launch {
            // Once the app stands: this may bring the phone's web view up.
            delay(10_000)
            PageStore.begin(this@MoonshipApp)
        }
    }

    fun readProfiles() {
        scope.launch {
            try {
                val json = vault.read("computers")
                val saved = withContext(Dispatchers.Default) {
                    val array = if (json.isNullOrBlank()) JSONArray() else JSONArray(json)
                    List(array.length()) { Profile.restored(array.getJSONObject(it)) }
                }
                canSave = true
                storageError.value = false
                show(saved)
                saved.here().forEach { shelf(it.id).open(it) }
                settle(saved)
            } catch (_: Exception) {
                // Never overwrite a vault that could not be opened.
                storageError.value = true
            }
        }
    }

    /** What is written on this phone in files of the computer [id], the same for all windows. */
    internal fun shelf(id: String): FileShelf = shelves.getOrPut(id) { FileShelf(id, fileDrafts, scope) }

    /** The app leaves the screen: it may never come back to it. */
    internal fun keepFiles() = shelves.values.forEach(FileShelf::flush)

    /** Keeps what [text] makes of what a [computer] told by its [name], as [ListStore] and [PageProfiles] give it one, for as long as that computer is on this phone. */
    internal fun keep(name: String, computer: String, text: () -> String) {
        scope.launch {
            try {
                val made = withContext(Dispatchers.Default) { text() }
                if (has(computer)) vault.write(name, made)
            } catch (_: Exception) {
                // What was kept before stays.
            }
        }
    }

    /** Keeps [profile] as it is now. What its computers said, how it is reached through others and what they were told of this phone, changes only here, by [heard],
     * [note] and [forget]: a connection that knows an older state of that takes nothing of it back. */
    fun update(profile: Profile, adding: Boolean = false) {
        val existing = records ?: return
        val before = existing.firstOrNull { it.id == profile.id }
        if (!adding && before == null) return
        // Where another computer may answer it says anew where the road finds it.
        val same = before != null && before.endpoint == profile.endpoint && before.installation == profile.installation
        val next = if (adding || before == null) profile else profile.copy(through = before.through, told = before.told, kind = before.kind, rested = before.rested,
            link = if (same) before.link else profile.link)
        val changed = if (before != null) existing.map { if (it.id == next.id) next else it } else existing + next
        if (changed != existing) save(changed)
        shelf(next.id).open(next)
    }

    /** What the computer [by] answered to these [wishes]: what it gives this phone is on it now, and what it gives no more is not. */
    internal fun heard(by: String, answer: NetworkAnswer, wishes: List<PhoneWish>): Changed? {
        val existing = records ?: return null
        val asked = existing.firstOrNull { it.id == by } ?: return null
        // From now on the road leads there, also from another network: the computer has this phone's key. Not where a person signs in anew each time.
        val link = answer.here.link?.takeIf { asked.comesBack } ?: asked.link
        val settled = existing.map { if (it.id == by) asked.copy(told = asked.told.heard(answer, wishes), kind = answer.here.kind, link = link) else it }
            .settled(by, answer, System.currentTimeMillis())
        if (settled.computers != existing) save(settled.computers)
        settled.came.forEach { shelf(it.id).open(it) }
        return settled
    }

    /** The phone is on another network, or in front again after it was [away]: what the road leads to goes on. */
    internal fun moved(away: Boolean) {
        scope.launch { try { Road.changed(away) } catch (_: LinkException) { } }
    }

    /** What this phone and the computer [id] have told each other. */
    internal fun told(id: String): PhoneThere = records?.firstOrNull { it.id == id }?.told ?: PhoneThere()

    internal fun note(id: String, change: (PhoneThere) -> PhoneThere) {
        val existing = records ?: return
        val changed = existing.map { if (it.id == id) it.copy(told = change(it.told)) else it }
        if (changed != existing) save(changed)
    }

    /** As [value] is to be kept, which is connected by itself now: where it was reached through another computer it stays the one it is. */
    fun joined(value: Profile) = records.orEmpty().joined(value)

    /** Nothing of a computer stays on this phone, nor of those that were reached through it alone. [left] is told where what was written in its files could not be
     * deleted. */
    fun forget(id: String, left: () -> Unit = {}) {
        val existing = records ?: return
        val after = existing.without(id)
        for (gone in existing) if (after.none { it.id == gone.id }) erase(gone.id, left)
        save(after)
    }

    /** Says the [last] thing over [link], and ends it: a computer that is on this phone no more is told so. No window has to wait for it. */
    internal fun part(link: Connected, last: suspend () -> Unit) {
        scope.launch {
            try { withTimeoutOrNull(5_000) { last() } } catch (_: Exception) {
                // It goes on showing this phone, as one does that was away.
            } finally { link.close() }
        }
    }

    private fun erase(id: String, left: () -> Unit) {
        drafts.forget(id)
        WorkShelf.of(this).forget(id)
        ChatKeep.forget(ChatPreferences(this), id)
        PageStore.clear(this, id)
        shelves.remove(id)?.empty()
        ListStore.forget(settings.file, id)
        scope.launch {
            try { fileDrafts.forget(id) } catch (_: Exception) { left() }
            for (name in listOf(ListStore.name(id), PageProfiles.name(id))) try { vault.write(name, null) } catch (_: Exception) {
                // Nobody opens it any more: what it is read by went with the computer.
            }
            copies.forget(id)
            push.forget(id)
        }
    }

    /** What waited long enough for a computer that did not come back goes. */
    private fun settle(values: List<Profile>) {
        val now = System.currentTimeMillis()
        val over = values.filter { it.rested != null && now - it.rested > RESTS }
        if (over.isEmpty()) return
        over.forEach { erase(it.id) {} }
        save(values - over.toSet())
    }

    private fun show(values: List<Profile>) {
        records = values
        shown.value = values.here()
    }

    private fun save(values: List<Profile>) {
        if (!canSave) return
        show(values)
        scope.launch {
            try {
                vault.write("computers", JSONArray(values.map(Profile::storage)).toString())
                storageError.value = false
            } catch (_: Exception) {
                storageError.value = true
            }
        }
    }

    private companion object {
        /** By what the vault knows the key of the copies. */
        const val COPIES = "chats"
    }
}
