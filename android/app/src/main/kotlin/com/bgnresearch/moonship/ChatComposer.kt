package com.bgnresearch.moonship

import android.content.ClipboardManager
import android.net.Uri
import android.webkit.MimeTypeMap
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.key.*
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import java.io.File
import java.util.UUID

/** The composer at the chat's foot (CONTRACT §5): what to say, files and
 * pictures, "@" for a file, "/" for the agent's commands, the model and the
 * mode in a sheet; Stop while it works and the field is empty. */
@Composable
@OptIn(ExperimentalLayoutApi::class)
internal fun ChatComposer(state: WorkspaceState, session: Session, room: ChatRoom) {
    val chat = room.state
    val asking = room.asking != null
    // The agent asks also after its turn, and before its first (trust in a folder): then nothing runs that could be stopped or
    // waited for.
    val working = chat?.working == true && (!asking || chat.began != null)
    // Words begun now take the place of the card's no, where it takes any; with a file they are a message.
    val refusable = (room.asked as? ChatAsk.Allow)?.takesWords == true && room.files.isEmpty()
    // Those written now were begun under it: Send gives them as that no.
    val instead = room.instead != null
    var field by remember(room) { mutableStateOf(TextFieldValue(room.draft, TextRange(room.draft.length))) }
    LaunchedEffect(room.draft) { if (room.draft != field.text) field = TextFieldValue(room.draft, TextRange(room.draft.length)) }
    var sheet by remember(room) { mutableStateOf(false) }
    /** The model and effort, from the chip: the third form of the picker. */
    var startsWith by remember(room) { mutableStateOf(false) }
    var adding by remember(room) { mutableStateOf(false) }
    var sendMenu by remember(room) { mutableStateOf(false) }
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    val empty = field.text.isBlank() && room.files.isEmpty()
    val name = room.hello?.name?.ifEmpty { null } ?: t(R.string.chat_agent)
    val hint = when {
        room.editing != null -> t(R.string.chat_editing)
        refusable -> t(R.string.chat_hint_instead)
        asking -> t(R.string.chat_hint_next)
        working -> t(R.string.chat_hint_add)
        // Only an empty conversation asks what to do; after a turn, the next step.
        room.items.any { it.kind == "turn" } -> t(R.string.chat_hint_next)
        else -> t(R.string.start_hint, name)
    }

    fun take(uri: Uri?, image: Boolean) {
        if (uri == null) return
        scope.launch {
            try {
                val staged = Attachment.read(context, uri, image)
                val folder = File(context.filesDir, "chat-outbox/${room.chat}").apply { mkdirs() }
                val target = File(folder, UUID.randomUUID().toString() + "-" + staged.name.replace('/', '_'))
                staged.file.copyTo(target)
                staged.close()
                val type = context.contentResolver.getType(uri)
                    ?: MimeTypeMap.getSingleton().getMimeTypeFromExtension(staged.name.substringAfterLast('.', "").lowercase())
                    ?: "application/octet-stream"
                room.files.add(ChatFile(staged.name, type, target.length(), target, staged.image))
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                room.host.notice = R.string.failure_read
            }
        }
    }
    val pickPhoto = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { take(it, true) }
    val pickFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { take(it, false) }
    var shot by remember { mutableStateOf<Uri?>(null) }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { taken -> if (taken) take(shot, true) }
    val allow = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) shot?.let { camera.launch(it) }
    }
    fun photograph() {
        val folder = File(context.cacheDir, "exports").apply { mkdirs() }
        val file = File(folder, "Photo-${System.currentTimeMillis()}.jpg")
        val uri = FileProvider.getUriForFile(context, context.packageName + ".exports", file)
        shot = uri
        allow.launch(android.Manifest.permission.CAMERA)
    }
    fun paste() {
        val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip ?: return
        for (i in 0 until clip.itemCount) {
            val uri = clip.getItemAt(i).uri ?: continue
            take(uri, context.contentResolver.getType(uri)?.startsWith("image/") == true)
            return
        }
        clip.getItemAt(0)?.text?.let { pasted ->
            val value = field.text.replaceRange(field.selection.min, field.selection.max, pasted)
            field = TextFieldValue(value, TextRange(field.selection.min + pasted.length))
            room.type(value)
        }
    }

    var clearing by remember(room) { mutableStateOf(false) }
    /** One of Moonship's own commands, with the words after it. */
    fun run(slash: Slash, rest: String) {
        field = TextFieldValue("")
        room.write("")
        when (slash.run) {
            Slash.Run.Clear -> clearing = true
            Slash.Run.Compact -> room.compact(rest)
            Slash.Run.Plan -> {
                val access = Access.of(chat)
                access?.plan?.let { (plan, on, back) -> room.option("mode", if (on && rest.isEmpty()) back else plan) }
                if (rest.isNotEmpty()) room.sendWords(rest)
            }
            Slash.Run.Model -> { keyboard?.hide(); startsWith = true }
            Slash.Run.Fork -> room.host.goOnFrom(room, null, GoOn.Fork)
            Slash.Run.Side -> room.host.goOnFrom(room, null, GoOn.Side, first = rest.ifEmpty { null })
            Slash.Run.Status -> room.panel = "status"
            Slash.Run.Context -> room.panel = "context"
            Slash.Run.Mcp -> room.panel = "mcp"
            Slash.Run.Todos -> room.panel = "todos"
            Slash.Run.Changes -> state.openChanges()
        }
    }

    fun send(now: Boolean) {
        if (empty) return
        Slash.typed(field.text, room.hello?.agent.orEmpty(), chat)?.takeIf { room.files.isEmpty() && room.editing == null }?.let { (slash, rest) ->
            return run(slash, rest)
        }
        room.type(field.text)
        room.send(now)
        field = TextFieldValue(room.draft, TextRange(room.draft.length))
    }
    val steer = chat?.can?.contains("steer") == true
    val queue = chat?.can?.contains("queue") != false
    // Return, and the round button: the no to the card the words were begun under. While a card stands, a message of its own
    // waits its turn, and the button says so where a turn runs. With none it is read at the agent's next step where it can be
    // steered, else after the turn.
    val goesNow = instead || !asking && (!working || steer)

    Column(Modifier.fillMaxWidth()) {
        Queue(room)
        // A question went before it was answered: what was written for it is in the field, and the field says so (0.31).
        if (room.fieldNote == QuestionKeeper.MOVED) Text(t(R.string.chat_question_moved), Modifier.padding(horizontal = 16.dp).padding(bottom = 6.dp)
            .testTag("chat-field-note"), color = ink.warning, fontSize = 13.5.sp, lineHeight = 18.sp)
        Suggestions(room, session, field, ::run) { value -> field = value; room.type(value.text) }
        // A short window keeps one row while it holds one line: "+", the field, the model as its mark with its ring, send.
        // It grows to five lines; the mode is in "+".
        val oneRow = shortWindow()
        var typing by remember { mutableStateOf(false) }
        val options = chat?.let { it.option("model") != null || it.option("mode") != null || it.option("effort") != null } == true
        @Composable fun Field(modifier: Modifier) {
            BasicTextField(
                field, { value -> field = value; room.type(value.text) },
                modifier.heightIn(min = 24.dp, max = if (oneRow) 117.dp else 160.dp).testTag("chat-field")
                    .semantics { contentDescription = hint }
                    .onPreviewKeyEvent { key ->
                        // A keyboard's keys: Return sends, ⌘/Ctrl-Return queues, Shift-Return breaks the line,
                        // ↑ in an empty field brings back what was said, Esc stops when it is empty.
                        if (key.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                        when (key.key) {
                            Key.Enter, Key.NumPadEnter -> when {
                                key.isShiftPressed -> false
                                key.isCtrlPressed || key.isMetaPressed -> { send(false); true }
                                else -> { send(goesNow); true }
                            }
                            Key.DirectionUp -> if (field.text.isEmpty()) {
                                room.items.lastOrNull { it.kind == "user" }?.text?.let { said ->
                                    field = TextFieldValue(said, TextRange(said.length)); room.type(said)
                                }
                                true
                            } else false
                            Key.Escape -> if (field.text.isEmpty() && working) { room.stop(); true } else false
                            else -> false
                        }
                    },
                textStyle = TextStyle(color = ink.text, fontSize = 17.sp, lineHeight = 23.sp),
                cursorBrush = SolidColor(ink.tint),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
            ) { inner ->
                Box {
                    if (field.text.isEmpty()) Text(hint, color = ink.quiet, fontSize = 17.sp, lineHeight = 23.sp, maxLines = 1,
                        overflow = TextOverflow.Ellipsis)
                    inner()
                }
            }
        }
        @Composable fun Add() {
            Box {
                val label = t(R.string.chat_add)
                // 0.31: the paperclip with its word, "Attach"; in one row the paperclip alone, heard by its words.
                Row(Modifier.heightIn(min = 36.dp).clip(CircleShape).clickable(role = Role.Button) { keyboard?.hide(); adding = true }
                    .semantics(mergeDescendants = true) { contentDescription = label }.testTag("chat-add")
                    .padding(horizontal = if (oneRow) 8.dp else 10.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Glyph(G.Paperclip, tint = ink.muted, size = 18.dp)
                    if (!oneRow) Text(t(R.string.chat_attach), color = ink.muted, fontSize = 14.5.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                }
                Menu(adding, { adding = false }) {
                    if (chat?.can?.contains("images") != false) {
                        Choice(G.Image, R.string.key_photo, "chat-photo") {
                            adding = false; pickPhoto.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                        }
                        Choice(G.Camera, R.string.chat_camera, "chat-camera") { adding = false; photograph() }
                    }
                    Choice(G.File, R.string.key_file, "chat-file") { adding = false; pickFile.launch(arrayOf("*/*")) }
                    Choice(G.ClipboardPaste, R.string.paste, "chat-paste") { adding = false; paste() }
                    // Every option, also where the mode has no room beside the model's chip, and in one row, which has only its mark.
                    if (chat?.option("mode") != null || oneRow && options) Choice(G.SlidersHorizontal, R.string.chat_options, "chat-add-options") {
                        adding = false; sheet = true
                    }
                }
            }
        }
        @Composable fun Send() {
            val stop = working && empty
            // While it works words wait for the turn's end: the button says "Queue", and "Send now" stands beside it where
            // the agent can be steered (0.31). No long press is needed.
            if (working && !empty && queue && !instead) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (steer && !oneRow) Box(Modifier.heightIn(min = 38.dp).clip(CircleShape).clickable(role = Role.Button) { send(true) }
                        .testTag("chat-send-now").padding(horizontal = 12.dp), contentAlignment = Alignment.Center) {
                        Text(t(R.string.chat_send_now), color = ink.text, fontSize = 14.5.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                    }
                    Box(Modifier.heightIn(min = 38.dp).clip(CircleShape).background(ink.text).combinedClickable(role = Role.Button,
                        onLongClick = { if (steer && oneRow) sendMenu = true }) { send(false) }
                        .testTag("chat-queue-button").padding(horizontal = 16.dp), contentAlignment = Alignment.Center) {
                        Text(t(R.string.chat_queue_word), color = ink.base, fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                    }
                    Menu(sendMenu, { sendMenu = false }) {
                        Choice(G.Send, R.string.chat_send_now, "chat-send-now") { sendMenu = false; send(true) }
                    }
                }
                return
            }
            val label = t(if (stop) R.string.chat_stop else R.string.chat_send)
            Box {
                Box(Modifier.size(38.dp).clip(CircleShape).background(ink.text.copy(alpha = if (stop || !empty) 1f else .28f))
                    .combinedClickable(enabled = stop || !empty, role = Role.Button,
                        onLongClick = { if (!empty && working && queue) sendMenu = true }) {
                        if (stop) room.stop() else send(goesNow)
                    }.semantics { contentDescription = label }.testTag(if (stop) "chat-stop" else "chat-send"),
                    contentAlignment = Alignment.Center) {
                    if (stop) Box(Modifier.size(13.dp).clip(RoundedCornerShape(3.5.dp)).background(ink.base))
                    else Glyph(G.ArrowUp, tint = ink.base, size = 18.dp)
                }
                Menu(sendMenu, { sendMenu = false }) {
                    if (steer) Choice(G.Send, R.string.chat_send_now, "chat-send-now") { sendMenu = false; send(true) }
                    Choice(G.ListOrdered, R.string.chat_queue, "chat-queue") { sendMenu = false; send(false) }
                }
            }
        }
        Column(Modifier.padding(start = 10.dp, end = 10.dp, bottom = 8.dp).fillMaxWidth()
            // In light, white with its edge and a soft shadow, as on the desktop.
            .then(if (ink.dark) Modifier else Modifier.shadow(6.dp, RoundedCornerShape(26.dp), ambientColor = androidx.compose.ui.graphics.Color.Black.copy(alpha = .10f), spotColor = androidx.compose.ui.graphics.Color.Black.copy(alpha = .10f)))
            .clip(RoundedCornerShape(26.dp))
            .background(ink.card).border(1.dp, ink.hairline, RoundedCornerShape(26.dp))
            .then(if (oneRow) Modifier.padding(start = 4.dp, end = 6.dp, top = 6.dp, bottom = 6.dp)
                else Modifier.padding(start = 17.dp, end = 8.dp, top = 13.dp, bottom = 8.dp))
            .testTag("chat-composer")) {
            if (room.files.isNotEmpty()) Box(Modifier.padding(start = if (oneRow) 13.dp else 0.dp, top = if (oneRow) 7.dp else 0.dp)) { Files(room) }
            if (oneRow) BoxWithConstraints(Modifier.fillMaxWidth()) {
                // The words have the row from "+" to Send: while the field has the keyboard and holds words the agent's mark
                // folds away (Options in "+" has it), and in a pane under 340 dp it is never in the row.
                val markAway = maxWidth < 340.dp || typing && WindowInsets.isImeVisible && field.text.isNotEmpty()
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Add()
                    Field(Modifier.weight(1f).padding(vertical = 7.dp).onFocusChanged { typing = it.isFocused })
                    if (!markAway) chat?.option("model")?.let { model ->
                        ChatModelChip(room, model, chat.option("effort"), mark = true) { keyboard?.hide(); startsWith = true }
                    }
                    Send()
                }
            } else {
                // 0.31: over the field while it is empty, one thin line of the model, its effort and what the agent may do,
                // each opening its picker; while words are written it is not there, and the field has the room.
                if (empty && options) ModelLine(room, { keyboard?.hide(); startsWith = true }) { keyboard?.hide(); sheet = true }
                Field(Modifier.fillMaxWidth())
                Row(Modifier.padding(top = 8.dp).offset(x = (-9).dp).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Add()
                    Spacer(Modifier.weight(1f))
                    ChatFullness(chat, if ("context" in chat?.can.orEmpty()) { { keyboard?.hide(); room.panel = "context" } } else null)
                    Send()
                }
            }
        }
    }
    if (sheet) OptionsSheet(room) { sheet = false }
    if (clearing) Confirm(t(R.string.slash_clear_title), t(R.string.slash_clear_body), t(R.string.slash_clear_go), { clearing = false }) {
        clearing = false
        room.clear()
    }
    if (startsWith) ChatStartsWith(room) { startsWith = false }
}

/** The line over an empty field (0.31): "Opus 5.5 · High" opens the model's picker, "· Ask Before Edits ⌄" every option. */
@Composable
private fun ModelLine(room: ChatRoom, startsWith: () -> Unit, open: () -> Unit) {
    val chat = room.state ?: return
    val model = chat.option("model")
    val effort = chat.option("effort")
    val access = Access.of(chat)
    val mode = access?.name() ?: chat.option("mode")?.shown?.let { said(it) }.orEmpty()
    val first = listOfNotNull(model?.shown?.let { said(it) }?.ifEmpty { null }, effort?.shown?.let { said(it) }?.ifEmpty { null }).joinToString(" · ")
    Row(Modifier.fillMaxWidth().padding(bottom = 6.dp).offset(x = (-6).dp).testTag("chat-model-line"), verticalAlignment = Alignment.CenterVertically) {
        if (first.isNotEmpty()) Row(Modifier.heightIn(min = 32.dp).clip(RoundedCornerShape(10.dp)).clickable(role = Role.Button, onClick = startsWith)
            .testTag("chat-model").padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Glyph(G.Bot, tint = ink.muted, size = 15.dp)
            Text(first, color = ink.muted, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (mode.isNotEmpty()) Row(Modifier.weight(1f, fill = false).heightIn(min = 32.dp).clip(RoundedCornerShape(10.dp))
            .clickable(role = Role.Button, onClick = open).testTag("chat-options").padding(horizontal = 6.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            if (first.isNotEmpty()) Text("·", color = ink.quiet, fontSize = 13.5.sp)
            if (access != null) AccessDot(access.current)
            Text(mode, color = ink.muted, fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
            Glyph(G.ChevronDown, tint = ink.quiet, size = 13.dp)
        }
    }
}

/** A chat's mode in one word, for where its whole words do not fit beside the model's chip: "Ask" for "Ask before edits".
 * None where the mode is the agent's own or short already. */
internal object ChatModeWord {
    fun short(english: String): Int? = when (english) {
        "Ask before edits" -> R.string.chat_mode_ask
        "Edit automatically", "Edit without asking", "Accept edits" -> R.string.chat_mode_edit
        "Plan first", "Plan mode" -> R.string.chat_mode_plan
        "Auto mode" -> R.string.chat_mode_auto
        "Bypass permissions" -> R.string.chat_mode_bypass
        else -> null
    }
}

@Composable
private fun OptionsSheet(room: ChatRoom, close: () -> Unit) {
    val chat = room.state ?: return
    Sheet(t(R.string.chat_options), close) {
        Column(Modifier.heightIn(max = 560.dp).verticalScroll(rememberScrollState()).padding(bottom = 18.dp)) {
            val access = Access.of(chat)
            for (option in chat.options) {
                // The modes of what the agent may do, in Moonship's words with Plan First beside them.
                if (option.id == "mode" && access != null) {
                    AccessSection(room, access, close)
                    continue
                }
                Text(said(option.name), Modifier.padding(start = 20.dp, top = 14.dp, bottom = 4.dp), color = ink.muted, fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold)
                for (choice in option.choices) {
                    val chosen = choice.id == option.value
                    Row(Modifier.fillMaxWidth().clickable(enabled = !option.locked && !chosen, role = Role.RadioButton) {
                        room.option(option.id, choice.id)
                        close()
                    }.padding(horizontal = 20.dp, vertical = 10.dp).testTag("option-${option.id}-${choice.id}"),
                        verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(said(choice.name), color = if (option.locked && !chosen) ink.quiet else ink.text, fontSize = 16.sp)
                            choice.about?.let { Text(said(it), color = ink.muted, fontSize = 14.sp) }
                        }
                        if (chosen) Glyph(G.Check, tint = ink.text, size = 18.dp)
                    }
                }
                if (option.locked) Text(t(R.string.chat_locked), Modifier.padding(horizontal = 20.dp), color = ink.quiet, fontSize = 13.sp)
            }
        }
    }
}

/** Files and pictures chosen for the next message. */
@Composable
private fun Files(room: ChatRoom) {
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(bottom = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (file in room.files) Box {
            Row(Modifier.height(56.dp).clip(RoundedCornerShape(12.dp)).background(ink.text.copy(alpha = .07f)),
                verticalAlignment = Alignment.CenterVertically) {
                val image = file.image
                if (image != null) Image(image.asImageBitmap(), file.name, Modifier.size(56.dp), contentScale = ContentScale.Crop)
                else Box(Modifier.size(56.dp), contentAlignment = Alignment.Center) { Glyph(G.File, tint = ink.muted, size = 20.dp) }
                Column(Modifier.padding(horizontal = 10.dp).widthIn(max = 160.dp)) {
                    Text(file.name, color = ink.text, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(android.text.format.Formatter.formatShortFileSize(LocalContext.current, file.size), color = ink.quiet, fontSize = 12.5.sp)
                }
            }
            val label = t(R.string.chat_remove_file)
            Box(Modifier.align(Alignment.TopEnd).offset(6.dp, (-6).dp).size(20.dp).clip(CircleShape).background(ink.text)
                .clickable(role = Role.Button) { room.files.remove(file); file.file.delete() }.semantics { contentDescription = label },
                contentAlignment = Alignment.Center) { Glyph(G.X, tint = ink.base, size = 12.dp) }
        }
    }
}

/** "@" finds a file of the workspace; "/" the agent's commands. */
@Composable
private fun Suggestions(room: ChatRoom, session: Session, field: TextFieldValue, run: (Slash, String) -> Unit, replace: (TextFieldValue) -> Unit) {
    val before = field.text.substring(0, field.selection.min.coerceIn(0, field.text.length))
    val at = before.lastIndexOf('@').takeIf { it >= 0 && (it == 0 || before[it - 1].isWhitespace()) && before.substring(it + 1).none(Char::isWhitespace) }
    val resources = androidx.compose.ui.platform.LocalResources.current
    val slash = field.text.startsWith("/") && field.text.none(Char::isWhitespace)
    LaunchedEffect(at != null) { if (at != null) room.readPaths(session) }
    LaunchedEffect(slash, room.ready) { if (slash) room.readCommands() }
    val rows: List<Pair<String, String>> = when {
        at != null -> {
            val word = before.substring(at + 1).lowercase()
            room.paths.orEmpty().asSequence().filter { word.isEmpty() || it.substringAfterLast('/').lowercase().contains(word) }
                .sortedBy { val name = it.substringAfterLast('/').lowercase(); if (name.startsWith(word)) 0 else 1 }
                .take(6).map { it to it.substringBeforeLast('/', "") }.toList()
        }
        slash -> Slash.offered(room.commands.orEmpty(), room.hello?.agent.orEmpty(), room.state, field.text) { resources.getString(it) }
            .take(8).map { it.first to it.second }
        else -> emptyList()
    }
    if (rows.isEmpty()) return
    Column(Modifier.padding(horizontal = 10.dp).padding(bottom = 8.dp).fillMaxWidth().clip(RoundedCornerShape(16.dp))
        .background(ink.card).border(1.dp, ink.hairline, RoundedCornerShape(16.dp)).padding(vertical = 4.dp).testTag("chat-suggestions")) {
        for ((value, about) in rows) Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).clickable(enabled = about != Slash.COMPUTER_ONLY, role = Role.Button) {
            // Moonship's own that takes nothing runs at once; the rest go into the field to go on.
            val own = if (at == null) Slash.ALL.firstOrNull { it.name == value } else null
            if (own != null && own.hint == null) return@clickable run(own, "")
            val text = if (at != null) field.text.substring(0, at) + "@" + value + " " + field.text.substring(field.selection.min)
                else "$value "
            val cursor = if (at != null) at + value.length + 2 else text.length
            replace(TextFieldValue(text, TextRange(cursor)))
        }.padding(horizontal = 14.dp).testTag("suggest-$value"), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (at != null) Glyph(G.FileText, tint = ink.quiet, size = 16.dp)
            // One the window has and the phone not yet stands dimmed, with where it is (0.31).
            val elsewhere = about == Slash.COMPUTER_ONLY
            Text(if (at != null) value.substringAfterLast('/') else value, color = if (elsewhere) ink.quiet else ink.text, fontSize = 15.sp, maxLines = 1,
                fontFamily = if (at == null) FontFamily.Monospace else null)
            // An agent's own command comes with the engine's line, said by its table; a file's line is its folder.
            Text(when { elsewhere -> t(R.string.slash_on_computer); at == null -> said(about); else -> about }, color = ink.quiet,
                fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** A message that waits in the app: for the connection, or refused. */
@Composable
internal fun Waiting(room: ChatRoom, outgoing: Outgoing) {
    val refused = room.refusals[outgoing.key]
    Column(Modifier.fillMaxWidth().padding(top = 20.dp).testTag("outgoing-${outgoing.key}"), horizontalAlignment = Alignment.End) {
        BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
            Column(Modifier.widthIn(max = maxWidth * .84f).clip(RoundedCornerShape(20.dp)).background(ink.text.copy(alpha = .06f))
                .padding(horizontal = 15.dp, vertical = 10.dp), horizontalAlignment = Alignment.End) {
                for (file in outgoing.files) Text(file.name, color = ink.muted, fontSize = 13.5.sp, maxLines = 1)
                if (outgoing.text.isNotEmpty()) Text(outgoing.text, color = ink.text.copy(alpha = .7f), fontSize = ChatSizes.text, lineHeight = 22.sp)
            }
        }
        when {
            refused != null -> Row(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(said(refused), Modifier.weight(1f, fill = false), color = ink.danger, fontSize = 14.sp)
                Text(t(R.string.chat_try_again), Modifier.clickable(role = Role.Button) { room.retry(outgoing) }, color = ink.text,
                    fontSize = 14.sp, fontWeight = FontWeight.Medium)
                Text(t(R.string.chat_let_go), Modifier.clickable(role = Role.Button) { room.forget(outgoing) }, color = ink.muted, fontSize = 14.sp)
            }
            !room.connected || !room.ready -> Text(t(R.string.chat_waits), Modifier.padding(top = 6.dp).testTag("waits-${outgoing.key}"),
                color = ink.warning, fontSize = 14.sp)
            else -> Text(t(R.string.chat_sending), Modifier.padding(top = 6.dp), color = ink.quiet, fontSize = 14.sp)
        }
    }
}
