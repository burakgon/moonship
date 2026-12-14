package com.bgnresearch.moonship

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.lifecycle.*
import androidx.lifecycle.compose.LocalLifecycleOwner
import java.util.Locale

@Composable
internal fun VoiceDialog(pin: DraftDestination, close: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val owner = LocalLifecycleOwner.current
    val settings = prefs.file
    val languages = LocalConfiguration.current.locales
    val locale = languages[0]
    val session = remember(pin, languages) {
        val saved = settings.getString("voice-language", "")?.takeIf { it.isNotBlank() }
        VoiceSession(context.applicationContext, scope, saved?.let(Locale::forLanguageTag) ?: locale,
            List(languages.size()) { languages[it] })
    }
    var choosing by remember { mutableStateOf(false) }
    var resumed by remember { mutableStateOf(false) }
    var requested by remember { mutableStateOf(false) }
    var approved by remember { mutableStateOf(false) }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed ->
        if (requested) {
            approved = allowed
            requested = false
            if (!allowed) session.problem = R.string.voice_denied
        }
    }
    DisposableEffect(owner, session) {
        val listener = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_RESUME -> resumed = true
                Lifecycle.Event.ON_PAUSE -> {
                    resumed = false
                    session.release()
                }
                Lifecycle.Event.ON_STOP -> {
                    approved = false
                    requested = false
                }
                else -> Unit
            }
        }
        owner.lifecycle.addObserver(listener)
        session.refresh()
        onDispose {
            owner.lifecycle.removeObserver(listener)
            session.release()
        }
    }
    LaunchedEffect(approved, resumed, pin.valid) {
        if (!pin.valid) {
            approved = false
            requested = false
            session.release()
        } else if (approved && resumed) {
            approved = false
            session.start()
        }
    }
    Sheet(t(R.string.voice), close) {
        val phase = session.state
        CopyText(if (phase == VoiceState.Unavailable) t(R.string.voice_unavailable) else t(R.string.voice_private))
        if (phase != VoiceState.Unavailable) {
            val selected = session.language.getDisplayName(locale)
            Box {
                Group {
                    Detail(selected, Modifier.testTag("voice-language"), icon = G.Languages, enabled = !session.busy) {
                        choosing = true
                    }
                }
                DropdownMenu(choosing, { choosing = false }, Modifier.heightIn(max = 300.dp)) {
                    for (language in session.choices) DropdownMenuItem(
                        text = { Text(language.getDisplayName(locale)) },
                        onClick = {
                            choosing = false
                            settings.edit { putString("voice-language", language.toLanguageTag()) }
                            session.select(language)
                        },
                    )
                }
            }
            when (phase) {
                VoiceState.Ready -> Action(t(R.string.voice_begin), Modifier.testTag("voice-start"), G.Mic,
                    enabled = pin.valid && resumed && !requested) {
                    if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                        session.start()
                    } else {
                        requested = true
                        permission.launch(Manifest.permission.RECORD_AUDIO)
                    }
                }
                VoiceState.Listening -> Action(t(R.string.voice_finish), Modifier.testTag("voice-finish"), icon = G.CircleStop,
                    danger = true, onClick = session::finish)
                VoiceState.Finishing -> Action(t(R.string.voice_finishing), busy = true) {}
                VoiceState.Missing -> {
                    CopyText(t(R.string.voice_missing))
                    Action(t(R.string.voice_download, selected), icon = G.Download, onClick = session::download)
                }
                VoiceState.Downloading -> Action(t(R.string.voice_downloading, session.progress), busy = true) {}
                VoiceState.Queued -> {
                    CopyText(t(R.string.voice_pending))
                    Action(t(R.string.refresh), icon = G.RefreshCw, onClick = session::refresh)
                }
                VoiceState.Unavailable -> Unit
            }
        }
        if (!pin.valid) ErrorNote(t(R.string.target_changed))
        session.problem?.let { ErrorNote(t(it)) }
        Field(session.draft, t(R.string.voice_review), Modifier.testTag("voice-text"), single = false, minLines = 3,
            enabled = !session.listening) { if (it.length <= TRANSCRIPT_LIMIT) session.draft = it }
        Action(t(R.string.voice_add), Modifier.testTag("voice-add"), G.SquarePen,
            enabled = pin.valid && !session.listening && session.draft.isNotBlank()) {
            session.problem = pin.insert(session.draft.trim())
            if (session.problem == null) close()
        }
    }
}
