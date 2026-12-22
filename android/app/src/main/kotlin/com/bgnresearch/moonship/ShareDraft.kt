package com.bgnresearch.moonship

import androidx.compose.runtime.Composable

internal class ShareDraft(val target: Target) : Panel
internal fun Fleet.composeFor(terminal: Session) {
    if (terminal.active && terminal.host.interactive) open(ShareDraft(Target(terminal)))
}

@Composable
internal fun ShareDraftScreen(fleet: Fleet, page: ShareDraft) {
    val session = page.target.session
    val draft = session.agent
    Sheet(t(R.string.space_send), fleet::back) {
        CopyText(page.target.host.profile.name + " · " + session.tabTitle)
        Field(draft.text, t(R.string.compose_message), single = false, minLines = 5) { draft.change(it) }
        Action(t(R.string.compose_insert), enabled = page.target.selected && draft.text.isNotBlank()) {
            if (page.target.selected && session.paste(draft.text)) {
                draft.clear()
                fleet.show(session.host)
            } else fleet.notice = R.string.target_changed
        }
    }
}
