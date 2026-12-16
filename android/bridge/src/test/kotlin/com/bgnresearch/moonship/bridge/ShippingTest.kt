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
}
