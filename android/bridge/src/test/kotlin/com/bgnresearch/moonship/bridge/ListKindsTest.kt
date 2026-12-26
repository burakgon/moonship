package com.bgnresearch.moonship.bridge

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** 0.31: the phone names the kinds of notification it knows, and so is told the two new ones and their count; a Core of
 * before 0.31 refuses the longer words once, and is asked without them from then on. */
class ListKindsTest {
    private val list = """{"version":1,"unread":3,"revision":7,"notifications":[
        {"number":2,"kind":"renewed","title":"Claude Code · second can work again","body":"Its week renewed.","at":10,"read":false},
        {"number":1,"kind":"resets","title":"A banked reset of Codex ends today at 18:24","body":"3 banked. Use it or it is gone.","at":9,"read":false}]}"""

    @Test fun theListAndReadAllNameTheKindsAndTheBadgeIsTheListsOwnCount() = runBlocking {
        val seen = mutableListOf<Request>()
        val book = ListBook { seen += it; Reply.Text(if (seen.size == 1) list else """{"done":true}""") }
        val notices = book.notices()!!
        assertArrayEquals(Request.list("notifications", "kinds", "done,asks,failed,checks,tasks,limit,renewed,resets").frame, seen[0].frame)
        assertEquals(3, notices.unread)
        assertEquals(listOf("renewed", "resets"), notices.list.map { it.kind })
        assertTrue(book.readAll())
        assertArrayEquals(Request.list("read", "all", "kinds", KINDS).frame, seen[1].frame)
    }

    @Test fun aCoreBeforeTheKindsIsAskedAgainWithoutThemAndNotAgainWith() = runBlocking {
        val seen = mutableListOf<Request>()
        val book = ListBook { request ->
            seen += request
            if (seen.size == 1) Reply.Failed("moonship list rows | done | snooze | notifications | read") else Reply.Text(list)
        }
        assertEquals(2, book.notices()!!.list.size)
        assertArrayEquals(Request.list("notifications").frame, seen[1].frame)
        assertFalse(book.namesKinds)
        book.notices()
        assertArrayEquals(Request.list("notifications").frame, seen[2].frame)
        // Another refusal is the Core's words, as before.
        val other = ListBook { Reply.Failed("It asks you. Answer it, or snooze it.") }
        val refused = runCatching { other.notices() }.exceptionOrNull()
        assertTrue(refused is ListRefusal)
        assertTrue(other.namesKinds)
    }

    /** A Bridge has the Core's refusal as its failure. */
    @Test fun aRefusalOverABridgeIsOneAsWell() = runBlocking {
        val seen = mutableListOf<Request>()
        val book = ListBook { request ->
            seen += request
            if (seen.size == 1) throw LinkException(Failure.Remote, "moonship list rows | done | snooze | notifications | read") else Reply.Text(list)
        }
        assertEquals(2, book.notices()!!.list.size)
        assertArrayEquals(Request.list("notifications").frame, seen[1].frame)
        assertFalse(book.namesKinds)
        val refused = runCatching { ListBook { throw LinkException(Failure.Remote, "It asks you. Answer it, or snooze it.") }.notices() }.exceptionOrNull()
        assertEquals("It asks you. Answer it, or snooze it.", (refused as? ListRefusal)?.words)
        // A link that broke is no refusal.
        val broken = runCatching { ListBook { throw LinkException(Failure.Offline) }.notices() }.exceptionOrNull()
        assertEquals(Failure.Offline, (broken as? LinkException)?.failure)
    }
}
