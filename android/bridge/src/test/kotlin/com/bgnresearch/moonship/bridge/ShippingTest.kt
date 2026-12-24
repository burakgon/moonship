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
        // A row that is not whole, or names what this version does not know, is left out and the others stay.
        assertEquals(listOf("gone.rs"), git.settled.map { it.path })
        assertTrue(git.settled("gone.rs")!!.undo)
        // One resolved by hand goes back only where the computer tells which files hold Git's markers.
        assertEquals(false, git.byHand)
        assertEquals(true, client(paused.replace(""""kinds":[""", """"marked":[],"kinds":[""")).status("w1")!!.paused!!.byHand)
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
        // Without names it is all that the preview showed.
        shipping.discard(discard)
        assertArrayEquals(Request.projects(arrayOf("discard", "w1", key)).frame, seen.last().frame)
        // A computer that gives each file a key of its own is told those of the chosen ones, a renamed one by both names.
        val (one, two, three) = listOf("1", "2", "3").map { it.repeat(64) }
        reply = """{"version":1,"key":"$key","branch":"ms/flaky","paths":["a.rs","new.rs","old.rs"],"files":[{"path":"a.rs","from":"","kind":"changed","key":"$one"},{"path":"new.rs","from":"old.rs","kind":"changed","key":"$two"}]}"""
        val each = shipping.preview("discard", "w1")
        reply = """{"version":1,"message":"Discarded 1 file.","kept":"${"c".repeat(40)}","stash":"Discarded from Flaky test"}"""
        shipping.discard(each, listOf("new.rs"))
        assertArrayEquals(Request.projects(arrayOf("discard", "w1", two, "--", "old.rs", "new.rs")).frame, seen.last().frame)
        shipping.discard(each)
        assertArrayEquals(Request.projects(arrayOf("discard", "w1", "$one,$two", "--", "a.rs", "old.rs", "new.rs")).frame, seen.last().frame)
        // One without a key, or a name the preview does not have: by the key of all, as before.
        reply = """{"version":1,"key":"$key","branch":"ms/flaky","paths":["a.rs","b.rs"],"files":[{"path":"a.rs","from":"","kind":"changed","key":"$three"},{"path":"b.rs","from":"","kind":"new"}]}"""
        val half = shipping.preview("discard", "w1")
        reply = """{"version":1,"message":"Discarded 2 files.","kept":"${"c".repeat(40)}","stash":"Discarded from Flaky test"}"""
        shipping.discard(half)
        assertArrayEquals(Request.projects(arrayOf("discard", "w1", key)).frame, seen.last().frame)
        shipping.discard(each, listOf("gone.rs"))
        assertArrayEquals(Request.projects(arrayOf("discard", "w1", key, "--", "gone.rs")).frame, seen.last().frame)
        // Nothing was left to keep, as of a file that was taken out of the index alone.
        reply = """{"version":1,"message":"Discarded 1 file."}"""
        assertEquals(Discarded(null, "", "Discarded 1 file."), shipping.discard(discard))
        reply = """{"version":1,"message":"Brought back 1 file."}"""
        shipping.restore("w1", kept.stash!!)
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
        // One of before says only that some files are changed; a newer one says how many.
        assertEquals(1, listed.changed)
        val counted = client("""{"version":1,"key":"$key","current":"ms/flaky","changed":3,"local":[],"remote":[],"held":{}}""").branches("w1")
        assertEquals(3, counted.changed)
        done.switch(listed, "ms/next", new = true, keep = true)
        assertArrayEquals(Request.projects(arrayOf("switch", "w1", key, "ms/next", "new", "keep")).frame, seen.last().frame)
        done.switch(listed, "main", new = false, keep = false)
        assertArrayEquals(Request.projects(arrayOf("switch", "w1", key, "main", "carry")).frame, seen.last().frame)
        val amend = client("""{"version":1,"key":"$key","branch":"ms/flaky","head":"0123456789","message":"Fix the wait","on":"x",
            "paths":["a.rs"],"unstaged":[],"hooks":false,"signed":false}""").amendPreview("w1")
        assertEquals("Fix the wait", amend.message)
        // Which branch of the remote has that commit already.
        assertEquals("x", amend.on)
        done.amend(amend, "Fix the wait for the server")
        assertArrayEquals(Request.projects(arrayOf("amend", "w1", key, "Fix the wait for the server")).frame, seen.last().frame)
    }

    /** What the computer's own look says, which never asks GitHub. */
    private fun look(files: Int = 0, next: String = "none", step: String = "none", head: String = "0123456789", branch: String = "topic") = runBlocking {
        client("""{"version":1,"workspace":"w1","git":true,"branch":"$branch","head":"$head","base":"main","files":$files,"added":0,"removed":0,
            "linesComplete":true,"ahead":0,"published":true,"remote":"origin","target":"$branch","repo":"team/orbit","refresh":true,"checked":false,
            "pr":null,"next":"$next","reason":"","step":"$step","why":"Nothing to commit. Everything is pushed."}""").status("w1")!!
    }

    /** What GitHub was asked right after it. */
    private fun asked(state: String = "open", pr: Boolean = true) = runBlocking {
        val pull = """{"number":128,"title":"Draw less","url":"https://github.com/team/orbit/pull/128","state":"$state","checks":"failing"}"""
        client("""{"version":1,"workspace":"w1","git":true,"branch":"topic","head":"0123456789","base":"main","files":0,"added":0,"removed":0,
            "linesComplete":true,"ahead":0,"published":true,"remote":"origin","target":"topic","repo":"team/orbit","refresh":true,"checked":true,
            "pr":${if (pr) pull else "null"},"next":"view","reason":"","step":"view","why":""}""").status("w1", refresh = true)!!
    }

    @Test fun whatGitHubSaidStaysWhileTheComputerLooksByItself() {
        val seen = ShipSeen.of(asked(), look())!!
        // A file changes: the pull request stays, and the commit is what comes next.
        val changed = look(files = 1, next = "commit", step = "commit").with(seen)
        assertEquals(128, changed.pr!!.number)
        assertEquals("commit" to "commit", changed.next to changed.step)
        assertEquals(1, changed.files)
        // The same commits keep the step GitHub named.
        val same = look().with(seen)
        assertEquals("view" to "view", same.next to same.step)
        assertEquals("", same.why)
        assertTrue(same.checked)
        // A commit that is new here keeps the pull request, and its own step.
        val ahead = look(next = "push", step = "push", head = "aaaaaaaaaa").with(seen)
        assertEquals(128, ahead.pr!!.number)
        assertEquals("push" to "push", ahead.next to ahead.step)
        // An open pull request comes before an update; a merged one does not.
        val update = look(step = "update", head = "aaaaaaaaaa")
        assertEquals("view", update.with(seen).step)
        assertEquals("update", update.with(ShipSeen.of(asked("merged"), look())).step)
        // Another branch takes nothing of it, and neither does an answer of GitHub's own.
        assertNull(look(branch = "other").with(seen).pr)
        assertNull(asked(pr = false).with(seen).pr)
        // A look that did not reach GitHub says nothing to keep.
        assertNull(ShipSeen.of(look(), look()))
    }

    @Test fun whyGitHubWasNotAskedGoesBeforeWhatTheComputerAloneTells() {
        val words = "GitHub CLI is not signed in on this computer."
        val nothing = look()
        assertEquals("Nothing to commit. Everything is pushed.", nothing.about)
        assertEquals(words, nothing.missing(words).about)
        assertEquals(nothing, nothing.missing(null))
        // With a step to take, what the step is about comes first.
        val update = look(step = "update").copy(why = "main has 1 commit new: update first.")
        assertEquals("main has 1 commit new: update first.", update.missing(words).about)
        assertEquals(words, update.missing(words).reason)
        // The computer's own reason stays, and an answer of GitHub's has none to add.
        val own = nothing.copy(reason = "Check out a branch in Terminal first.")
        assertEquals(own, own.missing(words))
        assertEquals("", look().with(ShipSeen.of(asked(), look())).missing(words).reason)
    }

    @Test fun whatRunsProgramsTheNewestCommitsAndAFolderOutsideGitAreRead() = runBlocking {
        val other = "cd".repeat(32)
        val rich = client(answer.removeSuffix("}") + """,
            "recent":[{"key":"$key","subject":"Skip rows","time":1766000000,"hash":"abc","author":"Test","pushed":false},
                      {"key":"$other","subject":"Start","time":1765000000,"pushed":true},{"key":"../x","subject":"No key"}],
            "programs":{"version":1,"hash":"00","allowed":false,"file":"/x/.git/config",
              "list":[{"key":"pre-commit","value":"sha256 00","file":"","moves":false,"was":null,"hook":true}],"gone":[]}}""").status("w1")!!
        assertEquals(listOf(false, true), rich.recent.map { it.pushed })
        assertEquals(OwnPrograms(allowed = false, hooks = true), rich.programs)
        assertTrue(rich.git)
        assertEquals("main", rich.since)
        val plain = client(answer.replace(""""git":true""", """"git":false""")).status("w1")!!
        assertFalse(plain.git)
        assertNull(plain.programs)
        assertTrue(plain.recent.isEmpty())
        // A setting that names a program is no hook, and a list left empty is none.
        fun programs(list: String) = runBlocking { client(answer.removeSuffix("}") + ""","programs":{"allowed":true,"list":[$list]}}""").status("w1")!!.programs }
        assertEquals(OwnPrograms(allowed = true, hooks = false), programs("""{"key":"filter.lfs.clean"},{"key":"pre-push","hook":true}"""))
        assertNull(programs(""))
        // On the base itself its commits are counted from nothing.
        assertNull(client(answer.replace(""""branch":"ms/flaky"""", """"branch":"main"""")).status("w1")!!.since)
    }

    @Test fun olderCommitsAreReadWithTheKeysThatOpenThemAndAHooksWordsAreAskedFor() = runBlocking {
        val seen = mutableListOf<Request>()
        val (older, more) = client("""{"version":1,"commits":[{"key":"$key","subject":"Start","time":1765000000,"hash":"abc","author":"Test","pushed":true},
            {"subject":"No key"}],"more":true}""", seen).log("w1", 10, 30, "main")
        assertArrayEquals(Request.projects(arrayOf("log", "w1", "10", "30", "main")).frame, seen.last().frame)
        assertEquals(listOf(OwnCommit(key, "Start", 1765000000, true)), older)
        assertTrue(more)
        client("""{"version":1,"commits":[],"more":false}""", seen).log("w1", 0, 30, null)
        assertArrayEquals(Request.projects(arrayOf("log", "w1", "0", "30")).frame, seen.last().frame)
        assertEquals("row.rs: trailing space\n", client("""{"version":1,"output":"row.rs: trailing space\n"}""", seen).refused("w1"))
        assertArrayEquals(Request.projects(arrayOf("refused", "w1")).frame, seen.last().frame)
        assertNull(client("""{"version":1,"output":null}""").refused("w1"))
    }

    @Test fun aCommitIsOpenedByTheKeyItsComputerGaveAndOnlyThroughTheClientThatMadeIt() = runBlocking {
        val asked = mutableListOf<ByteArray>()
        fun client() = Project(12, "/repo") { request ->
            asked += request.frame
            Reply.Project(Writer().apply {
                tag(1)
                string("/repo")
                string("main")
                int(1)
                string("retry.rs")
                string("")
                flag(false)
                int('M'.code)
            }.data())
        }.review
        val key = OwnCommit(key, "Wait for the server", 0).reviewKey
        val review = client()
        val commit = review.commit(key, "Wait for the server")!!
        assertEquals("Wait for the server", commit.name)
        val files = review.list(commit)
        assertEquals(listOf("retry.rs"), files.changes.map { it.path })
        assertTrue(files.readOnly)
        // It asked for that commit: the key's own bytes go with it.
        assertTrue(asked.single().toList().windowed(32).any { it == List(32) { 0xab.toByte() } })
        // Another page has a client of its own; what this one made is not that one's, and what is no key opens nothing.
        val refused = assertThrows(LinkException::class.java) { runBlocking { client().list(commit) } }
        assertEquals(Failure.Conflict, refused.failure)
        assertNull(review.commit("../x", "Not one"))
        assertNull(review.commit("", "Not one"))
    }
}
