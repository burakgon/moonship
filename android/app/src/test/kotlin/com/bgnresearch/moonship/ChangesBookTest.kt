package com.bgnresearch.moonship

import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.ui.text.TextRange
import com.bgnresearch.moonship.ChangesBook.Step
import com.bgnresearch.moonship.ChangesBook.Writing
import com.bgnresearch.moonship.bridge.PullForm
import com.bgnresearch.moonship.bridge.Reply
import com.bgnresearch.moonship.bridge.Shipping
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the steps of a workspace's changes ask of its computer, one at a time, and what stands on the page before, while and after one is at work. */
class ChangesBookTest {
    private fun done(message: String) = """{"version":1,"message":"$message"}"""
    private fun list(names: Collection<String>) = names.joinToString(",", "[", "]") { "\"$it\"" }
    private fun changes(vararg files: String) = """"files":${files.size},"changes":[${files.joinToString(",")}]"""
    private fun toCommit(unstaged: List<String>, staged: List<String> = emptyList(), hooks: Boolean = false) =
        """{"version":1,"key":"$KEY","branch":"topic","head":"1","paths":${list(staged)},"unstaged":${list(unstaged)},"message":"Update a.rs","hooks":$hooks,"signed":false}"""
    private fun toPush(hooks: Boolean) = """{"version":1,"key":"$KEY","branch":"topic","head":"1","remote":"origin","target":"topic",
        "destination":"origin/topic","setUpstream":false,"hooks":$hooks,"signed":false}"""
    private fun branches(vararg local: String) =
        """{"version":1,"key":"$KEY","current":"topic","changed":0,"local":${list(local.toList())},"remote":[],"held":{}}"""
    private fun asForm(title: String, body: String = "", branch: String = "topic", draft: Boolean = false) =
        """{"version":1,"key":"$KEY","repo":"team/shop","branch":"$branch","head":"1","target":"$branch","base":"main","title":"$title","body":"$body","draft":$draft}"""
    private fun form(title: String, body: String = "", draft: Boolean = false): PullForm =
        runBlocking { checkNotNull(Shipping { Reply.Text(asForm(title, body, draft = draft)) }.pullForm("w").form) }

    private fun says(fields: String) = ship(fields)

    private fun CommitWords.type(words: String) = field.setTextAndPlaceCursorAtEnd(words)
    private fun ChangesBook.taken() = choice.taken.map { it.path }

    @Test fun aMessageMakesWayWhereNoFileIsLeftToCommit() = withChanges {
        tell(says(""""step":"commit",${changes(changed("a.rs"))}"""))
        book.begin(Writing.Commit)
        book.message.type("Draw less")
        assertEquals(Writing.Commit, book.field)
        // The agent committed it meanwhile: the push is next, and the words wait.
        tell(says(""""ahead":1,"step":"push","changes":[]"""))
        assertNull(book.field)
        assertEquals("Draw less", book.message.text)
        // The words for the last commit need no file.
        book.begin(Writing.Amend)
        assertEquals(Writing.Amend, book.field)
    }

    @Test fun aMessageIsKeptOnlyOnceSomeoneWroteInIt() {
        val words = CommitWords()
        words.propose("Update a.rs")
        assertFalse(words.written)
        // A proposal makes way for what is typed; one's own words go on at their end.
        words.choose()
        assertEquals(TextRange(0, 11), words.field.selection)
        words.type("  \n")
        assertFalse(words.written)
        words.type("Draw less")
        assertTrue(words.written)
        words.choose()
        assertEquals(TextRange(9), words.field.selection)
    }

    @Test fun whatAHookSaidIsHandedOverWithTheCommitItRefused() {
        assertTrue(HookRefusal.said("A hook of this repository refused the commit. Read what it said, or hand it to the agent."))
        assertFalse(HookRefusal.said("Git did not confirm a commit."))
        assertEquals("""
            A hook of this repository refused the commit on topic. This is what it said:

            ```
            row.rs: trailing space
            ```

            Fix what it asks for, without turning the hook off, then make the commit again with this message:

            Skip rows

            It is to hold these files:
            - src/row.rs
            - a.rs

        """.trimIndent(), HookRefusal("row.rs: trailing space\n\n", " Skip rows \n", listOf("src/row.rs", "a.rs")).words("topic"))
        assertTrue("amend the last commit again" in HookRefusal("no", "Skip rows", amends = true).words("topic"))
        assertTrue(HookRefusal("no").words("topic").endsWith("without turning the hook off, then commit again.\n"))
        // Of a long one its end goes, where it says what went wrong, and no letter is cut in two.
        val long = HookRefusal("ğ".repeat(20_000) + " failed").words("topic")
        assertTrue("```\n…\nğ" in long && "ğ failed\n```" in long && '\uFFFD' !in long && long.encodeToByteArray().size < 13_000)
        assertTrue("- f40\n- and 2 more\n" in HookRefusal("no", "m", (1..42).map { "f$it" }).words("topic"))
    }

    @Test fun aRefusedCommitKeepsItsWordsAndWhatTheHookSaid() = withChanges(
        "ship" to { told(""""step":"commit",${changes(changed("a.rs"))}""") },
        "commit" to { if (it.size == 2) toCommit(listOf("a.rs"), hooks = true) else "A hook of this repository refused the commit. Read what it said, or hand it to the agent." },
        "refused" to { """{"version":1,"output":"a.rs: trailing space"}""" },
    ) {
        read()
        book.write()
        done()
        assertEquals(Writing.Commit, book.field)
        assertEquals("Update a.rs", book.message.text)
        assertTrue(book.hooks)
        book.message.type("Draw less")
        book.commit()
        // A second press while it is made does nothing.
        book.commit()
        done()
        assertEquals(listOf(listOf("commit", "w", KEY, "Draw less", "--", "a.rs")), asked("commit").filter { it.size > 2 })
        assertTrue(book.refused)
        assertEquals(HookRefusal("a.rs: trailing space", "Draw less", listOf("a.rs")), book.refusal)
        assertEquals(Writing.Commit, book.field)
        assertEquals("Draw less", book.message.text)
        assertNull(book.issue)
    }

    @Test fun whatAnotherStagedMeanwhileIsNotCommittedUnseen() = withChanges(
        "ship" to { told(""""step":"commit",${changes(changed("a.rs", staged = true, unstaged = true), changed("b.rs"))}""") },
        "commit" to { if (it.size == 2) toCommit(listOf("a.rs"), staged = listOf("a.rs", "b.rs")) else done("Committed.") },
    ) {
        read()
        book.begin(Writing.Commit)
        book.message.type("Draw less")
        assertEquals(listOf("a.rs"), book.taken())
        book.commit()
        done()
        assertTrue(asked("commit").all { it.size == 2 })
        assertEquals(Say.of(R.string.changes_staged_moved), book.result)
        assertEquals("Draw less", book.message.text)
        assertEquals(Writing.Commit, book.field)
    }

    @Test fun moreNamesThanOneRequestHoldsAreStagedFirst() {
        val names = (1..600).map { "src/a folder with a long name of its own/file-$it.rs" }
        var staged = false
        withChanges(
            "ship" to { told(""""step":"commit",${changes(*names.map { changed(it, staged = staged) }.toTypedArray())}""") },
            "stage-all" to { staged = true; done("") },
            "commit" to { if (it.size == 2) toCommit(if (staged) emptyList() else names, if (staged) names else emptyList()) else done("Committed.") },
        ) {
            read()
            book.begin(Writing.Commit)
            book.message.type("Draw less")
            book.commit()
            done()
            assertEquals(1, asked("stage-all").size)
            assertEquals(listOf("commit", "w", KEY, "Draw less"), asked("commit").last())
            assertEquals(Say.theirs("Committed."), book.result)
            assertNull(book.field)
            assertEquals("", book.message.text)
        }
    }

    @Test fun oneThatIsTakenOutStaysOutWhileTheOthersGoIn() {
        val staged = sortedSetOf<String>()
        withChanges(
            "ship" to { told(changes(*listOf("a.rs", "b.rs", "c.rs").map { changed(it, staged = it in staged) }.toTypedArray())) },
            "stage" to { staged += it.drop(3); done("") },
            "unstage" to { staged -= it.drop(3).toSet(); done("") },
        ) {
            read()
            assertEquals(listOf("a.rs", "b.rs", "c.rs"), book.taken())
            // Nothing was staged, so the commit took every file: the others go in by name.
            book.press(book.files[1])
            assertEquals(listOf("a.rs", "c.rs"), book.taken())
            until { asked("ship").size == 2 }
            book.settled()
            assertEquals(listOf(listOf("stage", "w", "--", "a.rs", "c.rs")), asked("stage"))
            assertEquals(listOf("a.rs", "c.rs"), book.taken())
            // The last two one after another: none goes back in by itself.
            book.press(book.files[0])
            book.press(book.files[2])
            assertEquals(emptyList<String>(), book.taken())
            until { asked("unstage").size == 2 && asked("ship").size == 3 }
            book.settled()
            assertEquals(emptyList<String>(), book.taken())
        }
    }

    @Test fun anAmendGoesWithWhatIsStagedByThen() {
        val staged = sortedSetOf<String>()
        fun key() = "${staged.size}".repeat(64)
        withChanges(
            "ship" to { told(changes(*listOf("a.rs", "b.rs").map { changed(it, staged = it in staged) }.toTypedArray())) },
            "stage" to { staged += it.drop(3); done("") },
            "amend" to {
                when {
                    it.size == 2 -> """{"version":1,"key":"${key()}","branch":"topic","head":"1","message":"Draw","on":"","paths":${list(staged)},"hooks":false,"signed":false}"""
                    it[2] == key() -> done("Amended.")
                    else -> "The workspace or Git changed since the preview. Review it again."
                }
            },
        ) {
            read()
            book.writeAmend()
            done()
            assertEquals(Writing.Amend, book.field)
            assertEquals(emptyList<String>(), book.taken())
            assertEquals("Draw", book.amended.text)
            // A file is put in while the words are written.
            book.press(book.files.first())
            book.amended.type("Draw less")
            assertEquals(listOf("a.rs"), book.taken())
            book.amend()
            done()
            assertEquals(listOf("amend", "w", key(), "Draw less"), asked("amend").last())
            assertEquals(Say.theirs("Amended."), book.result)
            assertNull(book.field)
            assertEquals("", book.amended.text)
            // One that was staged there meanwhile is shown before it is taken.
            book.writeAmend()
            done()
            book.amended.type("Draw even less")
            staged += "b.rs"
            book.amend()
            done()
            assertEquals(2, asked("amend").last().size)
            assertEquals(Say.of(R.string.changes_amend_moved), book.result)
            book.settled()
            assertEquals(Writing.Amend, book.field)
            assertEquals("Draw even less", book.amended.text)
            assertEquals(listOf("a.rs", "b.rs"), book.taken())
            book.amend()
            done()
            assertEquals(listOf("amend", "w", key(), "Draw even less"), asked("amend").last())
            assertEquals(Say.theirs("Amended."), book.result)
        }
    }

    @Test fun anAmendClosesWhereAnotherCommitCame() {
        var head = "a"
        withChanges(
            "ship" to { told(""""head":"${head.repeat(40)}",${changes(changed("a.rs", staged = true))}""") },
            "amend" to { """{"version":1,"key":"$KEY","branch":"topic","head":"1","message":"Draw","on":"","paths":["a.rs"],"hooks":false,"signed":false}""" },
        ) {
            read()
            // Seen as the page is read again.
            book.writeAmend()
            done()
            read()
            assertEquals(Writing.Amend, book.field)
            assertNull(book.result)
            head = "b"
            read()
            assertNull(book.field)
            assertEquals(Say.of(R.string.changes_amend_closed), book.result)
            // Not seen before the press, and with the same words as the one before.
            book.writeAmend()
            done()
            assertEquals(Writing.Amend, book.field)
            book.amended.type("Draw less")
            head = "c"
            book.amend()
            done()
            assertTrue(asked("amend").all { it.size == 2 })
            assertNull(book.field)
            assertEquals(Say.of(R.string.changes_amend_closed), book.result)
            assertNull(book.issue)
        }
    }

    @Test fun whatStoppedAPushSaysWhatItIsAbout() {
        val reason = "Check push access, hooks and passwordless Git sign-in in a Terminal on this computer."
        withChanges("ship" to { told() }, "push" to { if (it.size > 2) reason else toPush(hooks = false) }) {
            read()
            book.push()
            done()
            assertEquals(2, asked("push").size)
            assertEquals(listOf(Say.of(R.string.changes_push_stopped), Say.theirs(reason)), book.issue)
        }
    }

    @Test fun anAnswerIsTakenWhileThePageIsStillRead() {
        var holds = false
        withChanges("ship" to { if (holds) null else told(""""ahead":1,"step":"push"""") }, "push" to { if (it.size == 2) toPush(hooks = true) else done("Pushed.") }) {
            read()
            // The next look at the workspace takes its time.
            holds = true
            book.refresh()
            book.push()
            until { book.question != null }
            val question = checkNotNull(book.question)
            book.question = null
            done()
            question.yes()
            until { asked("push").size == 2 }
            assertEquals(listOf("push", "w", KEY), asked("push").last())
            holds = false
            release()
            done()
            assertEquals(Say.theirs("Pushed."), book.result)
        }
    }

    @Test fun filesInConflictAreSettledInTheOrderTheyArePressed() {
        val settled = ArrayList<String>()
        withChanges(
            "ship" to {
                val open = listOf("a.rs", "b.rs", "c.rs") - settled.toSet()
                told(""""step":"${if (open.isEmpty()) "continue" else "resolve"}",${changes(*open.map { changed(it, status = "U") }.toTypedArray())},
                    "paused":{"operation":"merge","onto":"main","branch":"topic","at":0,"of":0,"conflicts":${list(open)},"unresolved":${list(open)},
                    "kinds":${list(open.map { "both-changed" })},"settled":[${settled.joinToString(",") { """{"path":"$it","took":"ours","kind":"both-changed","undo":true}""" }}]}""")
            },
            "resolve" to { if (it.size == 2) """{"version":1,"key":"$KEY"}""" else done("Took ${it[4]} from topic.").also { _ -> settled += it[4] } },
        ) {
            read()
            assertEquals(listOf("a.rs", "b.rs", "c.rs"), book.ship?.paused?.unresolved)
            book.settle("b.rs", "ours")
            book.settle("a.rs", "ours")
            book.settle("a.rs", "theirs")
            assertEquals(listOf("b.rs", "a.rs"), book.settling.map { it.first })
            until { book.step == null && book.settling.isEmpty() }
            assertEquals(listOf(listOf("ours", "b.rs"), listOf("ours", "a.rs")), asked("resolve").filter { it.size > 2 }.map { it.takeLast(2) })
            assertEquals(listOf("c.rs"), book.ship?.paused?.unresolved)
            // Each row says what was taken.
            assertNull(book.result)
        }
    }

    @Test fun whatWasResolvedByHandGoesBackInConflictOnlyAfterAYes() = withChanges(
        "ship" to { told(""""step":"continue",${changes(changed("a.rs", status = "U"))},"paused":{"operation":"merge","onto":"main","branch":"topic","at":0,"of":0,
            "conflicts":["a.rs"],"unresolved":[],"kinds":["both-changed"],"settled":[],"marked":[]}""") },
        "resolve" to { if (it.size == 2) """{"version":1,"key":"$KEY"}""" else done("Put a.rs back in conflict.") },
    ) {
        read()
        book.settle("a.rs", "undo")
        val question = checkNotNull(book.question)
        assertEquals(Say.of(R.string.changes_undo_ask, "a.rs"), question.title)
        assertTrue(question.danger && book.settling.isEmpty() && asked("resolve").isEmpty())
        book.question = null
        question.yes()
        until { book.step == null && book.settling.isEmpty() && asked("resolve").size == 2 }
        assertEquals(listOf("undo", "a.rs"), asked("resolve").last().takeLast(2))
    }

    @Test fun anotherBranchIsAskedOfGitHubAndNotTakenUnderAnAgent() = withChanges(
        "ship" to { told(""""refresh":true""") }, "branches" to { branches("main") }, "switch" to { done("Switched to main.") },
    ) {
        read()
        assertTrue(asked("ship").all { it.size == 2 })
        val there = book.branches()
        working = true
        book.switch(there, "main", new = false, keep = false)
        assertNull(book.step)
        working = false
        book.switch(there, "main", new = false, keep = false)
        until { listOf("ship", "w", "--refresh") in asked("ship") }
        assertEquals(listOf(listOf("switch", "w", KEY, "main", "carry")), asked("switch"))
    }

    /** Its page read that a pull request is merged: Changes asks GitHub at once, and only then. */
    @Test fun whatThePageOfARequestSawIsAskedForAgain() = withChanges(
        "ship" to { told(""""refresh":true,"pr":{"number":7,"title":"Draw less","url":"https://github.com/team/shop/pull/7","state":"open","checks":"passing"}""") },
    ) {
        read()
        assertEquals("open", book.ship?.pr?.state)
        book.saw(7, "open")
        book.saw(8, "merged")
        assertTrue(asked("ship").all { it.size == 2 })
        book.saw(7, "merged")
        until { listOf("ship", "w", "--refresh") in asked("ship") }
    }

    @Test fun aBranchThatWasNotMadeKeepsItsName() = withChanges(
        "ship" to { told() }, "branches" to { branches("main") }, "switch" to { "Git could not make the branch." },
    ) {
        read()
        val there = book.branches()
        book.switch(there, "draw-only-what-changed", new = true, keep = false)
        done()
        assertNotNull(book.issue)
        assertEquals("draw-only-what-changed", book.newBranch)
        answers["switch"] = { done("Made it.") }
        book.issue = null
        book.switch(there, book.newBranch, new = true, keep = true)
        done()
        assertEquals(listOf("switch", "w", KEY, "draw-only-what-changed", "new", "keep"), asked("switch").last())
        assertEquals("", book.newBranch)
    }

    @Test fun aDiscardNamesItsFilesFirstAndIsAskedAnewWhereTheyChanged() {
        val kept = "c".repeat(40)
        var paths = listOf("a.rs", "b.rs")
        var moved = true
        withChanges(
            "ship" to { told(changes(*paths.map { changed(it) }.toTypedArray())) },
            "discard" to {
                when {
                    it.size == 2 -> """{"version":1,"key":"$KEY","paths":${list(paths)}}"""
                    moved -> "The workspace or Git changed since the preview. Review it again."
                    else -> """{"version":1,"kept":"$kept","stash":"stash@{0}: a discard","message":"Discarded 3 files."}"""
                }
            },
            "restore" to { done("Brought 3 files back.") },
        ) {
            read()
            book.take(Onward.Discard)
            until { book.question != null }
            val first = checkNotNull(book.question)
            assertTrue(first.danger)
            assertEquals(listOf(Say.theirs("a.rs"), Say.theirs("b.rs"), Say.some(R.plurals.changes_discard_line, 2)), first.lines)
            assertTrue(asked("discard").all { it.size == 2 })
            // A third file came while it was asked.
            paths = paths + "c.rs"
            book.question = null
            done()
            first.yes()
            until { book.question != null }
            assertEquals(4, checkNotNull(book.question).lines.size)
            assertNull(book.stash)
            moved = false
            val again = checkNotNull(book.question)
            book.question = null
            done()
            again.yes()
            done()
            assertEquals(kept, book.stash)
            // Undo that does not go is there to be pressed again.
            answers["restore"] = { "Git did not bring the changes back. They stay in Git's stash." }
            book.undoDiscard()
            done()
            assertEquals(kept, book.stash)
            assertNotNull(book.issue)
            answers["restore"] = { done("Brought 3 files back.") }
            book.undoDiscard()
            done()
            assertEquals(listOf("restore", "w", kept), asked("restore").last())
            assertNull(book.stash)
            assertEquals(Say.theirs("Brought 3 files back."), book.result)
        }
    }

    @Test fun aPullRequestsWordsGoOnWithTheBranch() {
        val first = PullDraft(form("Draw less", "One commit."))
        assertNull(first.words)
        first.text.setTextAndPlaceCursorAtEnd("Only the rows that changed.")
        // The title nobody touched is proposed anew; the words typed stay.
        val next = PullDraft(form("Draw less, and later", "Two commits.", draft = true), first.words)
        assertEquals("Draw less, and later", next.title.text.toString())
        assertEquals("Only the rows that changed.", next.text.text.toString())
        assertTrue(next.draft)
    }

    @Test fun aPullRequestsWordsStayWithTheirBranch() {
        var form = asForm("Draw less")
        withChanges("ship" to { told() }, "pr" to { form }) {
            suspend fun propose(answer: String): PullDraft {
                form = answer
                book.propose()
                done()
                follow()
                assertTrue(book.proposing)
                return checkNotNull(book.proposal)
            }
            read()
            propose(asForm("Draw less")).title.setTextAndPlaceCursorAtEnd("Draw only what changed")
            follow()
            book.proposing = false
            // Another branch is in front: its form is its own.
            val later = propose(asForm("Later", branch = "later"))
            assertEquals("Later", later.title.text.toString())
            later.text.setTextAndPlaceCursorAtEnd("Not yet.")
            follow()
            assertEquals("Draw only what changed", propose(asForm("Draw less")).title.text.toString())
            assertEquals("Not yet.", propose(asForm("Later", branch = "later")).text.text.toString())
        }
    }

    @Test fun aPullRequestWhoseAnswerIsLostIsLookedForAndItsWordsStay() {
        var number = 0
        withChanges(
            "ship" to { told(if (number == 0) "" else """"pr":{"number":$number,"title":"Draw less","url":"https://example.com/$number","state":"open","checks":"none"}""") },
            "pr" to { if (it.size == 2) asForm("Draw less") else { number = 7; "The connection was lost." } },
        ) {
            read()
            book.propose()
            done()
            val draft = checkNotNull(book.proposal)
            draft.text.setTextAndPlaceCursorAtEnd("Only the rows that changed.")
            follow()
            book.openPull()
            done()
            // It was opened there: that is seen, and it is not sent a second time.
            assertEquals(1, asked("pr").count { it.size > 2 })
            assertEquals(7, book.ship?.pr?.number)
            assertNotNull(book.issue)
            assertSame(draft, book.proposal)
            assertEquals("Only the rows that changed.", book.words.requests["topic"]?.text)
        }
    }

    @Test fun commitsTheRemoteLacksStandApart() {
        fun commits(fields: String): Pair<List<String>, List<String>> {
            var found = emptyList<String>() to emptyList<String>()
            withChanges {
                tell(says(fields))
                found = book.commits.let { rows -> rows.unpushed.map { it.subject } to rows.pushed.map { it.subject } }
            }
            return found
        }
        assertEquals(listOf("three") to listOf("two", "one"), commits(""""ahead":1,${commits(own("three", false), own("two", true), own("one", true))}"""))
        // A computer that does not say which: by how many it lacks.
        val silent = commits(own("three", null), own("two", null), own("one", null))
        assertEquals(listOf("three", "two") to listOf("one"), commits(""""ahead":2,$silent"""))
        // With no remote none waits.
        assertEquals(emptyList<String>() to listOf("three", "two", "one"), commits(""""ahead":3,"remoteless":true,$silent"""))
        // On the base itself only those not pushed are its own.
        assertEquals(listOf("mine") to emptyList<String>(), commits(""""branch":"main","ahead":1,"recent":[${own("mine", false)},${own("theirs", true)}]"""))
        assertEquals(listOf("mine") to emptyList<String>(), commits(""""branch":"main","ahead":1,"recent":[${own("mine", null)},${own("theirs", null)}]"""))
        // With no remote nothing else has them: its newest are told.
        val newest = """"ahead":2,"remoteless":true,"recent":[${own("two", true)},${own("one", true)}]"""
        assertEquals(emptyList<String>() to listOf("two", "one"), commits(""""branch":"main",$newest"""))
    }

    @Test fun olderCommitsFollowOnOnlyWhereTheBranchIsStillTheSame() {
        var head = "a"
        withChanges(
            "ship" to { told(""""head":"${head.repeat(40)}","ahead":1,${commits(own("two", false), own("one", true), more = true)}""") },
            "log" to { """{"version":1,"commits":[${own("zero", true)}],"more":false}""" },
        ) {
            read()
            assertTrue(book.commits.more)
            book.showMore()
            until { !book.readingOlder }
            assertEquals(listOf("log", "w", "2", "30"), asked("log").single().take(4))
            assertEquals(listOf("one", "zero"), book.commits.pushed.map { it.subject })
            assertFalse(book.commits.more)
            // Another tip: what was read past it no longer follows on.
            head = "b"
            read()
            assertEquals(listOf("one"), book.commits.pushed.map { it.subject })
            assertTrue(book.commits.more)
        }
    }

    @Test fun aStepIsNotTakenTwiceAndNothingBeginsWhereTheComputerIsAway() = withChanges("ship" to { told() }, "fetch" to { null }) {
        read()
        ready = false
        book.take(Onward.Fetch)
        assertNull(book.step)
        ready = true
        book.take(Onward.Fetch)
        assertEquals(Step.Fetching, book.step)
        book.take(Onward.Fetch)
        book.push()
        until { asked("fetch").size == 1 }
        answers["fetch"] = { done("Nothing new.") }
        release()
        done()
        assertEquals(1, asked("fetch").size)
        assertEquals(0, asked("push").size)
        assertEquals(Say.theirs("Nothing new."), book.result)
    }
}
