package com.bgnresearch.moonship

import android.content.ClipboardManager
import android.content.Context
import android.text.format.Formatter
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.draganddrop.dragAndDropTarget
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draganddrop.DragAndDropEvent
import androidx.compose.ui.draganddrop.DragAndDropTarget
import androidx.compose.ui.draganddrop.toAndroidDragEvent
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.bridge.ProjectRepository
import com.bgnresearch.moonship.bridge.RemoteFile
import com.bgnresearch.moonship.bridge.RemoteRevision
import com.bgnresearch.moonship.bridge.Shell
import com.bgnresearch.moonship.kit.Answer
import com.bgnresearch.moonship.kit.AskBeside
import com.bgnresearch.moonship.kit.foot
import java.text.DateFormat
import java.util.Date

@Composable
internal fun byteSize(size: Long?): String = if (size == null) t(R.string.file_size_unknown)
    else Formatter.formatShortFileSize(LocalContext.current, size)

internal val RemoteFile.icon: G get() = when {
    directory -> G.Folder
    link -> G.Link
    name.substringAfterLast('.').lowercase() in setOf("jpg", "jpeg", "png", "gif", "webp", "heic", "avif") -> G.Image
    name.substringAfterLast('.').lowercase() in setOf("swift", "kt", "rs", "js", "ts", "tsx", "go", "py", "java") -> G.FileCode
    regular -> G.FileText
    else -> G.File
}

@Composable
internal fun FilesScreen(fleet: Fleet, page: FileBrowser) {
    val context = LocalContext.current
    val activity = LocalActivity.current
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { page.choose(it) }
    val photo = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { page.choose(it) }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { page.exportTo(it) }
    val preview = page.preview
    BackHandler { page.back(fleet) }

    var drop by remember { mutableStateOf(false) }
    val target = remember(activity, page) {
        object : DragAndDropTarget {
            override fun onEntered(event: DragAndDropEvent) { drop = true }
            override fun onExited(event: DragAndDropEvent) { drop = false }
            override fun onEnded(event: DragAndDropEvent) { drop = false }
            override fun onDrop(event: DragAndDropEvent): Boolean {
                drop = false
                val raw = event.toAndroidDragEvent()
                val data = raw.clipData?.takeIf { it.itemCount == 1 } ?: return false
                val uri = data.getItemAt(0).uri?.takeIf { it.scheme == "content" } ?: return false
                val permissions = activity?.requestDragAndDropPermissions(raw)
                page.choose(uri) { permissions?.release() }
                return true
            }
        }
    }

    LaunchedEffect(page.launchExport) {
        if (page.launchExport) {
            page.launchExport = false
            try { page.export?.let { save.launch(it.name) } } catch (_: Exception) {
                page.exportTo(null)
                page.problem = R.string.failure_write
            }
        }
    }

    LaunchedEffect(page.host.shelf.writes, page.online, page.busy) { page.freshen() }

    val canDrop = !page.busy && page.online && page.upload == null && page.preview == null
    Box(Modifier.fillMaxSize().dragAndDropTarget({ canDrop && page.alone == null }, target)) {
        if (page.alone != null) {
            if (preview != null) PreviewScreen(fleet, page, preview, expanded = false) { page.back(fleet) }
            else FileWaits(page.alone, page.host, page.busy, page.problem, page::look) { page.back(fleet) }
        } else TwoPanes(
            showDetail = preview != null,
            master = {
                FileList(
                    fleet, page,
                    select = {
                        try { pick.launch(arrayOf("*/*")) } catch (_: Exception) { page.problem = R.string.failure_read }
                    },
                    photo = {
                        try { photo.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
                        catch (_: Exception) { page.problem = R.string.failure_read }
                    },
                    paste = {
                        val clipboard = context.getSystemService(ClipboardManager::class.java)
                        val clip = clipboard?.primaryClip
                        val uri = clip?.takeIf { it.itemCount == 1 && it.description.hasMimeType("image/*") }
                            ?.getItemAt(0)?.uri
                        if (uri == null) page.problem = R.string.file_paste_empty else page.choose(uri)
                    },
                )
            },
            detail = { expanded ->
                if (preview != null) PreviewScreen(fleet, page, preview, expanded) { page.back(fleet) }
                else FolderDetails(fleet, page)
            },
        )
        if (drop) Box(
            Modifier.fillMaxSize().background(ink.base.copy(alpha = 0.94f)), contentAlignment = Alignment.Center,
        ) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Glyph(G.Upload, size = 42.dp)
                Spacer(Modifier.height(18.dp))
                Text(t(R.string.file_drop), fontWeight = FontWeight.Medium)
            }
        }
    }

    page.selected?.let { file -> EntrySheet(fleet, page, file) }
    page.upload?.let { doc ->
        Sheet(t(R.string.file_upload), page::cancelUpload) {
            var name by remember(doc) { mutableStateOf(doc.name) }
            val valid = Shell.validName(name)
            Field(name, t(R.string.file_name), Modifier.testTag("upload-name"), invalid = !valid) { name = it }
            if (!valid) ErrorNote(t(R.string.file_invalid_name))
            CopyText("${page.host.profile.name} · ${byteSize(doc.size)}")
            Group {
                Detail(t(R.string.file_upload_here), subtitle = page.listing?.path, icon = G.Folder,
                    modifier = Modifier.testTag("upload-here"), enabled = valid && page.online && page.listing != null) {
                    page.listing?.let { page.upload(name, it.path) }
                }
                Rule()
                Detail(t(R.string.file_upload_private), subtitle = "~/.moonship-uploads", icon = G.LockKeyhole,
                    enabled = valid && page.online) { page.upload(name, null) }
            }
        }
    }
    page.uploaded?.let { path ->
        Sheet(t(R.string.file_upload_done, page.host.profile.name), { page.uploaded = null }) {
            CopyText(path)
            page.problem?.let { ErrorNote(t(it)) }
            Group {
                if (page.host.profile.isBridge) {
                    Detail(t(R.string.attach_agent), Modifier.testTag("uploaded-agent"), icon = G.Bot,
                        enabled = page.canAttach && Shell.safe(path)) { page.attach(fleet, path) }
                    Rule()
                }
                Detail(t(R.string.file_insert), icon = G.Terminal, enabled = page.canInsert && Shell.safe(path)) {
                    page.uploaded = null
                    page.insert(fleet, path)
                }
                Rule()
                Detail(t(R.string.file_copy), icon = G.Copy) {
                    context.copy(path)
                    page.host.notice = R.string.copied
                    page.uploaded = null
                }
            }
        }
    }
}

@Composable
private fun FileList(
    fleet: Fleet, page: FileBrowser,
    select: () -> Unit, photo: () -> Unit, paste: () -> Unit,
) {
    val context = LocalContext.current
    val folder = page.listing
    var search by remember { mutableStateOf(page.query.isNotEmpty()) }
    var options by remember { mutableStateOf(false) }
    var newFolder by remember { mutableStateOf(false) }
    var newFile by remember { mutableStateOf(false) }
    var go by remember { mutableStateOf(false) }
    val enabled = page.online && !page.busy
    val entries = remember(folder, page.hidden, page.query) {
        folder?.files.orEmpty().filter {
            (page.hidden || !it.name.startsWith('.') || page.query.startsWith('.')) &&
                it.name.contains(page.query, ignoreCase = true)
        }
    }
    // Where Files opens, the project's other repositories come first, as long as that is a folder of theirs; those that lie in it stand there alone. The only one
    // is a folder of it as any.
    val several = page.terminal?.let { page.host.projects.listing.workspace(it.id) }?.let { page.host.ships.repositories(it.id) }
    val repositories = if (several == null || search || folder?.path != page.initial) emptyList() else
        page.terminal.repositories.seenFrom(page.initial, page.terminal.workspaceFolder)
    val apart = repositories.mapTo(HashSet()) { it.folder }
    LaunchedEffect(several) { several?.look() }
    val here = if (apart.isEmpty()) entries else entries.filter { it.path !in apart }
    val drafts = if (search) emptyList() else page.drafts(entries)
    val now = System.currentTimeMillis()
    val list = rememberLazyListState()
    LaunchedEffect(folder?.path, page.query) { list.scrollToItem(0) }
    // The day in the phone's own words, the time of day as Moonship writes it.
    val dates = remember(context) { DateFormat.getDateInstance(DateFormat.SHORT) }

    Column(Modifier.fillMaxSize()) {
        Top(t(R.string.files), page.host.profile.name, {
            Tool(G.ArrowLeft, t(R.string.back)) { page.back(fleet) }
        }) {
            Tool(G.Search, t(R.string.file_search), active = search) {
                search = !search
                if (!search) page.query = ""
            }
            Tool(G.RefreshCw, t(R.string.refresh), enabled = enabled) { page.visit(page.location) }
            Tool(G.Ellipsis, t(R.string.options), Modifier.testTag("file-options")) { options = true }
        }
        page.terminal?.takeIf { !it.raw && it.active && !search && folder?.path == page.initial }?.let {
            OpenProjectFile(fleet, it, compact = true, available = enabled)
        }
        if (search) Field(page.query, t(R.string.file_search), Modifier.padding(horizontal = 12.dp), G.Search,
            focus = true) { page.query = it }
        Row(
            Modifier.fillMaxWidth().padding(start = 4.dp, end = 12.dp, top = 6.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Tool(G.ArrowUp, t(R.string.folder_up), enabled = enabled && folder != null && folder.path != "/") {
                folder?.let { page.visit(it.parent) }
            }
            Row(
                Modifier.weight(1f).clip(RoundedCornerShape(16.dp)).background(ink.layer)
                    .clickable(role = Role.Button, onClickLabel = t(R.string.folder_goto)) { go = true }
                    .heightIn(min = 48.dp).padding(horizontal = 14.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Glyph(G.FolderOpen, size = 19.dp)
                Text(page.location, Modifier.weight(1f).padding(horizontal = 9.dp), maxLines = 1, fontSize = 14.sp,
                    overflow = TextOverflow.StartEllipsis)
                Glyph(G.ChevronDown, tint = ink.quiet, size = 16.dp)
            }
        }
        val progress = page.transfer
        if (progress != null) TransferBar(progress, page::cancelTask)
        else if (page.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (!page.online) ErrorNote(t(R.string.failure_offline))
        else ErrorNote(page.problem?.let { t(it) }) { page.visit(page.location) }

        LazyColumn(Modifier.weight(1f).fillMaxWidth(), state = list, contentPadding = PaddingValues(bottom = 12.dp)) {
            if (drafts.isNotEmpty()) {
                item("drafts") { Section(t(R.string.doc_device), Modifier.padding(horizontal = 13.dp)) }
                items(drafts, key = { "draft " + it.id }) { draft ->
                    DraftRow(fleet, page, draft, now)
                    Rule()
                }
                if (repositories.isEmpty() && here.isNotEmpty()) item("files") { Section(t(R.string.repositories_here), Modifier.padding(horizontal = 13.dp)) }
            }
            if (repositories.isNotEmpty()) {
                item("repositories") { Section(t(R.string.repositories), Modifier.padding(horizontal = 13.dp)) }
                items(repositories, key = { "repository " + it.id }) { one ->
                    RepositoryFolder(one, several?.looks?.get(one.id)?.changed == true, enabled = !page.busy, options = { page.selected = RemoteFile.folder(one.folder) }) {
                        page.visit(one.folder)
                    }
                    Rule()
                }
                if (here.isNotEmpty()) item("here") { Section(t(R.string.repositories_here), Modifier.padding(horizontal = 13.dp)) }
            }
            if (here.isEmpty() && !page.busy && folder != null && (repositories.isEmpty() || entries.isEmpty()) &&
                drafts.none { it.folder == folder.path }) item {
                Column(
                    Modifier.fillMaxWidth().padding(vertical = 48.dp),
                    horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    Glyph(if (page.query.isEmpty()) G.Folder else G.Search, tint = ink.quiet, size = 34.dp)
                    CopyText(t(if (page.query.isEmpty()) R.string.folder_empty else R.string.no_results))
                }
            }
            items(here, key = { it.path }) { entry ->
                val isCurrent = entry == page.preview?.entry
                val draft = page.draft(entry)
                val summary = when {
                    entry.link -> t(R.string.file_link)
                    entry.directory -> null
                    else -> listOfNotNull(byteSize(entry.size), entry.modified?.let { dates.format(Date(it * 1000)) + " " + timeOfDay(it * 1000) },
                        if (draft != null) t(R.string.file_draft) else null).joinToString("  ·  ")
                }
                Row(
                    Modifier.fillMaxWidth().background(if (isCurrent) ink.layer else ink.base)
                        .combinedClickable(
                            role = Role.Button, onLongClick = { page.selected = entry }, enabled = !page.busy,
                            onClick = {
                                when {
                                    draft != null -> page.write(fleet, draft)
                                    entry.directory -> page.visit(entry.path)
                                    entry.regular && (entry.size ?: Long.MAX_VALUE) <= 32 shl 20 -> page.open(entry)
                                    else -> page.selected = entry
                                }
                            },
                        ).padding(start = 19.dp, end = 6.dp).heightIn(min = 58.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Glyph(entry.icon, tint = if (entry.directory) ink.tint else ink.muted)
                    Column(Modifier.weight(1f).padding(horizontal = 13.dp, vertical = 9.dp)) {
                        Text(entry.name, maxLines = 2, overflow = TextOverflow.Ellipsis, fontSize = 16.sp,
                            lineHeight = 21.sp, fontWeight = FontWeight.Medium)
                        if (summary != null) Text(summary, fontSize = 13.sp, lineHeight = 18.sp, color = ink.muted)
                    }
                    Tool(G.Ellipsis, t(R.string.options) + " " + entry.name, enabled = !page.busy, color = ink.muted) {
                        page.selected = entry
                    }
                }
                Rule()
            }
        }
        HorizontalDivider(color = ink.hairline)
        FlowRow(Modifier.foot().fillMaxWidth().padding(horizontal = 7.dp, vertical = 5.dp),
            horizontalArrangement = Arrangement.SpaceEvenly, itemVerticalAlignment = Alignment.CenterVertically) {
            Tool(G.FolderPlus, t(R.string.folder_new), Modifier.testTag("new-folder"), enabled = enabled && folder != null) {
                newFolder = true
            }
            Tool(G.SquarePen, t(R.string.file_new), Modifier.testTag("new-file"), enabled = enabled && folder != null) {
                newFile = true
            }
            Tool(G.Image, t(R.string.file_photo), enabled = enabled, onClick = photo)
            Tool(G.ClipboardPaste, t(R.string.file_paste), enabled = enabled, onClick = paste)
            FilledTonalButton(onClick = select, enabled = enabled,
                modifier = Modifier.heightIn(min = 48.dp).testTag("file-upload"),
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 9.dp)) {
                Glyph(G.Upload, size = 18.dp)
                Spacer(Modifier.width(6.dp))
                Text(t(R.string.file_upload), fontSize = 14.sp)
            }
        }
    }

    if (go) Sheet(t(R.string.folder_goto), { go = false }) {
        var path by remember { mutableStateOf(page.location) }
        val submit = { go = false; page.visit(path) }
        Field(path, t(R.string.folder), mono = true, focus = true, submit = submit) { path = it }
        Action(t(R.string.open), icon = G.ArrowRight, enabled = enabled && path.isNotBlank(), onClick = submit)
        Group {
            Detail(t(R.string.folder_home), icon = G.Folder, enabled = enabled) { go = false; page.visit(".") }
            Rule()
            Detail(t(R.string.folder_current), icon = G.Terminal, enabled = enabled) { go = false; page.visit(page.initial) }
        }
    }
    if (newFolder) FilenameSheet(t(R.string.folder_new), t(R.string.create), { newFolder = false }) {
        newFolder = false
        page.makeFolder(it)
    }
    if (newFile) NewFile(fleet, page) { newFile = false }
    if (options) Sheet(t(R.string.options), { options = false }) {
        Group {
            Toggle(t(R.string.file_hidden), page.hidden, icon = G.Eye) { page.hidden = it }
            Rule()
            Detail(t(R.string.folder_home), icon = G.Folder, enabled = enabled) { options = false; page.visit(".") }
            Rule()
            Detail(t(R.string.folder_current), icon = G.Terminal, enabled = enabled) { options = false; page.visit(page.initial) }
            Rule()
            Detail(t(R.string.folder_copy), icon = G.Copy, enabled = folder != null) {
                options = false
                context.copy(page.location)
                page.host.notice = R.string.copied
            }
            Rule()
            Detail(t(R.string.file_insert), icon = G.Terminal, enabled = folder != null && page.canInsert && Shell.safe(page.location)) {
                options = false
                page.insert(fleet, page.location)
            }
        }
    }
}

/** Another repository of the project, above the files of the folder. */
@Composable
private fun RepositoryFolder(one: ProjectRepository, changed: Boolean, enabled: Boolean, options: () -> Unit, open: () -> Unit) {
    Row(Modifier.fillMaxWidth().testTag("file-repository-${one.name}")
        .combinedClickable(role = Role.Button, onLongClick = options, enabled = enabled, onClick = open)
        .padding(start = 19.dp, end = 6.dp).heightIn(min = 58.dp), verticalAlignment = Alignment.CenterVertically) {
        Glyph(G.Folder, tint = ink.tint)
        val name = visibleText(one.name)
        Text(name, Modifier.weight(1f).padding(horizontal = 13.dp, vertical = 9.dp), maxLines = 2, overflow = TextOverflow.MiddleEllipsis,
            fontSize = 16.sp, lineHeight = 21.sp, fontWeight = FontWeight.Medium)
        if (changed) ChangesDot()
        Tool(G.Ellipsis, t(R.string.options) + " " + name, Modifier.testTag("file-repository-options-${one.name}"), enabled = enabled, color = ink.muted, onClick = options)
    }
}

/** What is written on this phone in a file that has no row of its own here. */
@Composable
private fun DraftRow(fleet: Fleet, page: FileBrowser, draft: ProjectEditor, now: Long) {
    var asked by remember(draft) { mutableStateOf<Boolean?>(null) }
    val context = LocalContext.current
    Row(Modifier.fillMaxWidth().combinedClickable(role = Role.Button, enabled = !page.busy, onLongClick = { asked = false }) { page.write(fleet, draft) }
        .testTag("resume-file").padding(start = 19.dp, end = 6.dp).heightIn(min = 58.dp), verticalAlignment = Alignment.CenterVertically) {
        Glyph(G.SquarePen, tint = ink.tint)
        Column(Modifier.weight(1f).padding(horizontal = 13.dp, vertical = 9.dp)) {
            Text(visibleText(draft.name), maxLines = 2, overflow = TextOverflow.Ellipsis, fontSize = 16.sp, lineHeight = 21.sp, fontWeight = FontWeight.Medium)
            Text(visibleText(abbreviate(draft.folder)) + "  ·  " + agoShort(draft.written / 1000, now), fontSize = 13.sp, lineHeight = 18.sp, color = ink.muted,
                maxLines = 3, overflow = TextOverflow.MiddleEllipsis)
        }
        Tool(G.Ellipsis, t(R.string.options) + " " + visibleText(draft.name), Modifier.testTag("resume-file-options"), enabled = !page.busy, color = ink.muted) { asked = false }
    }
    val discarded = t(R.string.doc_discarded)
    val undo = t(R.string.undo)
    when (asked) {
        null -> Unit
        false -> Sheet(visibleText(draft.name), { asked = null }) {
            CopyText(visibleText(draft.whole))
            Group {
                Detail(t(R.string.file_copy), icon = G.Copy) {
                    asked = null
                    context.copy(draft.whole)
                    page.host.notice = R.string.copied
                }
                Rule()
                Detail(t(R.string.file_discard), Modifier.testTag("project-discard"), icon = G.Trash, danger = true) { asked = true }
            }
        }
        true -> AskBeside(t(R.string.doc_discard_ask, visibleText(draft.name)),
            listOf(Answer(t(R.string.file_discard), "project-discard-confirm") { fleet.discard(draft, discarded, undo) }), { asked = null }, tag = "project-discard-ask")
    }
}

/** Asks for the name of a new text file. One that is there already is not begun anew. */
@Composable
private fun NewFile(fleet: Fleet, page: FileBrowser, dismiss: () -> Unit) {
    val names = page.listing?.files.orEmpty().mapTo(HashSet()) { it.name }
    FilenameSheet(t(R.string.file_new), t(R.string.create), dismiss, { if (it in names) t(R.string.doc_taken, visibleText(it)) else null }) {
        dismiss()
        page.create(fleet, it)
    }
}

/** Asks for a name. [wrong] says why one cannot be taken. */
@Composable
internal fun FilenameSheet(title: String, button: String, dismiss: () -> Unit, wrong: @Composable (String) -> String? = { null }, submit: (String) -> Unit) {
    Sheet(title, dismiss) {
        var name by remember { mutableStateOf("") }
        val why = if (name.isEmpty()) null else if (!Shell.validName(name)) t(R.string.file_invalid_name) else wrong(name)
        Field(name, t(R.string.name), Modifier.testTag("name-input"), focus = true, invalid = why != null) { name = it }
        ErrorNote(why)
        Action(button, Modifier.testTag("name-submit"), enabled = name.isNotEmpty() && why == null) { submit(name) }
    }
}

@Composable
internal fun TransferBar(progress: FileProgress, cancel: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().background(ink.layer).padding(start = 16.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(progress.name, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.Medium)
            val total = progress.total
            if (total != null && total > 0) {
                LinearProgressIndicator(progress = { (progress.completed.toFloat() / total).coerceIn(0f, 1f) },
                    modifier = Modifier.fillMaxWidth().padding(vertical = 5.dp))
                CopyText(t(R.string.file_progress, byteSize(progress.completed), byteSize(total)))
            } else {
                LinearProgressIndicator(Modifier.fillMaxWidth().padding(vertical = 5.dp))
                CopyText(t(R.string.file_transfer) + " " + byteSize(progress.completed))
            }
        }
        Tool(G.X, t(R.string.cancel), onClick = cancel)
    }
}

@Composable
private fun FolderDetails(fleet: Fleet, page: FileBrowser) {
    var newFile by remember { mutableStateOf(false) }
    if (newFile) NewFile(fleet, page) { newFile = false }
    Column(Modifier.fillMaxSize().padding(28.dp), verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally) {
        Glyph(G.FolderOpen, tint = ink.quiet, size = 54.dp)
        Spacer(Modifier.height(16.dp))
        Text(page.location, maxLines = 5, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.Medium)
        CopyText(page.host.profile.name)
        Spacer(Modifier.height(18.dp))
        TextButton(onClick = { newFile = true }, enabled = !page.busy && page.online && page.listing != null) {
            Glyph(G.SquarePen, size = 18.dp)
            Spacer(Modifier.width(8.dp))
            Text(t(R.string.file_new))
        }
    }
}

@Composable
private fun EntrySheet(fleet: Fleet, page: FileBrowser, entry: RemoteFile) {
    val context = LocalContext.current
    val hide = { page.selected = null }
    Sheet(entry.name, hide) {
        CopyText(entry.path)
        if (entry.regular && (entry.size ?: Long.MAX_VALUE) > 32 shl 20) CopyText(t(R.string.file_preview_limit))
        Group {
            if (entry.regular) {
                if ((entry.size ?: Long.MAX_VALUE) <= 32 shl 20) {
                    Detail(t(R.string.file_preview), icon = G.Eye, enabled = page.online) { hide(); page.open(entry) }
                    Rule()
                }
                if ((entry.size ?: Long.MAX_VALUE) <= RemoteRevision.LIMIT) {
                    Detail(t(R.string.file_edit), icon = G.Pencil, enabled = page.online) { hide(); page.edit(fleet, entry) }
                    Rule()
                }
                Detail(t(R.string.file_download), icon = G.Download, enabled = page.online && entry.size != null) {
                    hide()
                    page.open(entry, download = true)
                }
                Rule()
            } else if (entry.directory || entry.link) {
                Detail(t(R.string.folder_link), icon = G.FolderOpen, enabled = page.online) { hide(); page.visit(entry.path) }
                Rule()
            }
            Detail(t(R.string.file_insert), Modifier.testTag("file-insert"), icon = G.Terminal, enabled = page.canInsert && Shell.safe(entry.path)) {
                hide()
                page.insert(fleet, entry.path)
            }
            Rule()
            Detail(t(R.string.file_copy), icon = G.Copy) {
                context.copy(entry.path)
                page.host.notice = R.string.copied
                hide()
            }
        }
    }
}
