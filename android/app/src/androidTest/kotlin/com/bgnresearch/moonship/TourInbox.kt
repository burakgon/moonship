package com.bgnresearch.moonship

import org.junit.Test

/** The Inbox in its states. [work] and [away] are run with `scene=yes`, and with `news=yes` beside it where every kind of news is wanted; [empty] with `empty`. */
internal class TourInbox : SceneTour() {
    private fun row(title: String) = "inbox-row-tab-" + terminal(title)

    private fun inbox() {
        tap(HomeTab.Inbox.tag)
        wait("inbox-page")
        ui.waitForIdle()
    }

    @Test fun work() {
        scene()
        waitFor("what the agents told", 30_000) { (host.board.noticeBook.news?.items?.count { it.unread.isNotEmpty() } ?: 0) >= 4 }
        val asks = row("Release 0.24 notes and the screenshots for them")
        val review = row("Review of render.rs")
        part("inbox") {
            inbox()
            shot("inbox", 900)
            tap("inbox-more")
            shot("inbox-menu", 500)
            back()
        }
        part("row") {
            inbox()
            see(review, "inbox-list")
            hold(review)
            shot("inbox-row-menu", 500)
            back()
            drag(review, .3f)
            shot("inbox-swipe", 200)
            lift(review)
            ui.waitForIdle()
            drag(review, -.4f)
            lift(review)
            shot("inbox-swipe-acts", 600)
            back()
        }
        part("beside") {
            if (!exists("wide")) return@part
            inbox()
            see(asks, "inbox-list")
            tap(asks)
            waitFor("its tab beside") { fleet.selected === host && host.selectedSession != null }
            shot("inbox-open", 1_200)
        }
        part("read") {
            inbox()
            tap("inbox-more")
            tap("inbox-read-all")
            waitFor("nothing unread") { host.board.noticeBook.unread == 0 }
            shot("inbox-read", 900)
        }
    }

    /** The one computer goes away with its rows in sight; then a second one is there that never answered. */
    @Test fun away() {
        scene()
        waitFor("what the agents told", 30_000) { host.board.noticeBook.news?.items?.isNotEmpty() == true }
        part("away") {
            inbox()
            main { host.disconnect() }
            waitFor("offline") { !host.interactive }
            shot("inbox-away", 900)
            tap("connect-" + ui.runOnUiThread { host.id })
            waitFor("back", 30_000) { host.interactive }
        }
        val studio = studio()
        part("two") {
            inbox()
            shot("inbox-two", 900)
            tap("inbox-more")
            shot("inbox-two-menu", 500)
            tap("inbox-computer-$studio")
            shot("inbox-two-away", 900)
            tap("inbox-more")
            tap("inbox-computer-all")
        }
    }

    /** A computer that told of nothing yet. */
    @Test fun empty() {
        if (ui.runOnUiThread { fleet.saved.isEmpty() }) loginDirect()
        main { fleet.settings.selectTheme(options.getString("theme") ?: "oled") }
        waitFor("its list", 30_000) { host.projects.read }
        part("empty") {
            inbox()
            shot("inbox-empty", 1_200)
            main { host.disconnect() }
            waitFor("offline") { !host.interactive }
            shot("inbox-empty-away", 900)
            tap("inbox-place-action")
            waitFor("back", 30_000) { host.interactive }
        }
    }
}
