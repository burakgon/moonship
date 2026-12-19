package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class ShippingTest {
    private val key = "ab".repeat(32)
    private val answer = """
        {"version":1,"workspace":"w1","git":true,"branch":"ms/flaky","head":"0123456789","base":"main","files":2,
         "added":5,"removed":1,"linesComplete":true,"ahead":1,"published":false,"remote":"origin","target":"main",
         "repo":"team/orbit","refresh":true,"checked":false,"server":true,"pr":null,"next":"commit","reason":""}
    """.trimIndent()

    private fun client(reply: String, seen: MutableList<Request>? = null) = Shipping { request ->
        seen?.add(request)
        Reply.Text(reply)
    }

    @Test fun anAnswerWithoutFilesAndCommitsIsAnOlderComputersAndStillReads() = runBlocking {
        val status = client(answer).status("w1")!!
        assertEquals("commit", status.next)
        assertNull(status.changes)
        assertNull(status.commits)
        assertEquals(2, status.files)
    }

    @Test fun eachFileOnceWithItsLinesAndTheBranchsOwnCommits() = runBlocking {
        val rich = answer.removeSuffix("}") + """,
            "changes":[{"path":"src/retry.rs","from":"","status":"M","staged":true,"unstaged":true,"added":2,"removed":1},
                       {"path":"big.bin","from":"","status":"A","staged":false,"unstaged":true,"added":null,"removed":null}],
            "commits":{"key":"$key","list":[{"key":"$key","subject":"Wait for the server","time":1765843200}],
                       "more":false,"added":9,"removed":3}}""".trimIndent()
        val status = client(rich).status("w1")!!
        assertEquals(listOf("src/retry.rs", "big.bin"), status.changes!!.map { it.path })
        assertEquals(2 to 1, status.changes!![0].let { it.added to it.removed })
        assertTrue(status.changes!![0].staged && status.changes!![0].unstaged)
        assertNull(status.changes!![1].added)
        assertEquals("Wait for the server", status.commits!!.list.single().subject)
        assertEquals(1765843200L, status.commits!!.list.single().time)
        assertFalse(status.commits!!.more)
        // A review's history names the same commit in base64.
        assertEquals(java.util.Base64.getEncoder().encodeToString(ByteArray(32) { 0xab.toByte() }),
            status.commits!!.list.single().reviewKey)
    }

    @Test fun aCommitKeyThatIsNotAReviewKeyIsRefused() {
        val bad = answer.removeSuffix("}") + ""","commits":{"key":"$key","list":[{"key":"../x","subject":"s","time":1}],"more":false,"added":0,"removed":0}}"""
        val error = assertThrows(LinkException::class.java) { runBlocking { client(bad).status("w1") } }
        assertEquals(Failure.Invalid, error.failure)
    }

    @Test fun chosenFilesFollowTheMessageAfterTwoDashesAndOnlyWhereTheComputerTakesThem() = runBlocking {
        val preview = """{"version":1,"key":"$key","branch":"ms/flaky","head":"0123456789","paths":["a.rs"],
            "unstaged":["a.rs","notes.txt"],"message":"","hooks":false,"signed":false}"""
        val seen = mutableListOf<Request>()
        val shipping = client(preview, seen)
        val choice = shipping.commitPreview("w1")
        assertTrue(choice.choosable)
        assertEquals(listOf("a.rs", "notes.txt"), choice.paths)
        val older = client(preview.replace(""""unstaged":["a.rs","notes.txt"],"message":"",""", "")).commitPreview("w1")
        assertFalse(older.choosable)
        assertEquals(listOf("a.rs"), older.paths)
        // Every path must be in the preview, and an older computer gets none.
        assertThrows(LinkException::class.java) { runBlocking { shipping.commit(choice, "Fix", listOf("other.rs")) } }
        assertThrows(LinkException::class.java) { runBlocking { shipping.commit(older, "Fix", listOf("a.rs")) } }
        val sent = seen.size
        client("""{"version":1,"message":"Committed on ms/flaky."}""", seen).commit(choice, "Fix", listOf("notes.txt"))
        assertEquals(sent + 1, seen.size)
    }

    @Test fun aBranchGitWaitsInIsReadWithItsConflictsAndSettledFilesAndTheStepsOfItGoWithTheirKey() = runBlocking {
        val paused = answer.removeSuffix("}") + """,
            "behind":2,"baseNew":0,"baseFrom":"origin/main","rewritten":false,"step":"none","why":"2 files are in conflict.",
            "kept":null,"recent":[],
            "paused":{"operation":"merge","onto":"origin/main","branch":"ms/flaky","at":0,"of":0,
              "conflicts":["README.md","src/draw.rs","gone.rs"],"unresolved":["README.md","src/draw.rs"],
              "kinds":["deleted-by-them","both-changed","both-changed"],
              "settled":[{"path":"gone.rs","took":"theirs","kind":"both-changed","undo":true},{"path":"../x\u0000","took":"ours"},
                         {"path":"odd.rs","took":"sideways"}]}}""".trimIndent()
        val status = client(paused).status("w1")!!
        assertEquals("none", status.step)
        assertEquals("2 files are in conflict.", status.why)
        val git = status.paused!!
        assertEquals("merge", git.operation)
        assertEquals(listOf("README.md", "src/draw.rs"), git.unresolved)
        assertEquals("deleted-by-them", git.kind("README.md"))
        assertFalse(conflictHas(git.kind("README.md"), theirs = true))
        // A row that is not whole, or names what this version does not know, is left out and the others stay.
        assertEquals(listOf("gone.rs"), git.settled.map { it.path })
        assertTrue(git.settled("gone.rs")!!.undo)
        assertEquals("main", status.baseName.ifEmpty { "main" })
        // As a lab Core of 0.29 answers: a merge stopped at a file both sides added, and a branch that was rewritten.
        val torn = client("""{"version":1,"workspace":"w1","git":true,"branch":"ms/resolve-the-conflicts","head":"362007da48","base":"main","files":1,"added":4,"removed":0,"linesComplete":true,"ahead":0,"published":false,"remote":"","target":"","repo":"","refresh":false,"checked":false,"pr":null,"next":"none","reason":"Finish the current Git operation in Terminal first.","changes":[{"path":"draw.rs","from":"","status":"U","staged":false,"unstaged":true,"added":4,"removed":0}],"commits":{"key":"63437ba11320c57fee54ffa1909f1371b4b0056f65c04538dcc05e40f6733356","list":[{"key":"57df4cc3cdfe8e8ed42a2860cef3383a96e28ea529028609d8cff35126c220b7","subject":"Give the moons a README","time":1797655720}],"more":false,"added":6,"removed":0},"behind":0,"baseNew":0,"baseFrom":"","rewritten":false,"paused":{"operation":"merge","onto":"origin/moons","branch":"ms/resolve-the-conflicts","at":0,"of":0,"conflicts":["draw.rs"],"unresolved":["draw.rs"],"kinds":["both-added"],"settled":[]},"step":"none","why":"1 file is in conflict.","kept":null,"recent":[]}""").status("w1")!!
        assertEquals(listOf("draw.rs"), torn.paused!!.unresolved)
        assertEquals("both-added", torn.paused!!.kind("draw.rs"))
        val rewritten = client("""{"version":1,"workspace":"w1","git":true,"branch":"ms/pull-the-moons","head":"2565ec5b15","base":"main","files":0,"added":0,"removed":0,"linesComplete":true,"ahead":1,"published":true,"remote":"origin","target":"ms/pull-the-moons","repo":"","refresh":false,"checked":false,"pr":null,"next":"none","reason":"Bring this branch up to date with its remote in Terminal.","changes":[],"commits":{"key":"3a26023afcdc74e4f3d2675227919ecc1a21c46028a07d064123ff3ac8281cc0","list":[{"key":"ca1023837cd31ab739fe866552974720b9def7710b47f7e031f5038e4dfffaf8","subject":"Play a chime","time":1797655720},{"key":"9e6e167dabeaa543044cb01f1d4ca2d6c4cd2525702a9dc7e8ec6dca03acd7b7","subject":"Draw the orbits of the moons","time":1797655719}],"more":false,"added":2,"removed":0},"behind":1,"baseNew":0,"baseFrom":"origin/main","rewritten":true,"paused":null,"step":"replace","why":"This branch was rewritten: it takes the place of the 1 commit on origin/ms/pull-the-moons.","kept":null,"recent":[]}""").status("w1")!!
        assertEquals("replace", rewritten.step)
        assertEquals(1, rewritten.behind)
        assertEquals(false, rewritten.remoteless)
        // A repository with no remote: told after `recent`, as Git's round of 0.29 adds it.
        val alone = client("""{"version":1,"workspace":"w1","git":true,"branch":"ms/moons","head":"2565ec5b15","base":"main","files":0,"added":0,"removed":0,"linesComplete":true,"ahead":2,"published":false,"remote":"","target":"","repo":"","refresh":false,"checked":false,"pr":null,"next":"none","reason":"","changes":[],"commits":null,"behind":0,"baseNew":0,"baseFrom":"","rewritten":false,"paused":null,"step":"none","why":"Nothing to commit. This repository has no remote.","kept":null,"recent":[],"remoteless":true}""").status("w1")!!
        assertEquals(true, alone.remoteless)
        assertEquals("Nothing to commit. This repository has no remote.", alone.why)
        // An older computer tells none of it.
        val older = client(answer).status("w1")!!
        assertNull(older.step)
        assertNull(older.paused)
        assertEquals(false, older.remoteless)

        // Settling a file sends the preview's key with the way and the path, once.
        val seen = mutableListOf<Request>()
        var reply = """{"version":1,"key":"$key","operation":"merge","onto":"origin/main","branch":"ms/flaky","kinds":{}}"""
        val shipping = Shipping { request -> seen.add(request); Reply.Text(reply) }
        val preview = shipping.preview("resolve", "w1")
        reply = """{"version":1,"message":"Took origin/main for src/draw.rs."}"""
        assertEquals("Took origin/main for src/draw.rs.", shipping.confirm(preview, "theirs", "src/draw.rs"))
        assertArrayEquals(Request.projects(arrayOf("resolve", "w1", key, "theirs", "src/draw.rs")).frame, seen.last().frame)
        // A discard gives the stash it kept, which brings the files back.
        reply = """{"version":1,"key":"$key","branch":"ms/flaky","paths":["a.rs"]}"""
        val discard = shipping.preview("discard", "w1")
        reply = """{"version":1,"message":"Discarded 1 file.","kept":"${"c".repeat(40)}","stash":"Discarded from Flaky test"}"""
        val kept = shipping.discard(discard, listOf("a.rs"))
        assertArrayEquals(Request.projects(arrayOf("discard", "w1", key, "--", "a.rs")).frame, seen.last().frame)
        assertEquals("c".repeat(40), kept.stash)
        reply = """{"version":1,"message":"Brought back 1 file."}"""
        shipping.restore("w1", kept.stash)
        assertArrayEquals(Request.projects(arrayOf("restore", "w1", "c".repeat(40))).frame, seen.last().frame)
        // A verb this phone does not take, and a stash that is not one, never leave it.
        val sent = seen.size
        assertThrows(LinkException::class.java) { runBlocking { shipping.preview("switch", "w1") } }
        assertThrows(LinkException::class.java) { runBlocking { shipping.restore("w1", "../stash") } }
        assertEquals(sent, seen.size)
    }

    /** 0.31: what the phone asks of Git that changes the repository goes word for word as the window's panel asks it. */
    @Test fun stagingSwitchingAndAmendingGoAsTheirWordsSay() = runBlocking {
        val seen = mutableListOf<Request>()
        val done = client("""{"version":1,"message":"Staged 2 files."}""", seen)
        done.stage("w1", listOf("a b.rs", "ü.rs"), on = true)
        assertArrayEquals(Request.projects(arrayOf("stage", "w1", "--", "a b.rs", "ü.rs")).frame, seen.last().frame)
        done.stage("w1", listOf("a.rs"), on = false)
        assertArrayEquals(Request.projects(arrayOf("unstage", "w1", "--", "a.rs")).frame, seen.last().frame)
        done.stageAll("w1", on = true)
        assertArrayEquals(Request.projects(arrayOf("stage-all", "w1")).frame, seen.last().frame)
        // A path that is not one is refused before anything is sent.
        assertThrows(LinkException::class.java) { runBlocking { done.stage("w1", listOf("a\u0000b"), on = true) } }
        val listed = client("""{"version":1,"key":"$key","current":"ms/flaky","changed":true,"local":["main","ms/flaky"],
            "remote":["origin/main"],"held":{"main":"/work/orbit"}}""").branches("w1")
        assertEquals("ms/flaky", listed.current)
        assertEquals("/work/orbit", listed.held["main"])
        done.switch(listed, "ms/next", new = true, keep = true)
        assertArrayEquals(Request.projects(arrayOf("switch", "w1", key, "ms/next", "new", "keep")).frame, seen.last().frame)
        done.switch(listed, "main", new = false, keep = false)
        assertArrayEquals(Request.projects(arrayOf("switch", "w1", key, "main", "carry")).frame, seen.last().frame)
        val amend = client("""{"version":1,"key":"$key","branch":"ms/flaky","head":"0123456789","message":"Fix the wait","on":"x",
            "paths":["a.rs"],"unstaged":[],"hooks":false,"signed":false}""").amendPreview("w1")
        assertEquals("Fix the wait", amend.message)
        done.amend(amend, "Fix the wait for the server")
        assertArrayEquals(Request.projects(arrayOf("amend", "w1", key, "Fix the wait for the server")).frame, seen.last().frame)
    }
}
