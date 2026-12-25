package com.bgnresearch.moonship

import android.app.Application
import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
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
    private val fileDrafts by lazy { FileArchive(vault) }
    private val shelves = HashMap<String, FileShelf>()
    private val records = MutableStateFlow<List<Profile>?>(null)
    val profiles = records.asStateFlow()
    val storageError = MutableStateFlow(false)
    private var canSave = false

    override fun onCreate() {
        super.onCreate()
        scope.launch(Dispatchers.IO) {
            SharedDocument.prune(this@MoonshipApp)
            Attachment.prune(this@MoonshipApp)
            // Page recordings left with 0.17; their leftover clips go once.
            java.io.File(cacheDir, "recordings").deleteRecursively()
        }
        readProfiles()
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
                records.value = saved
                saved.forEach { shelf(it.id).open(it) }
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

    fun update(profile: Profile, adding: Boolean = false) {
        val existing = records.value ?: return
        if (!adding && existing.none { it.id == profile.id }) return
        val changed = if (existing.any { it.id == profile.id }) {
            existing.map { if (it.id == profile.id) profile else it }
        } else existing + profile
        if (changed != existing) save(changed)
        shelf(profile.id).open(profile)
    }

    /** Nothing of a computer stays on this phone. [left] is told where what was written in its files could not be deleted. */
    fun forget(id: String, left: () -> Unit = {}) {
        val existing = records.value ?: return
        drafts.forget(id)
        WorkShelf.of(this).forget(id)
        ChatKeep.forget(ChatPreferences(this), id)
        shelves.remove(id)?.empty()
        scope.launch {
            try { fileDrafts.forget(id) } catch (_: Exception) { left() }
        }
        save(existing.filter { it.id != id })
    }

    private fun save(values: List<Profile>) {
        if (!canSave) return
        records.value = values
        scope.launch {
            try {
                vault.write("computers", JSONArray(values.map(Profile::storage)).toString())
                storageError.value = false
            } catch (_: Exception) {
                storageError.value = true
            }
        }
    }
}
