package com.bgnresearch.moonship

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.webkit.MimeTypeMap
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewModelScope
import com.bgnresearch.moonship.kit.SearchField
import com.bgnresearch.moonship.kit.Type
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** What another app hands to Moonship: words, a link, and files. It goes into the field of a conversation or of new work, and nowhere by itself. */
internal data class SharedIn(val words: String, val files: List<Uri> = emptyList()) {
    val empty get() = words.isBlank() && files.isEmpty()

    companion object {
        /** So many files at most, as a message takes. */
        const val MOST = 20

        /** The words of a page and what it is called, each on a line: the address alone says little. */
        fun words(text: String, subject: String): String {
            val said = HiddenCharacters.removed(text).trim()
            val name = HiddenCharacters.removed(subject).trim()
            return if (name.isEmpty() || said.contains(name)) said else if (said.isEmpty()) name else "$name\n$said"
        }

        fun of(intent: Intent): SharedIn? {
            val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString().orEmpty()
            val streams = if (intent.action == Intent.ACTION_SEND_MULTIPLE) intent.uris() else listOfNotNull(intent.uri())
            val clip = intent.clipData?.let { all -> (0 until all.itemCount).mapNotNull { all.getItemAt(it).uri } }.orEmpty()
            // Another app cannot have Moonship read a file of its own, nor one by a bare path.
            val files = (streams + clip).distinct().filter { it.scheme == "content" && it.authority?.startsWith("com.bgnresearch.moonship") != true }.take(MOST)
            return SharedIn(words(text, intent.getStringExtra(Intent.EXTRA_SUBJECT).orEmpty()), files).takeIf { !it.empty }
        }

        @Suppress("DEPRECATION")
        private fun Intent.uri(): Uri? = if (Build.VERSION.SDK_INT >= 33) getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java) else getParcelableExtra(Intent.EXTRA_STREAM)

        @Suppress("DEPRECATION")
        private fun Intent.uris(): List<Uri> = (if (Build.VERSION.SDK_INT >= 33) getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java) else getParcelableArrayListExtra(Intent.EXTRA_STREAM)).orEmpty()
    }
}

/** Puts it into the field: the words after what stands there, the files beside them. */
internal fun SharedIn.into(writing: TakesFiles, context: Context, write: (String) -> Unit, tell: (Int) -> Unit) {
    if (words.isNotEmpty()) write(words)
    if (files.isNotEmpty()) ChatPickers("shared", writing, context.applicationContext, tell).bring(files)
}

/** "Where Does This Go?" */
internal class ShareInSheet(val fleet: Fleet, val what: SharedIn, /** The conversation it was for could not be reached. */ val missed: Boolean = false) : Overlay {
    override val subject: Any get() = listOf("share-in", what)
    val find = TextFieldState()
    /** The conversations of all computers, the one written in last first. */
    val talks by derivedStateOf {
        fleet.saved.flatMap { host ->
            val wrote = host.board.marks?.wrote?.terminals.orEmpty()
            host.sessions.values.filter { !it.closing && !it.ended }.mapNotNull { session ->
                val chat = host.sidebar.chats[session.id] ?: host.sidebar.talks[session.id] ?: return@mapNotNull null
                IconTalk(IconLead.Talk(host.id, session.id, chat), visibleText(session.tabTitle), wrote[session.id]?.wrote ?: 0) to host.profile.name
            }
        }.sortedByDescending { it.first.wrote }
    }

    fun shown(): List<Pair<IconTalk, String>> = find.text.toString().trim().let { by -> if (by.isEmpty()) talks else talks.filter { it.first.title.contains(by, ignoreCase = true) || it.second.contains(by, ignoreCase = true) } }
}

@Composable
internal fun ShareInScreen(fleet: Fleet, sheet: ShareInSheet) {
    val leave = { if (fleet.panel === sheet) fleet.back() }
    val many = fleet.saved.size > 1
    Sheet(t(R.string.share_in_title), leave) {
        Text(t(if (sheet.missed) R.string.share_in_missed else R.string.share_in_about), color = ink.muted, style = Type.second, modifier = Modifier.padding(horizontal = 6.dp, vertical = 6.dp))
        Text(sheet.what.told(), color = ink.text, style = Type.second, maxLines = 3, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
            modifier = Modifier.padding(horizontal = 6.dp).padding(bottom = 10.dp).testTag("share-in-what"))
        Group {
            Detail(t(R.string.new_work), Modifier.testTag("share-in-new"), icon = G.Plus) {
                leave()
                fleet.sharedToNew(sheet.what)
            }
        }
        if (sheet.talks.isEmpty()) return@Sheet
        Section(t(R.string.share_in_talks))
        if (sheet.talks.size > 6) SearchField(sheet.find, t(R.string.share_in_find), "share-in-find")
        val shown = sheet.shown().take(40)
        if (shown.isEmpty()) Text(t(R.string.share_in_none), color = ink.muted, style = Type.second, modifier = Modifier.padding(6.dp))
        else Group {
            shown.forEachIndexed { at, (talk, computer) ->
                if (at > 0) Rule()
                Detail(talk.title, Modifier.testTag("share-in-${talk.lead.terminal}"), subtitle = visibleText(computer).takeIf { many }, icon = G.MessageSquareText) {
                    leave()
                    fleet.gives(sheet.what, talk.lead)
                }
            }
        }
    }
}

/** What came, in one line: the words, and how many files. */
@Composable
private fun SharedIn.told(): String = listOfNotNull(words.lineSequence().firstOrNull { it.isNotBlank() }?.let(::visibleText),
    files.size.takeIf { it > 0 }?.let { androidx.compose.ui.res.pluralStringResource(R.plurals.share_in_files, it, it) }).joinToString(" · ")

/** It is in the field of new work, with the project that would be there anyhow. */
internal fun Fleet.sharedToNew(what: SharedIn) {
    newWork()
    val draft = newWork?.draft ?: return
    what.into(draft, app, { draft.write(if (draft.words.isBlank()) it else draft.words.trimEnd() + "\n\n" + it) }) { notice = it }
}

/** It is in the field of the conversation [to], once that is there. Where its computer does not come, or the conversation is over, the person is asked again: nothing of it is lost. */
internal fun Fleet.gives(what: SharedIn, to: IconLead.Talk) {
    val host = saved.firstOrNull { it.id == to.computer } ?: return open(ShareInSheet(this, what, missed = true))
    show(host)
    viewModelScope.launch {
        var left = 100
        while (left-- > 0) {
            val session = host.sessions[to.terminal]
            if (session != null && !session.ended) {
                val chat = host.sidebar.chats[to.terminal] ?: host.sidebar.talks[to.terminal]
                if (chat == to.chat) {
                    host.select(to.terminal)
                    if (to.terminal in host.sidebar.talks && !session.talk.chat) host.showTalk(session, asChat = true)
                    val room = host.chat(to.terminal) ?: host.talk(to.terminal) ?: break
                    what.into(room.writing, app, { room.write(if (room.draft.isBlank()) it else room.draft.trimEnd() + "\n\n" + it) }) { notice = it }
                    return@launch
                }
                if (host.interactive) break
            }
            delay(200)
        }
        open(ShareInSheet(this@gives, what, missed = true))
    }
}

/** Whether a file is a picture, by what its app says or how it is called. */
internal fun Context.isPicture(uri: Uri): Boolean = (contentResolver.getType(uri) ?: MimeTypeMap.getSingleton().getMimeTypeFromExtension(uri.lastPathSegment.orEmpty().substringAfterLast('.', "").lowercase()))?.startsWith("image/") == true
