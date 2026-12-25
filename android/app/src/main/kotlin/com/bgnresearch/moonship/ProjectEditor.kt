package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.DocumentException
import com.bgnresearch.moonship.bridge.DocumentIssue
import com.bgnresearch.moonship.bridge.Failure
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** A file open on this device: what was read, and what is being written over it. Nothing written here reaches the computer before Save, and Save writes over
 * exactly the text the draft began from. Its work goes on in [scope] where its page is left meanwhile. */
internal class ProjectEditor private constructor(
    val id: String,
    /** The project's folder; empty for a file named by its whole path. */
    val root: String, file: SourceFile, draft: ProjectBuffer, written: Long, seen: Long?, private val scope: CoroutineScope,
) {
    constructor(file: SourceFile, root: String, scope: CoroutineScope, line: Int = 1) :
        this(UUID.randomUUID().toString(), root, file, ProjectBuffer(file.text, line), System.currentTimeMillis(), System.currentTimeMillis(), scope)

    /** One that was kept on this device. Its file is read again before anything is written over it. */
    constructor(kept: KeptFile, scope: CoroutineScope) : this(
        kept.id, kept.root, kept.base?.let { SourceFile(kept.path, it, kept.revision, SourceFile.Hand.Kept, crlf = kept.crlf) } ?: SourceFile.new(kept.path),
        ProjectBuffer(kept.text).also { it.stand(kept.caret) }, kept.date, null, scope,
    )

    var file by mutableStateOf(file)
        private set
    var draft by mutableStateOf(draft)
        private set

    /** What the computer holds now, where that is another text than the one the draft began from: the person chooses between the two. */
    var there by mutableStateOf<SourceFile?>(null)
        private set
    private var outside: ProjectBuffer? = null

    /** The computer's version is in sight, the draft behind it. */
    var showingThere by mutableStateOf(false)

    /** The computer holds the file no more, and the draft is what is left. */
    var gone by mutableStateOf(false)
        private set
    private var looks = 0

    /** It is read again because someone asked for that. */
    var checking by mutableStateOf(false)
        private set
    var saving by mutableStateOf(false)
        private set

    /** A save was sent and no answer came: the file is read before the next. */
    var needsCheck by mutableStateOf(false)
        private set

    /** Why the last thing asked of the computer did not happen. */
    var message by mutableStateOf<Int?>(null)
        private set

    /** It cannot be written in its place; a copy beside it can. */
    var copyHelps by mutableStateOf(false)
        private set

    /** The name a copy was refused under: it is offered again, to be changed. */
    private var refusedCopy: String? = null

    /** What was just done, until it was told. */
    var notice by mutableStateOf<Notice?>(null)

    /** The draft the computer's version, or none, took the place of, and the text it began from. */
    var previous by mutableStateOf<Previous?>(null)
        private set
    var shelf: FileShelf? = null

    /** When something was last written in it. */
    var written = written
        private set

    /** When the computer last said what it holds. */
    var seen = seen
        private set
    private var submitted: String? = null
    private val turn = Mutex()

    sealed interface Notice {
        /** It is on the computer now: all of it, or all but what was typed since. */
        data object Saved : Notice
        data object SavedButNewer : Notice
        /** It was read again as asked, and nothing is to be chosen. */
        data object Checked : Notice
        /** The computer's version took the draft's place, or the draft was discarded: [restore] takes it back. */
        data object Loaded : Notice
        data object Discarded : Notice
        /** It lies beside its file now, under this [name]. */
        class Copied(val name: String) : Notice
    }

    class Previous(val draft: ProjectBuffer, val file: SourceFile)

    init { draft.onChange = ::typed }

    /** The one it was opened by, in the project or whole, whichever way the file is read since. */
    val path = file.path
    val name = path.substringAfterLast('/')

    /** Its whole path on the computer. */
    val whole = wholePath(root, path)
    val folder get() = whole.substringBeforeLast('/').ifEmpty { "/" }
    val text get() = draft.body
    val changed get() = file.isNew || draft.body != file.text
    val comparing get() = there != null

    /** There is something for Save to write, and nothing to be answered first. */
    val savable get() = changed && !comparing && !gone && file.editable
    val current get() = if (showingThere) outside ?: draft else draft
    val editable get() = file.editable && !showingThere

    fun kept(owner: FileOwner) = KeptFile(id, owner, root, path, if (file.isNew) null else file.text, file.revision, file.crlf, text, draft.selection.start, written)

    /** The person wrote: what was said was of the text before this one. */
    private fun typed() {
        if (!saving) say(null)
        written = System.currentTimeMillis()
        shelf?.note(this)
    }

    fun say(problem: Int?, copyHelps: Boolean = false) {
        message = problem
        this.copyHelps = copyHelps
    }

    /** Puts another text in place of the one shown. */
    private fun show(next: ProjectBuffer) {
        draft.onChange = null
        draft = next
        next.onChange = ::typed
        typed()
    }

    fun save(desk: SourceDesk) {
        if (!savable || saving) return
        say(null)
        notice = null
        saving = true
        val text = text
        scope.launch {
            // A look at the file that is under way is waited for, not lost to.
            turn.withLock {
                try {
                    if (!savable) return@withLock
                    val earlier = submitted
                    submitted = text
                    try {
                        // Never replace text typed after the request left the phone.
                        settle(put(text, earlier, desk))
                        shelf?.wrote()
                        previous = null
                        notice = if (changed) Notice.SavedButNewer else Notice.Saved
                    } catch (cancelled: CancellationException) {
                        throw cancelled
                    } catch (error: Exception) {
                        refused(error, desk)
                    }
                } finally {
                    saving = false
                    shelf?.note(this@ProjectEditor)
                }
            }
        }
    }

    /** Writes over the text the draft began from. A file that was only touched, that this device lost the way to, or that holds what an [earlier] save of this
     * draft sent, is read again and written over; one with another text is not. */
    private suspend fun put(text: String, earlier: String?, desk: SourceDesk): SourceFile {
        var sure = !needsCheck && desk.holds(file)
        repeat(3) {
            if (!sure) try {
                val now = desk.read(this)
                if (now.text == text) return now
                if ((file.isNew || now.text != file.text) && now.text != earlier) throw Differs(now)
                if (!now.editable) throw DocumentException(DocumentIssue.Protected)
                file = now
            } catch (gone: SourceGone) {
                // Still not there: it is written for the first time.
                if (!file.isNew) throw gone
            }
            try {
                return desk.write(text, file, this)
            } catch (error: DocumentException) {
                if (error.issue != DocumentIssue.Conflict && error.issue != DocumentIssue.Changed) throw error
                sure = false
            }
        }
        throw DocumentException(DocumentIssue.Busy)
    }

    private class Differs(val file: SourceFile) : Exception()

    private suspend fun refused(error: Exception, desk: SourceDesk) {
        when {
            error is Differs -> compare(error.file)
            error is SourceGone && !file.isNew -> gone = true
            error is DocumentException && error.issue == DocumentIssue.Unknown -> {
                needsCheck = true
                say(error.issue.message)
                // The computer may still answer: then it says what became of it.
                if (!desk.open) return
                val sent = submitted
                try {
                    val now = desk.read(this)
                    meet(now)
                    if (!comparing && now.text != sent) say(R.string.doc_not_saved)
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: SourceGone) {
                    if (file.isNew) {
                        needsCheck = false
                        say(R.string.doc_not_saved)
                    } else gone = true
                } catch (_: Exception) {}
            }
            else -> say(fileTrouble(error), copyHelps = error is DocumentException && (error.issue == DocumentIssue.Protected || error.issue == DocumentIssue.Access))
        }
    }

    /** Reads the file again. [quiet] where nobody asked for it: as the page opens, the app comes back, or the computer is reached anew. A file with no draft
     * then shows what is there now. */
    fun check(desk: SourceDesk, quiet: Boolean = false) {
        if (saving || quiet && looks > 0) return
        if (!desk.open) {
            if (!quiet) say(DocumentIssue.Offline.message)
            return
        }
        // One that waits to be written for the first time has nothing there to read.
        if (quiet && file.isNew && !needsCheck) return
        looks++
        if (!quiet) {
            checking = true
            say(null)
            notice = null
        }
        scope.launch {
            turn.withLock {
                try {
                    meet(desk.read(this@ProjectEditor))
                    if (!quiet && !comparing) notice = Notice.Checked
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (_: SourceGone) {
                    say(null)
                    if (file.isNew) needsCheck = false else {
                        gone = true
                        compare(null)
                    }
                } catch (error: Exception) {
                    if (!quiet) say(fileTrouble(error))
                } finally {
                    looks--
                    if (!quiet) checking = false
                }
            }
        }
    }

    /** The name a copy is offered under: "notes-copy.md". */
    val copyName get() = refusedCopy ?: (name.substringBeforeLast('.') + "-copy" + name.substring(name.substringBeforeLast('.').length))

    /** Writes the draft beside its file under another [name]; the draft goes on. */
    fun saveCopy(name: String, desk: SourceDesk) {
        if (saving) return
        say(null)
        notice = null
        saving = true
        val text = text
        scope.launch {
            turn.withLock {
                try {
                    val path = desk.copy(file.bytes(text), name, folder)
                    refusedCopy = null
                    say(null)
                    shelf?.wrote()
                    notice = Notice.Copied(path.substringAfterLast('/'))
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (error: Exception) {
                    refusedCopy = name
                    say(fileTrouble(error), copyHelps = true)
                } finally {
                    saving = false
                }
            }
        }
    }

    /** Takes in what the computer holds [now]. */
    fun meet(now: SourceFile) {
        gone = false
        when {
            now.text == text || now.text == file.text && !file.isNew || now.text == submitted -> settle(now)
            !changed -> {
                settle(now)
                show(ProjectBuffer(now.text, draft.span.first))
            }
            else -> compare(now)
        }
    }

    private fun settle(now: SourceFile) {
        file = now
        submitted = null
        gone = false
        needsCheck = false
        say(null)
        compare(null)
        shelf?.note(this)
    }

    private fun compare(now: SourceFile?) {
        if (now != null) {
            gone = false
            needsCheck = false
            say(null)
        }
        seen = System.currentTimeMillis()
        outside = now?.let { ProjectBuffer(it.text, draft.span.first) }
        there = now
        showingThere = false
    }

    /** Keeping a draft acknowledges the new base. Only another explicit Save can write it, and the computer still compares the acknowledged revision. */
    fun resolve(load: Boolean) {
        if (gone) {
            // Kept, it is written there anew by Save.
            if (load) return discard()
            gone = false
            file = SourceFile.new(path)
            shelf?.note(this)
            return
        }
        val now = there ?: return
        val draft = Previous(draft, file)
        settle(now)
        if (load) {
            show(ProjectBuffer(now.text, draft.draft.span.first))
            previous = draft
            notice = Notice.Loaded
        }
    }

    /** Goes back to what the computer holds, as far as it is known here. Of a file that is not there yet, nothing stays. */
    fun discard() {
        if (saving) return
        if (file.isNew) {
            shelf?.drop(this)
            return
        }
        val draft = Previous(draft, file)
        there?.let { file = it }
        compare(null)
        needsCheck = false
        submitted = null
        say(null)
        show(ProjectBuffer(file.text, draft.draft.span.first))
        previous = draft
        notice = Notice.Discarded
    }

    /** Takes back a draft that was discarded, or that the computer's version took the place of. Where that is another text than the one the draft began from, it
     * is to be chosen between the two again. */
    fun restore() {
        if (saving) return
        notice = null
        val earlier = previous
        if (earlier == null) {
            shelf?.note(this)
            return
        }
        previous = null
        val now = file
        file = earlier.file
        show(earlier.draft)
        if (!gone) meet(now)
    }
}

/** Why a file was not read or written. */
internal fun fileTrouble(error: Exception): Int = when (error) {
    is DocumentException -> error.issue.message
    is SourceGone -> R.string.failure_not_found
    else -> when (val failure = error.failure()) {
        Failure.Conflict -> R.string.file_exists
        Failure.Invalid -> R.string.file_invalid_name
        Failure.Overflow -> R.string.doc_large
        Failure.CannotRead -> R.string.doc_unsupported
        else -> failure.message()
    }
}

/** A file to open at a [line], read through a Terminal in [folder]. Its [path] is that in the repository at [root] or, where nobody has told
 * that, in the one [of] is in: a Terminal may have gone on into another repository within it. */
internal class ExactFile(val folder: String, private val root: String?, val path: String, val line: Int?, private val of: String = folder) {
    fun isIn(found: String) = if (root == null) !found.startsWith(of.trimEnd('/') + "/") else found == root
}

internal class FileQuestion(
    val target: Target,
    val editor: ProjectEditor,
    val excerpt: CodeExcerpt,
    val updated: String,
) {
    val original = editor.file
    val text = editor.text
    val range = editor.draft.selection
    val previous = target.session.agent.text
}
