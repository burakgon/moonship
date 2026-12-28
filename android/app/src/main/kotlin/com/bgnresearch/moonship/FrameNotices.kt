package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import com.bgnresearch.moonship.kit.Notice
import com.bgnresearch.moonship.kit.Notices

/** The sentences that only tell what was done, or where something is. Every other one says that something did not work. */
private val TOLD = setOf(
    R.string.copied, R.string.hand_copied, R.string.commit_done, R.string.folder_created, R.string.file_saved, R.string.project_opened,
    R.string.doc_saved, R.string.doc_saved_newer, R.string.doc_checked, R.string.review_staged_done,
    R.string.review_unstaged_done, R.string.web_download, R.string.action_runs_elsewhere, R.string.chat_file_elsewhere, R.string.fetched_large, R.string.fetched_away, R.string.fetched_none, R.string.fetched_gone, R.string.fetched_no_app,
)

internal fun saysFailure(words: Int) = words !in TOLD

/** Hands what each part of the app has to say in passing to its one line: the app itself, every computer, the list, and a tab that
 * closes. Whoever has something to say sets its own `notice`, as ever, and need not know where it is seen. */
@Composable
internal fun FrameNews(fleet: Fleet) {
    val notices = fleet.notices
    val own = fleet.notice
    val words = own?.let { t(it) }
    LaunchedEffect(own) {
        if (own == null || words == null) return@LaunchedEffect
        if (fleet.notice == own) fleet.notice = null
        notices.say(Notice(words, failed = saysFailure(own)))
    }
    // Behind the lock nothing is told of the computers. It is told once that opens.
    if (fleet.locked) return
    for (host in fleet.saved) key(host) {
        HostNews(fleet, host, notices)
        Closing(host, notices)
        FallingAsleep(host, notices)
        Unsent(host, notices)
    }
    NetworkTold(fleet, notices)
    val note = ListFoot.note
    val told = note?.let { said(it.words) }
    val undo = t(R.string.frame_undo)
    val way = t(R.string.updates_way)
    LaunchedEffect(note) {
        if (note == null || told == null) return@LaunchedEffect
        if (ListFoot.note === note) ListFoot.note = null
        val act = note.undo ?: note.update
        notices.say(Notice(told, if (act == null) null else if (note.undo != null) undo else way, failed = note.failed, tag = "list-foot",
            actionTag = if (note.undo != null) "list-undo" else UPDATE_TAG, ofList = note.ofList, still = note.still, lasts = note.lasts, next = note.next) { act?.invoke() })
    }
}

/** What changed among the computers of this phone because one of them said so, and what could not be changed. */
@Composable
private fun NetworkTold(fleet: Fleet, notices: Notices) {
    val news = fleet.network.news
    val words = when (news) {
        null -> null
        is NetworkNews.Count -> t(here(R.string.net_count, R.string.net_count_tablet), news.computers)
        is NetworkNews.Gone -> t(if (news.names.size == 1) here(R.string.net_gone_one, R.string.net_gone_one_tablet) else here(R.string.net_gone_more, R.string.net_gone_more_tablet),
            inWords(news.names))
        is NetworkNews.Silent -> t(R.string.inbox_no_answer, news.computer)
        is NetworkNews.Failed -> saidSentences(visibleText(news.why))
    }
    LaunchedEffect(news) {
        if (news == null || words == null) return@LaunchedEffect
        if (fleet.network.news === news) fleet.network.news = null
        notices.say(Notice(words, failed = news is NetworkNews.Silent || news is NetworkNews.Failed))
    }
}

/** What a computer has to say. Where there are several, one that is not in front says its name. */
@Composable
private fun HostNews(fleet: Fleet, host: Computer, notices: Notices) {
    val said = host.notice
    val words = said?.let { t(it) }?.let { if (fleet.saved.size < 2 || fleet.selected === host && fleet.tab.holdsWork) it else t(R.string.frame_said_of, host.profile.name, it) }
    LaunchedEffect(said) {
        if (said == null || words == null) return@LaunchedEffect
        if (host.notice == said) host.notice = null
        notices.say(Notice(words, failed = saysFailure(said)))
    }
}
