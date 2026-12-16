package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.CommitException
import com.bgnresearch.moonship.bridge.CommitIssue
import com.bgnresearch.moonship.bridge.CommitPreview
import com.bgnresearch.moonship.bridge.ProjectCommits

/** Computers before shipping (0.16 and older) commit what is staged here, as before.
 * The review, terminal, checkout, connection and staged index are one decision.
 * Returning to Changes can retain the text but never the approval. */
internal class CommitPage(val review: ReviewPage) : TaskPanel() {
    private val origin = review.anchor
    private val host = review.host
    private val greeting = host.profile.greeting
    private val repo = requireNotNull(review.repo)
    private val client = origin.project.commits(requireNotNull(greeting))
    val folder = repo.root
    private val current get() = review.anchor === origin && origin.selected && host.profile.greeting == greeting &&
        review.repo === repo && !repo.readOnly && !review.terminal.ended
    var preview by mutableStateOf<CommitPreview?>(null)
        private set
    var approval by mutableStateOf<String?>(null)
        private set
    var sending by mutableStateOf(false)
        private set
    val issue get() = when {
        problem != null -> problem
        !current && !sending -> R.string.commit_changed
        else -> null
    }
    val ready get() = current && !busy && problem == null && preview != null && !sending
    val checkHistory get() = current && problem == R.string.commit_unknown && !busy
    val validMessage get() = ProjectCommits.validMessage(review.commitMessage)

    init {
        run(onError = { problem = it.commitMessage() }) {
            val snapshot = client.preview()
            val staged = buildSet {
                for (file in repo.changes) if (file.staged) {
                    add(file.path)
                    if (file.status == 'R') file.from?.let(::add)
                }
            }
            if (!current || snapshot.branch != repo.branch || snapshot.paths.toSet() != staged)
                throw CommitException(CommitIssue.Changed)
            preview = snapshot
        }
    }

    fun reviewMessage() {
        if (ready && validMessage && approval == null) approval = review.commitMessage.trim()
    }

    fun back(fleet: Fleet) {
        if (sending || fleet.panel !== this) return
        if (approval != null && issue == null) approval = null
        else {
            fleet.back()
            if (fleet.panel === review && issue != null && origin.selected) {
                review.refresh()
            }
        }
    }

    fun confirm(fleet: Fleet) {
        val text = approval ?: return
        val snapshot = preview ?: return
        if (!ready || fleet.panel !== this || fleet.selected !== host || fleet.locked) return
        sending = true
        run(onError = {
            sending = false
            problem = it.commitMessage()
            if (problem != R.string.commit_unknown) approval = null
            else review.commitMessage = ""
        }) {
            client.confirm(snapshot, text)
            review.commitMessage = ""
            host.notice = R.string.commit_done
            if (fleet.panel === this) {
                fleet.back()
                if (fleet.panel === review && current) review.refresh()
            }
        }
    }
}

private fun Exception.commitMessage() = when ((this as? CommitException)?.issue) {
    CommitIssue.Changed -> R.string.commit_changed
    CommitIssue.Unavailable -> R.string.commit_unavailable
    CommitIssue.Message -> R.string.commit_invalid
    CommitIssue.Unknown -> R.string.commit_unknown
    CommitIssue.Busy -> R.string.commit_busy
    CommitIssue.Update -> R.string.commit_update
    CommitIssue.Offline -> R.string.project_offline
    null -> R.string.commit_unknown
}
