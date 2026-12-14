package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

@Composable
internal fun ProgramScreen(fleet: Fleet, form: OpenProgram) {
    val host = form.host
    val value = form.plan
    val label = form.target.session.paneLabel
    val title = if (value.helper) R.string.program_helper_action else R.string.program_action
    Page(t(R.string.program_title), fleet::back, host.profile.name) {
        Field(value.command, t(R.string.program_command), Modifier.testTag("program-command"),
            single = false, mono = true, minLines = 2, maxLines = 8, enabled = form.editable,
            invalid = !value.commandValid) { form.change(command = it) }
        if (!value.commandValid) ErrorNote(t(R.string.program_limits))
        else if (value.command.isEmpty()) CopyText(t(R.string.program_empty))
        Field(value.folder, t(R.string.program_folder), Modifier.testTag("program-cwd"), G.Folder,
            enabled = form.editable, invalid = !value.folderValid, mono = true) { form.change(folder = it) }
        if (!value.folderValid) ErrorNote(t(R.string.program_folder_hint))
        Group {
            Toggle(t(R.string.program_helper), value.helper, Modifier.testTag("program-helper"),
                subtitle = t(R.string.program_parent, label), enabled = form.editable) { form.change(helper = it) }
        }
        if (form.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        ErrorNote((form.problem ?: R.string.target_changed.takeUnless { form.current })?.let { t(it) })
        if (form.sent && !form.busy || !form.current) {
            Action(t(R.string.start_sessions), Modifier.testTag("program-check"), G.List) {
                if (fleet.panel === form && fleet.lookup(host.id) === host) {
                    fleet.back()
                    fleet.open(Panel.Terminals(host))
                }
            }
        } else {
            Action(t(R.string.program_review), Modifier.testTag("program-prepare"), G.CirclePlay,
                enabled = form.editable && value.valid, onClick = form::prepare)
        }
        if (host.programs.isNotEmpty() && !form.sent) {
            Section(t(R.string.program_choices))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (program in host.programs) {
                    FilterChip(selected = value.command == program, enabled = form.editable,
                        modifier = Modifier.testTag("program-choice-$program"), label = { Text(program) },
                        onClick = { form.change(command = program) })
                }
            }
        }
    }
    form.review?.let { reviewed ->
        AlertDialog(
            onDismissRequest = form::cancel,
            title = { Text(t(if (reviewed.command.isEmpty()) title else R.string.program_confirm)) },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(t(R.string.program_owner, host.profile.name, host.profile.endpoint.account),
                        fontWeight = FontWeight.SemiBold)
                    if (reviewed.helper) CopyText(t(R.string.program_helper_target, label))
                    CopyText(reviewed.folder.ifEmpty { t(R.string.program_default_folder) })
                    Text(reviewed.command.ifEmpty { t(R.string.program_default) },
                        Modifier.testTag("program-preview"), fontFamily = FontFamily.Monospace)
                }
            },
            confirmButton = {
                TextButton(enabled = form.current && !form.busy && !form.sent,
                    modifier = Modifier.testTag("confirm-action"), onClick = { form.confirm(fleet, reviewed) }) {
                    Text(t(if (reviewed.command.isEmpty()) title else R.string.program_run), fontWeight = FontWeight.SemiBold)
                }
            },
            dismissButton = { TextButton(onClick = form::cancel) { Text(t(R.string.cancel)) } },
            containerColor = ink.layer,
        )
    }
}
