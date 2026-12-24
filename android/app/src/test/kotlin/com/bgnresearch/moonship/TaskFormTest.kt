package com.bgnresearch.moonship

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The words a phone's form of a scheduled task sends its computer (0.30): `tasks add` with all of it, as the window's form
 * sends it, and `tasks edit` with what changed alone, after `--edited` and what the form was opened on. */
class TaskFormTest {
    private val form = TaskFields(name = "Nightly review", words = "Review what changed today.", project = "/work/atlas")

    private fun whenOf(fields: TaskFields) = fields.add().let { it[it.indexOf("--when") + 1] }

    @Test fun eachKindOfWhenIsTheLineTheComputerReads() {
        assertEquals("once 2026-12-24 18:30", whenOf(form.copy(kind = "once", date = "2026-12-24", at = "18:30")))
        assertEquals("every 30m", whenOf(form.copy(kind = "every", every = 30, hours = false)))
        assertEquals("every 2h", whenOf(form.copy(kind = "every", every = 2, hours = true)))
        assertEquals("every 2h", whenOf(form.copy(kind = "every", every = 120, hours = false)))
        assertEquals("every 0m", whenOf(form.copy(kind = "every", every = 0, hours = false)))
        assertEquals("daily 07:05", whenOf(form.copy(kind = "daily", at = "07:05")))
        assertEquals("weekdays 09:00", whenOf(form))
        assertEquals("weekly sun,mon,wed 09:00", whenOf(form.copy(kind = "weekly", days = 0b0001011)))
        assertEquals("monthly 31 23:59", whenOf(form.copy(kind = "monthly", day = 31, at = "23:59")))
        assertEquals("cron 0 9 * * 1-5", whenOf(form.copy(kind = "cron", cron = " 0 9 * * 1-5 ")))
    }

    @Test fun aNewWorkspaceEachRunSaysItsProjectBranchProfileModelAndWhatItMayDo() {
        val made = form.copy(branch = " main ", profile = "claude@work", model = "claude-opus-5-5", effort = "high", may = "edits",
            check = "make check", limit = 60, overlap = "queue", catchUp = true)
        assertEquals(listOf("tasks", "add", "Nightly review", "--words", "Review what changed today.", "--when", "weekdays 09:00",
            "--project", "/work/atlas", "--branch", "main", "--profile", "claude@work", "--model", "claude-opus-5-5", "--effort", "high",
            "--may", "edits", "--limit", "60", "--overlap", "queue", "--check", "make check", "--catch-up"), made.add())
    }

    @Test fun inTheFolderItselfNoBranchIsSaidAndTheProfilesOwnModelIsLeftToIt() {
        assertEquals(listOf("tasks", "add", "Nightly review", "--words", "Review what changed today.", "--when", "weekdays 09:00",
            "--project", "/work/atlas", "--profile", "claude", "--may", "ask", "--limit", "30", "--overlap", "skip", "--no-check",
            "--no-catch-up"), form.add())
    }

    @Test fun oneConversationEachRunSaysItAloneAndNothingOfAWorkspace() {
        val talk = form.copy(talk = true, agent = "codex", conversation = "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b", profile = "codex",
            model = "gpt-5.5", may = "full")
        assertEquals(listOf("tasks", "add", "Nightly review", "--words", "Review what changed today.", "--when", "weekdays 09:00",
            "--conversation", "codex", "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b", "--limit", "30", "--overlap", "skip", "--no-check",
            "--no-catch-up"), talk.add())
    }

    @Test fun whatAFormLacksIsToldOneByOne() {
        assertNull(form.lack)
        assertEquals(TaskLack.Name, form.copy(name = " ", words = "").lack)
        assertEquals(TaskLack.Words, form.copy(words = "\n").lack)
        assertEquals(TaskLack.Shorter, form.copy(words = "é".repeat(8193)).lack)
        assertEquals(TaskLack.Project, form.copy(project = "").lack)
        assertEquals(TaskLack.Conversation, form.copy(talk = true).lack)
        assertEquals(TaskLack.Day, form.copy(kind = "weekly", days = 0).lack)
        assertNull(form.copy(kind = "daily", days = 0).lack)
    }

    @Test fun aNameIsSentAsTheComputerKeepsIt() {
        val long = "🙂".repeat(120)
        assertEquals("🙂".repeat(100), form.copy(name = "  $long ").add()[2])
        // What is beyond that is no change.
        val kept = form.copy(name = "🙂".repeat(100))
        assertFalse(kept.copy(name = long).changedSince(kept))
    }

    @Test fun aFormIsKeptWithAllOfIt() {
        val all = TaskFields("n", "w", true, "/p", "b", "codex", "c1", "Talk", "codex@work", "m", "high", "full", "monthly", "2026-12-24", "18:30", 15, false, 3, 31, "* * * * *",
            "make", 0, "stop", true)
        assertEquals(all, TaskFields.restored(JSONObject(all.json().toString())))
        assertEquals(TaskFields(), TaskFields.restored(JSONObject()))
    }

    private val told = JSONObject("""{"id":"t1","name":"Nightly review","words":"Review what changed today.","files":["f1"],
        "filePaths":["/kept/notes.md"],"profile":"claude@work","model":"claude-opus-5-5","effort":"high",
        "place":{"kind":"new","folder":"/work/atlas","branch":"release"},"check":"make check","limit":60,"overlap":"queue",
        "catchUp":true,"may":"edits","shape":{"kind":"every","every":"90m"},"edited":"a1b2c3d4e5f6"}""")
    private val seen = TaskFields.of(told, "2026-12-19")

    @Test fun anEditSendsWhatChangedAloneAfterWhatTheFormSaw() {
        assertFalse(seen.changedSince(seen))
        assertEquals("every 90m", seen.line())
        assertEquals(listOf("tasks", "edit", "t1", "--edited", "a1b2c3d4e5f6", "--name", "Weekly review"),
            seen.copy(name = " Weekly review ").edit("t1", "a1b2c3d4e5f6", seen))
        // A schedule changed alone: the interval's start stays the computer's where nothing of it was changed.
        assertEquals(listOf("tasks", "edit", "t1", "--edited", "x", "--when", "weekly mon,fri 08:00"),
            seen.copy(kind = "weekly", days = 0b0100010, at = "08:00").edit("t1", "x", seen))
        // Another project keeps the branch the task had, as the computer does.
        assertEquals(listOf("tasks", "edit", "t1", "--edited", "x", "--project", "/work/hub"), seen.copy(project = "/work/hub").edit("t1", "x", seen))
        assertEquals(listOf("tasks", "edit", "t1", "--edited", "x", "--branch", ""), seen.copy(branch = "").edit("t1", "x", seen))
        // Another model with no effort: both said, so that the old effort does not stay with it.
        assertEquals(listOf("tasks", "edit", "t1", "--edited", "x", "--model", "", "--effort", ""), seen.copy(model = "", effort = "").edit("t1", "x", seen))
        assertEquals(listOf("tasks", "edit", "t1", "--edited", "x", "--no-check", "--limit", "0", "--overlap", "skip", "--no-catch-up"),
            seen.copy(check = "  ", limit = 0, overlap = "skip", catchUp = false).edit("t1", "x", seen))
    }

    @Test fun anEditIntoAConversationSaysTheConversationAloneAndOneOutOfItSaysTheWorkspaceWhole() {
        val talk = seen.copy(talk = true, agent = "claude", conversation = "c9", title = "Release notes", may = "full", model = "x")
        assertEquals(listOf("tasks", "edit", "t1", "--edited", "x", "--conversation", "claude", "c9"), talk.edit("t1", "x", seen))
        val inTalk = TaskFields.of(JSONObject(told.toString()).put("place", JSONObject("""{"kind":"conversation","agent":"claude","id":"c9","title":"Release notes"}"""))
            .put("profile", "claude").put("model", "").put("effort", "").put("may", "ask"), "2026-12-19")
        assertTrue(inTalk.talk)
        assertEquals(listOf("tasks", "edit", "t1", "--edited", "x", "--project", "/work/atlas", "--branch", "release", "--may", "plan"),
            inTalk.copy(talk = false, project = "/work/atlas", branch = "release", may = "plan").edit("t1", "x", inTalk))
    }

    @Test fun anEditNeverNamesTheTasksFiles() {
        val all = seen.copy(name = "n", words = "w", kind = "cron", cron = "*/10 * * * *", project = "/p", branch = "b", profile = "codex",
            model = "m", effort = "low", may = "plan", check = "true", limit = 10, overlap = "stop", catchUp = false).edit("t1", "x", seen)
        assertFalse(all.any { it == "--file" || it == "--no-files" })
    }

    @Test fun aChangeMadeElsewhereIsTakenUnderWhatThePersonChanged() {
        val mine = seen.copy(name = "Mine", limit = 120)
        val now = seen.copy(words = "Changed in the window.", overlap = "stop")
        val over = mine.over(seen, now)
        assertEquals("Mine", over.name)
        assertEquals(120, over.limit)
        assertEquals("Changed in the window.", over.words)
        assertEquals("stop", over.overlap)
        assertEquals(listOf("tasks", "edit", "t1", "--edited", "y", "--name", "Mine", "--limit", "120"), over.edit("t1", "y", now))
    }

    /** A folder without Git that holds repositories gives each run a branch in every one of them: nobody's only copy is worked on. */
    @Test fun onlyAFolderThatHoldsNoRepositoryIsWorkedInItself() {
        val acme = Examples.list(Examples.repositories("lists", "inside a folder")).workspaces[0]
        val (orbit, notes) = Examples.list(Examples.repositories("lists", "one")).workspaces
        assertEquals(listOf(false, false, true, true),
            listOf(acme, orbit, notes, acme.copy(repositories = emptyList())).map { worksInFolder(it.root, it, null) })
        // One that is there goes on where it worked, though repositories came into its folder since: its computer tells that of it.
        fun task(notInGit: Boolean, kind: String) = JSONObject("""{"id":"t1","notInGit":$notInGit,"place":{"kind":"$kind","folder":"${acme.root}"}}""")
        assertTrue(worksInFolder(acme.root, acme, task(notInGit = true, "new")))
        assertFalse(worksInFolder(acme.root, acme.copy(repositories = emptyList()), task(notInGit = false, "new")))
        // Given another project it does as a new one there, and so does one that spoke in a conversation.
        assertFalse(worksInFolder(orbit.root, orbit, task(notInGit = true, "new")))
        assertFalse(worksInFolder(acme.root, acme, task(notInGit = true, "conversation")))
        // Of a project the list has not, by the same words, as long as it is for that folder.
        val plain = JSONObject("""{"id":"t1","notInGit":true,"place":{"kind":"new","folder":"/home/dev/notes"}}""")
        assertTrue(worksInFolder("/home/dev/notes", null, plain))
        assertFalse(worksInFolder("/home/dev/orbit", null, plain))
        assertFalse(worksInFolder("/home/dev/notes", null, JSONObject(plain.toString()).put("notInGit", false)))
        assertFalse(worksInFolder("/home/dev/notes", null, null))
    }
}
