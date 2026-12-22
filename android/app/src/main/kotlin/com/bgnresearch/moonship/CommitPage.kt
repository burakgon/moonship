package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.CommitException
import com.bgnresearch.moonship.bridge.CommitIssue
import com.bgnresearch.moonship.bridge.CommitPreview
import com.bgnresearch.moonship.bridge.ProjectCommits

/** A computer that takes no step of Changes (0.16 and older) commits what is staged there, as before: what is staged, then a look at all of it
 * and the yes. The Terminal, its folder, the connection and the staged index are one decision; going back to Changes keeps the words and never
 * the approval. */
internal class CommitPage(private val from: ChangesPage, private val reading: FolderReading) : TaskPanel() {
    private val origin = reading.anchor
    private val session = reading.session
    val host = session.host
    private val greeting = host.profile.greeting
    private val repo = requireNotNull(reading.repo)
    private val client = origin.project.commits(requireNotNull(greeting))
    val folder = repo.root

    /** The workspace's own: what is written stays when the page is left. */
    val message get() = from.book.message
    private val current get() = reading.anchor === origin && origin.selected && host.profile.greeting == greeting && reading.repo === repo && !repo.readOnly && !session.ended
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
    val validMessage get() = ProjectCommits.validMessage(message.text)

    init {
        run(onError = { problem = it.commitMessage() }) {
            val snapshot = client.preview()
            val staged = buildSet {
                for (file in repo.changes) if (file.staged) {
                    add(file.path)
                    if (file.status == 'R') file.from?.let(::add)
                }
            }
            if (!current || snapshot.branch != repo.branch || snapshot.paths.toSet() != staged) throw CommitException(CommitIssue.Changed)
            preview = snapshot
        }
    }

    fun reviewMessage() {
        if (ready && validMessage && approval == null) approval = message.text.trim()
    }

    fun back(fleet: Fleet) {
        if (sending || fleet.panel !== this) return
        if (approval != null && issue == null) approval = null else fleet.close(this)
    }

    fun confirm(fleet: Fleet) {
        val text = approval ?: return
        val snapshot = preview ?: return
        if (!ready || fleet.panel !== this || fleet.selected !== host || fleet.locked) return
        val words = message
        val written = words.text
        sending = true
        run(onError = {
            sending = false
            problem = it.commitMessage()
            // The words stay either way: whether the commit was made is seen in Changes.
            if (problem != R.string.commit_unknown) approval = null
        }) {
            client.confirm(snapshot, text)
            words.sent(written)
            from.book.say(Say.of(R.string.commit_done))
            fleet.close(this)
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
