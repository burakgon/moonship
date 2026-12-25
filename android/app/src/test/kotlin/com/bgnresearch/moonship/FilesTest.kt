package com.bgnresearch.moonship

import androidx.compose.ui.text.TextRange
import com.bgnresearch.moonship.bridge.DocumentException
import com.bgnresearch.moonship.bridge.DocumentIssue
import com.bgnresearch.moonship.bridge.Endpoint
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.bgnresearch.moonship.bridge.RemoteFile
import com.bgnresearch.moonship.bridge.base64
import java.io.IOException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

/** A computer's files in memory, for drafts to be read and saved on. */
private class Desk(private val scope: CoroutineScope) : SourceDesk {
    override var open = true
    /** What each file holds, by its whole path. */
    private val held = HashMap<String, String>()
    /** Another one with every write, also of the same text. */
    private val writes = HashMap<String, Int>()
    var editable = true
    /** The files are held no more: the project changed under them. */
    var lost = false
    /** What the next write meets instead of being done, and whether it is done all the same. */
    var trouble: Exception? = null
    var arrives = false
    /** What the next read meets. */
    var silence: Exception? = null
    /** Holds writes back until it is opened. */
    var gate: CompletableDeferred<Unit>? = null
    var reads = 0
        private set
    val sent = ArrayList<String>()

    fun text(at: String): String? = held[at]

    fun put(text: String, at: String) {
        held[at] = text
        writes.merge(at, 1, Int::plus)
    }

    fun delete(path: String) { held -= path }

    private fun revision(whole: String) = if (whole in held) "${writes[whole]}" else ""

    private fun file(path: String, whole: String) =
        SourceFile(path, held[whole] ?: throw SourceGone(), revision(whole), SourceFile.Hand.None, editable)

    fun start(path: String, root: String = "/orbit") = ProjectEditor(file(path, "$root/$path"), root, scope)
    fun file(path: String) = file(path, "/orbit/$path")

    override fun holds(file: SourceFile) = file.hand != SourceFile.Hand.Kept && !lost

    override suspend fun read(draft: ProjectEditor): SourceFile {
        reads++
        silence?.let {
            silence = null
            throw it
        }
        return file(draft.path, draft.whole)
    }

    override suspend fun write(text: String, over: SourceFile, of: ProjectEditor): SourceFile {
        gate?.await()
        if (revision(of.whole) != over.revision) throw DocumentException(DocumentIssue.Conflict)
        trouble?.let {
            trouble = null
            if (arrives) put(text, of.whole)
            throw it
        }
        sent += text
        put(text, of.whole)
        return file(of.path, of.whole)
    }

    override suspend fun copy(bytes: ByteArray, name: String, folder: String): String {
        val path = "$folder/$name"
        if (path in held) throw LinkException(Failure.Conflict)
        put(bytes.decodeToString(), path)
        return path
    }
}

/** What lies sealed on this device, in memory. */
private class Records : Sealed {
    val held = LinkedHashMap<String, String?>()
    /** Something else stands where they go. */
    var full = false
    override suspend fun names(start: String) = held.keys.filter { it.startsWith(start) }
    override suspend fun read(name: String) = held[name] ?: throw IOException("It cannot be opened")
    override suspend fun write(name: String, content: String?) {
        if (full) throw IOException("There is no room")
        if (content == null) held -= name else held[name] = content
    }
}

/** Waits until it holds, up to two seconds. */
private suspend fun until(holds: () -> Boolean) { repeat(400) { if (!holds()) delay(5) } }

private var ProjectEditor.typed: String
    get() = text
    set(value) {
        draft.select(TextRange(0, text.length))
        draft.replace(value)
    }

class FilesTest {
    private val pin = "SHA256:" + ByteArray(32) { 4 }.base64().trimEnd('=')
    private fun profile() = Profile("Lab", Endpoint("host.example", "alex", 22, listOf(pin)), installation = ByteArray(16) { 1 }.base64())

    @Test fun aCopyThatWasRefusedKeepsItsName() = runBlocking {
        val desk = Desk(this)
        desk.put("one\n", "/orbit/a.txt")
        desk.put("other\n", "/orbit/b.txt")
        val draft = desk.start("a.txt")
        assertEquals("a-copy.txt", draft.copyName)
        draft.typed = "mine\n"
        draft.saveCopy("b.txt", desk)
        until { !draft.saving }
        assertEquals("b.txt", draft.copyName)
        assertTrue(draft.message == R.string.file_exists && draft.copyHelps && desk.text("/orbit/b.txt") == "other\n")
        draft.saveCopy("c.txt", desk)
        until { !draft.saving }
        assertEquals("mine\n", desk.text("/orbit/c.txt"))
        assertEquals("c.txt", (draft.notice as ProjectEditor.Notice.Copied).name)
        // The draft goes on, and its own file is as it was.
        assertTrue(draft.message == null && draft.changed && desk.text("/orbit/a.txt") == "one\n" && draft.copyName == "a-copy.txt")
    }

    // A draft and its file

    @Test fun aSaveWritesOverWhatWasReadAndKeepsWhatIsTypedMeanwhile() = runBlocking {
        val desk = Desk(this)
        desk.put("one\n", "/orbit/a.txt")
        val draft = desk.start("a.txt")
        assertTrue(!draft.changed && !draft.savable)
        draft.save(desk)
        assertFalse(draft.saving)
        draft.typed = "one\ntwo\n"
        assertTrue(draft.savable)
        val gate = CompletableDeferred<Unit>()
        desk.gate = gate
        draft.save(desk)
        assertTrue(draft.saving)
        draft.typed = "one\ntwo\nthree\n"
        gate.complete(Unit)
        until { !draft.saving }
        assertEquals("one\ntwo\n", desk.text("/orbit/a.txt"))
        assertTrue(draft.changed && draft.file.text == "one\ntwo\n" && draft.text == "one\ntwo\nthree\n")
        assertEquals(ProjectEditor.Notice.SavedButNewer, draft.notice)
        draft.save(desk)
        until { !draft.saving }
        assertTrue(!draft.changed && draft.message == null && draft.notice == ProjectEditor.Notice.Saved)
        assertTrue(desk.text("/orbit/a.txt") == "one\ntwo\nthree\n" && desk.reads == 0)
    }

    @Test fun anotherTextThereIsNeverWrittenOverAndBothStayWithinReach() = runBlocking {
        val desk = Desk(this)
        for (load in listOf(false, true)) {
            desk.put("one\n", "/orbit/a.txt")
            val draft = desk.start("a.txt")
            draft.typed = "mine\n"
            desk.put("theirs\n", "/orbit/a.txt")
            draft.save(desk)
            until { !draft.saving }
            assertTrue(draft.there?.text == "theirs\n" && draft.text == "mine\n")
            assertTrue(desk.text("/orbit/a.txt") == "theirs\n" && !draft.savable)
            // Until it is chosen, Save does nothing. Both can be looked at, and only the draft written in.
            draft.save(desk)
            assertFalse(draft.saving)
            draft.showingThere = true
            assertTrue(draft.current.body == "theirs\n" && !draft.editable && draft.text == "mine\n")
            draft.resolve(load)
            assertTrue(!draft.comparing && !draft.showingThere && draft.current === draft.draft)
            if (load) {
                assertTrue(draft.text == "theirs\n" && !draft.changed && draft.notice == ProjectEditor.Notice.Loaded)
                // Taken back, it is to be chosen between the two again.
                draft.restore()
                assertTrue(draft.text == "mine\n" && draft.changed && !draft.savable)
                assertTrue(draft.there?.text == "theirs\n" && draft.notice == null)
                draft.resolve(load = false)
                assertTrue(draft.text == "mine\n" && draft.savable)
            } else assertTrue(draft.text == "mine\n" && draft.changed)
            assertEquals("theirs\n", desk.text("/orbit/a.txt"))
            draft.save(desk)
            until { !draft.saving }
            assertTrue(desk.text("/orbit/a.txt") == "mine\n" && !draft.changed)
        }
    }

    @Test fun aFileThatWasOnlyTouchedIsSavedWithoutAQuestion() = runBlocking {
        val desk = Desk(this)
        desk.put("one\n", "/orbit/a.txt")
        val draft = desk.start("a.txt")
        draft.typed = "mine\n"
        desk.put("one\n", "/orbit/a.txt")
        draft.save(desk)
        until { !draft.saving }
        assertTrue(desk.text("/orbit/a.txt") == "mine\n" && !draft.changed && !draft.comparing)
        // The way it was read is lost, as when the branch changed: it is read anew.
        draft.typed = "mine again\n"
        desk.lost = true
        draft.save(desk)
        until { !draft.saving }
        assertTrue(desk.text("/orbit/a.txt") == "mine again\n" && !draft.changed)
    }

    @Test fun aSaveWithNoAnswerIsLookedAtBeforeAnythingIsSaid() = runBlocking {
        val desk = Desk(this)
        desk.put("one\n", "/orbit/a.txt")
        val draft = desk.start("a.txt")
        // It arrived, only its answer did not.
        draft.typed = "mine\n"
        desk.trouble = DocumentException(DocumentIssue.Unknown)
        desk.arrives = true
        draft.save(desk)
        until { !draft.saving }
        assertTrue(!draft.changed && draft.message == null && !draft.needsCheck)
        // It did not arrive: that is said, and the draft waits for another Save.
        draft.typed = "mine again\n"
        desk.trouble = DocumentException(DocumentIssue.Unknown)
        desk.arrives = false
        draft.save(desk)
        until { !draft.saving }
        assertTrue(draft.changed && draft.message == R.string.doc_not_saved && !draft.comparing && draft.savable)
        draft.save(desk)
        until { !draft.saving }
        assertTrue(desk.text("/orbit/a.txt") == "mine again\n" && !draft.changed && draft.message == null)
    }

    @Test fun aSaveLostWithTheConnectionIsSettledOnceTheComputerAnswers() = runBlocking {
        val desk = Desk(this)
        desk.put("one\n", "/orbit/a.txt")
        val draft = desk.start("a.txt")
        draft.typed = "mine\n"
        desk.trouble = DocumentException(DocumentIssue.Unknown)
        desk.arrives = true
        desk.silence = DocumentException(DocumentIssue.Offline)
        draft.save(desk)
        until { !draft.saving }
        assertTrue(draft.changed && draft.needsCheck && draft.message == R.string.doc_unknown)
        // More is typed over what may be there: that is this draft's own earlier text, and no conflict.
        draft.typed = "mine and more\n"
        draft.check(desk, quiet = true)
        until { !draft.needsCheck }
        assertTrue(!draft.comparing && draft.changed && !draft.needsCheck && draft.text == "mine and more\n")
        draft.save(desk)
        until { !draft.saving }
        assertEquals("mine and more\n", desk.text("/orbit/a.txt"))
    }

    @Test fun aFileThatIsGoneCanBeWrittenAnewFromItsDraft() = runBlocking {
        val desk = Desk(this)
        desk.put("one\n", "/orbit/a.txt")
        val draft = desk.start("a.txt")
        draft.typed = "mine\n"
        desk.delete("/orbit/a.txt")
        draft.check(desk, quiet = true)
        until { draft.gone }
        assertTrue(draft.gone && draft.text == "mine\n" && !draft.savable)
        draft.resolve(load = false)
        assertTrue(!draft.gone && draft.savable && draft.file.isNew)
        draft.save(desk)
        until { !draft.saving }
        assertTrue(desk.text("/orbit/a.txt") == "mine\n" && !draft.changed && !draft.file.isNew)
    }

    @Test fun aQuietLookShowsWhatIsThereNowOnlyWhereNothingIsWritten() = runBlocking {
        val desk = Desk(this)
        desk.put("one\n", "/orbit/a.txt")
        val draft = desk.start("a.txt")
        desk.put("two\n", "/orbit/a.txt")
        val shown = draft.draft
        draft.check(desk, quiet = true)
        until { draft.text == "two\n" }
        assertTrue(draft.text == "two\n" && !draft.changed && draft.draft !== shown && draft.notice == null)
        draft.typed = "mine\n"
        desk.put("three\n", "/orbit/a.txt")
        draft.check(desk, quiet = true)
        until { draft.comparing }
        assertTrue(draft.text == "mine\n" && draft.there?.text == "three\n")
        // Asked for, it says that it was done; with no computer in reach, why not.
        draft.resolve(load = true)
        draft.check(desk)
        assertTrue(draft.checking)
        until { !draft.checking }
        assertEquals(ProjectEditor.Notice.Checked, draft.notice)
        desk.open = false
        draft.check(desk, quiet = true)
        assertNull(draft.message)
        draft.check(desk)
        assertTrue(draft.message != null && !draft.checking)
    }

    @Test fun aFileThatIsReadOnlyOrCannotBeReplacedOffersACopy() = runBlocking {
        val desk = Desk(this)
        desk.put("one\n", "/orbit/a.txt")
        val draft = desk.start("a.txt")
        draft.typed = "mine\n"
        desk.trouble = DocumentException(DocumentIssue.Protected)
        draft.save(desk)
        until { !draft.saving }
        assertTrue(draft.changed && draft.message == R.string.doc_protected && draft.copyHelps)
        // What was said was of the text before.
        draft.typed = "mine and more\n"
        assertTrue(draft.message == null && !draft.copyHelps)
        desk.editable = false
        val closed = desk.start("a.txt")
        closed.typed = "mine\n"
        assertFalse(closed.savable)
    }

    @Test fun aDraftThatWasDiscardedComesBackAsItWas() = runBlocking {
        val desk = Desk(this)
        desk.put("one\n", "/orbit/a.txt")
        val draft = desk.start("a.txt")
        draft.typed = "mine\n"
        draft.discard()
        assertTrue(draft.text == "one\n" && !draft.changed && draft.notice == ProjectEditor.Notice.Discarded)
        draft.restore()
        assertTrue(draft.text == "mine\n" && draft.savable && draft.notice == null && draft.previous == null)
        // What was written before it can still be taken back step by step.
        draft.draft.undo()
        assertEquals("one\n", draft.text)
        draft.draft.undo(redo = true)
        // Written by another meanwhile, it is not written over unasked.
        draft.discard()
        desk.put("theirs\n", "/orbit/a.txt")
        draft.meet(desk.file("a.txt"))
        assertTrue(draft.text == "theirs\n" && !draft.changed)
        draft.restore()
        assertTrue(draft.text == "mine\n" && draft.there?.text == "theirs\n" && !draft.savable)
    }

    // What stays on this device

    @Test fun aDraftOutlivesThePageTheConnectionAndTheApp() = runBlocking {
        val records = Records()
        val desk = Desk(this)
        desk.put("one\r\ntwo\n", "/orbit/src/a.txt")
        val host = profile()
        val shelf = FileShelf(host.id, FileArchive(records), this)
        shelf.open(host)
        shelf.ready()
        val draft = shelf.one(desk.start("src/a.txt").file, "/orbit")
        assertTrue(shelf.drafts.isEmpty())
        draft.typed = "one\nconfidential-Şubat\n"
        draft.draft.select(TextRange(6))
        assertTrue(shelf.drafts.single() === draft && shelf.draft("/orbit/src/a.txt") === draft)
        // It is kept while the typing goes on, not only once it rests.
        for (turn in 0 until 200) if (records.held.isEmpty()) {
            if (turn % 2 == 0) draft.draft.replace("x")
            delay(20)
        }
        assertEquals(1, records.held.size)
        draft.typed = "one\nconfidential-Şubat\n"
        draft.draft.select(TextRange(6))
        shelf.flush()
        fun kept() = KeptFile.restored(checkNotNull(records.held.values.single()))
        until { kept().text == draft.text }
        assertTrue(kept().text == draft.text && kept().whole == "/orbit/src/a.txt")
        assertTrue(shelf.under("/orbit").size == 1 && shelf.under("/orbit/").size == 1 && shelf.under("/orb").isEmpty())

        // The app was closed, and there is no computer: it opens all the same.
        val again = FileShelf(host.id, FileArchive(records), this)
        again.open(host)
        again.ready()
        val back = checkNotNull(again.draft("/orbit/src/a.txt"))
        assertTrue(back !== draft && back.id == draft.id && back.text == "one\nconfidential-Şubat\n" && back.file.text == "one\r\ntwo\n")
        assertTrue(back.draft.selection.start == 6 && back.changed && back.name == "a.txt" && back.seen == null)
        // It is read again before anything is written over it.
        assertEquals(0, desk.reads)
        back.save(desk)
        until { !back.saving }
        assertTrue(desk.reads == 1 && desk.text("/orbit/src/a.txt") == "one\nconfidential-Şubat\n")
        until { records.held.isEmpty() }
        assertTrue(again.drafts.isEmpty() && records.held.isEmpty())
    }

    @Test fun aDraftKeptBeforeAnotherWroteTheFileMeetsItsTextFirst() = runBlocking {
        val records = Records()
        val desk = Desk(this)
        desk.put("one\n", "/orbit/a.txt")
        val host = profile()
        val shelf = FileShelf(host.id, FileArchive(records), this)
        shelf.open(host)
        val draft = shelf.one(desk.file("a.txt"), "/orbit")
        draft.typed = "mine\n"
        shelf.flush()
        until { records.held.isNotEmpty() }
        desk.put("theirs\n", "/orbit/a.txt")
        val again = FileShelf(host.id, FileArchive(records), this)
        again.open(host)
        again.ready()
        val back = again.drafts.single()
        back.save(desk)
        until { !back.saving }
        assertTrue(back.there?.text == "theirs\n" && back.text == "mine\n")
        assertTrue(desk.text("/orbit/a.txt") == "theirs\n" && desk.sent.isEmpty())
    }

    @Test fun draftsGoWithTheComputerAndWithNothingElse() = runBlocking {
        val records = Records()
        val host = profile()
        val other = profile()
        val archive = FileArchive(records)
        val shelf = FileShelf(host.id, archive, this)
        shelf.open(host)
        val apart = FileShelf(other.id, archive, this)
        apart.open(other)
        val new = shelf.one(SourceFile.new("/home/new.txt"), "")
        shelf.note(new)
        assertTrue(new.changed && new.savable)
        apart.one(SourceFile.new("/home/new.txt"), "").typed = "elsewhere"
        shelf.flush()
        apart.flush()
        until { records.held.size == 2 }
        assertEquals(2, records.held.size)
        // A new file that is discarded is nowhere; what was written comes back.
        new.typed = "mine"
        new.discard()
        assertTrue(shelf.drafts.isEmpty() && new.text == "mine")
        until { records.held.size == 1 }
        assertEquals(1, records.held.size)
        new.restore()
        assertEquals(1, shelf.drafts.size)
        shelf.flush()
        until { records.held.size == 2 }
        assertEquals(2, records.held.size)
        // The computer went, its drafts with it: what comes late writes nothing.
        archive.forget(host.id)
        assertEquals(1, records.held.size)
        new.typed = "late"
        shelf.flush()
        delay(60)
        assertEquals(1, records.held.size)
        assertEquals(listOf("elsewhere"), FileArchive(records).drafts(other.id).map { it.text })
    }

    @Test fun aDraftOfAnotherAccountOrThatCannotBeOpenedHoldsNoneBack() = runBlocking {
        val records = Records()
        val host = profile()
        val shelf = FileShelf(host.id, FileArchive(records), this)
        shelf.open(host)
        for (name in listOf("a", "b")) shelf.one(SourceFile.new("/home/$name"), "").typed = name
        shelf.flush()
        until { records.held.size == 2 }
        records.held["file-${host.id}-broken"] = "not a draft"
        records.held["file-${host.id}-shut"] = null
        suspend fun seen(as_: Profile) = FileShelf(host.id, FileArchive(records), this).also {
            it.open(as_)
            it.ready()
        }.drafts.map { it.text }.toSet()
        assertEquals(setOf("a", "b"), seen(host))
        assertEquals("Another name and address of the same computer", setOf("a", "b"), seen(host.copy(name = "Studio", endpoint = host.endpoint.copy(host = "10.0.0.2"))))
        // The same address, and another person or another computer behind it.
        assertTrue(seen(host.copy(endpoint = host.endpoint.copy(user = "someone"))).isEmpty())
        val stranger = "SHA256:" + ByteArray(32) { 9 }.base64().trimEnd('=')
        assertTrue(seen(host.copy(installation = ByteArray(16) { 9 }.base64(), endpoint = host.endpoint.copy(fingerprints = listOf(stranger)))).isEmpty())
        assertEquals(4, records.held.size)
    }

    @Test fun aDraftThisDeviceCouldNotKeepIsTriedAgain() = runBlocking {
        val records = Records()
        val host = profile()
        val shelf = FileShelf(host.id, FileArchive(records), this)
        shelf.open(host)
        records.full = true
        val first = shelf.one(SourceFile.new("/home/a"), "")
        first.typed = "a"
        shelf.flush()
        until { shelf.unsafe }
        assertTrue(shelf.unsafe && first.text == "a" && shelf.drafts.size == 1)
        records.full = false
        // Another one that is kept does not hide that this one is not.
        shelf.one(SourceFile.new("/home/b"), "").typed = "b"
        until { records.held.size == 1 }
        assertTrue(shelf.unsafe && records.held.size == 1)
        shelf.flush()
        until { records.held.size == 2 && !shelf.unsafe }
        assertTrue(records.held.size == 2 && !shelf.unsafe)
    }

    @Test fun aFileOpenedTwiceIsOneDraft() = runBlocking {
        val desk = Desk(this)
        desk.put("one\n", "/orbit/a.txt")
        val host = profile()
        val shelf = FileShelf(host.id, FileArchive(Records()), this)
        shelf.open(host)
        val first = shelf.one(desk.file("a.txt"), "/orbit")
        // Read again meanwhile, it shows what is there now.
        desk.put("two\n", "/orbit/a.txt")
        val second = shelf.one(desk.file("a.txt"), "/orbit")
        assertTrue(first === second && first.text == "two\n")
        // Another name for a person's eye, and another file on the computer.
        desk.put("x", "/orbit/e\u0301.txt")
        desk.put("y", "/orbit/\u00e9.txt")
        val apart = listOf(shelf.one(desk.file("e\u0301.txt"), "/orbit"), shelf.one(desk.file("\u00e9.txt"), "/orbit"))
        assertTrue(apart[0] !== apart[1] && apart[0].text == "x" && apart[1].text == "y")
        first.typed = "mine\n"
        desk.put("theirs\n", "/orbit/a.txt")
        assertEquals("theirs\n", shelf.one(desk.file("a.txt"), "/orbit").there?.text)
        assertEquals("mine\n", first.text)
        // Read by its whole path it is that file, too, and goes by the name it was opened by.
        first.resolve(load = true)
        val whole = SourceFile("/orbit/a.txt", "three\n", "9", SourceFile.Hand.None)
        assertSame(first, shelf.one(whole, ""))
        assertTrue(first.text == "three\n" && first.path == "a.txt" && first.whole == "/orbit/a.txt")
        assertSame(first, shelf.draft("/orbit/a.txt"))
    }

    // A folder

    @Test fun aFolderTellsOfTheDraftsNoRowOfItShows() = runBlocking {
        fun draft(path: String) = ProjectEditor(SourceFile.new(path), "", this)
        fun row(path: String) = RemoteFile(path, 1, null, 0x81a4, null, null)
        val new = draft("/a/new.txt")
        val there = draft("/a/there.txt")
        val hidden = draft("/a/.env")
        val drafts = listOf(new, there, hidden, draft("/a/b/deep.txt"), draft("/other.txt"))
        assertEquals(listOf(new, hidden), unlisted(drafts, "/a", listOf(row("/a/there.txt"))))
        assertEquals(listOf(new), unlisted(drafts, "/a", listOf(row("/a/there.txt"), row("/a/.env"))))
        assertEquals(listOf(new, there, hidden), unlisted(drafts, "/a", emptyList()))
    }
}
