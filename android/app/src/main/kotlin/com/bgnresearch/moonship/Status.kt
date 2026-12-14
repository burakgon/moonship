package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import com.bgnresearch.moonship.bridge.Facts

internal val Facts.labelResource: Int?
    get() = when {
        exitStatus != null -> R.string.exited
        status == "blocked" && kind == "permission" -> R.string.needs_approval
        status == "blocked" && kind == "auth" -> R.string.needs_auth
        openAsyncQuestions > 0 -> R.string.needs_input
        status == "blocked" && kind == "question" -> R.string.needs_reply
        status == "blocked" -> R.string.waiting_for_you
        status == "working" -> R.string.working
        status == "done" -> R.string.finished
        status == "idle" -> R.string.idle
        status == "error" -> R.string.error
        else -> null
    }

internal val Facts.icon: G
    get() = when {
        exitStatus != null -> G.CircleStop
        conversation -> G.MessagesSquare
        openAsyncQuestions > 0 -> G.MessageCircleQuestionMark
        status == "blocked" -> G.Hand
        status == "working" -> G.Activity
        status == "error" -> G.TriangleExclamationPoint
        status == "done" -> G.CircleCheck
        app.isNotBlank() -> G.Bot
        else -> G.Terminal
    }

@Composable
internal fun Facts.accent(): Color = when {
    exitStatus != null -> ink.quiet
    status == "blocked" || openAsyncQuestions > 0 -> ink.warning
    status == "error" -> ink.danger
    status == "done" -> ink.good
    else -> ink.tint
}

@Composable
internal fun Facts.summary(showApp: Boolean = true): String {
    val resource = labelResource
    if (resource == null && status.isEmpty()) return folder.trimEnd('/').substringAfterLast('/').ifBlank {
        program.substringAfterLast('/').ifBlank { "#$id" }
    }
    val pieces = mutableListOf<String>()
    if (showApp && app.isNotBlank()) pieces.add(app)
    pieces.add(if (resource == null) status else t(resource))
    if (inferred && exitStatus == null && openAsyncQuestions == 0) pieces.add(t(R.string.inferred))
    return pieces.joinToString(" · ")
}
