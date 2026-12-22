@file:OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class, ExperimentalFoundationApi::class)

package id.telrus.drive.ui.screens

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.HorizontalFloatingToolbar
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.telrus.drive.R
import id.telrus.drive.core.Command
import id.telrus.drive.core.Entry
import id.telrus.drive.core.FileFilter
import id.telrus.drive.core.FileKind
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.core.SortKey
import id.telrus.drive.core.arrange
import id.telrus.drive.core.moveFunctionFor
import id.telrus.drive.ui.ActionButton
import id.telrus.drive.ui.Browse
import id.telrus.drive.ui.Confirm
import id.telrus.drive.ui.EngineGlyph
import id.telrus.drive.ui.Glyph
import id.telrus.drive.ui.GlyphButton
import id.telrus.drive.ui.Kind
import id.telrus.drive.ui.LocalVm
import id.telrus.drive.ui.Message
import id.telrus.drive.ui.PreviewTarget
import id.telrus.drive.ui.Route
import id.telrus.drive.ui.Screen
import id.telrus.drive.ui.Sheet
import id.telrus.drive.ui.SlotView
import id.telrus.drive.ui.Toggle
import id.telrus.drive.ui.rememberFormat
import id.telrus.drive.ui.theme.Space
import id.telrus.drive.ui.theme.numbers

/** Which sheet or dialog is open over the file list. */
private sealed interface Open {
    data object New : Open
    data object Sort : Open
    data object Accounts : Open
    data object Folder : Open
    data object Note : Open
    data object Link : Open
    data object Torrent : Open
    data object Scan : Open
    data class Trash(val entries: List<Entry>) : Open
    data class Rename(val entry: Entry) : Open
    data class Info(val entry: Entry) : Open
    data class More(val entries: List<Entry>) : Open
    data class Target(val ids: List<String>, val copy: Boolean, val folders: Boolean = false) : Open
}

@DrawableRes
fun kindIcon(kind: FileKind) = when (kind) {
    FileKind.Folder -> R.drawable.ic_folder_fill
    FileKind.Image -> R.drawable.ic_image
    FileKind.Video -> R.drawable.ic_movie
    FileKind.Audio -> R.drawable.ic_music_note
    FileKind.Document -> R.drawable.ic_description
    FileKind.Archive -> R.drawable.ic_folder_zip
    FileKind.Other -> R.drawable.ic_draft
}

@Composable
fun FilesScreen(go: (String) -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    val browse by vm.browse.collectAsStateWithLifecycle()
    val settings by vm.settings.collectAsStateWithLifecycle()
    var open by remember { mutableStateOf<Open?>(null) }
    val grid = settings?.grid == true
    val query = browse.query
    val slot = state[query]
    val shown = remember(slot.data, browse.filter, browse.sort, browse.descending) { arrange(slot.data.orEmpty(), browse.filter, browse.sort, browse.descending) }
    val chosen = shown.filter { it.id in browse.selection }

    LaunchedEffect(query) { vm.store.load(query) }
    LaunchedEffect(Unit) {
        vm.store.load(Query.Channels)
        vm.store.load(Query.EncryptionStatus)
    }
    // A hidden row must not stay selected, or an action would touch something out of sight.
    LaunchedEffect(shown) { vm.change { it.keepOnly(shown.map(Entry::id).toSet()) } }

    BackHandler(browse.path.isNotEmpty()) { vm.goTo(browse.path.size - 1) }
    BackHandler(browse.text.isNotEmpty()) { vm.type("") }
    BackHandler(browse.selection.isNotEmpty()) { vm.change { it.copy(selection = emptySet()) } }

    Screen(
        title = browse.path.lastOrNull()?.name ?: stringResource(R.string.files_root),
        onBack = if (browse.path.isEmpty()) null else ({ vm.goTo(browse.path.size - 1) }),
        actions = {
            GlyphButton(if (grid) R.drawable.ic_view_list else R.drawable.ic_grid_view, if (grid) R.string.files_view_list else R.string.files_view_grid) {
                vm.setSettings { it.copy(grid = !grid) }
            }
            GlyphButton(R.drawable.ic_sort, R.string.files_sort) { open = Open.Sort }
            GlyphButton(R.drawable.ic_person, R.string.accounts_title) { open = Open.Accounts }
        },
        floating = {
            if (browse.selection.isEmpty()) {
                FloatingActionButton({ open = Open.New }) { Glyph(R.drawable.ic_add, stringResource(R.string.files_new)) }
            }
        },
    ) {
        SearchField(browse.text, vm::type)
        Filters(browse.filter) { value -> vm.change { it.copy(filter = value) } }
        if (browse.path.isNotEmpty() && browse.searched.isEmpty()) Breadcrumb(browse, vm::goTo) else ActiveChannel(state.primaryChannel?.title, go)
        Box(Modifier.weight(1f)) {
            Column {
                if (state[Query.EncryptionStatus].data?.locked == true) {
                    Message(R.drawable.ic_lock, stringResource(R.string.state_locked_title), stringResource(R.string.state_locked_body)) {
                        ActionButton(R.string.state_unlock_action, kind = Kind.Primary) { go(Route.ENCRYPTION) }
                    }
                } else {
                    SlotView(slot, { vm.store.load(query) }) {
                        PullToRefreshBox(slot.loading, { vm.store.load(query) }, Modifier.fillMaxSize()) {
                            Listing(shown, browse, grid) { entry ->
                                when {
                                    browse.selection.isNotEmpty() -> vm.change { it.toggle(entry.id) }
                                    entry.isFolder -> vm.openFolder(entry)
                                    else -> {
                                        vm.preview.value = PreviewTarget.Stored(entry, shown.filterNot(Entry::isFolder))
                                        go(Route.PREVIEW)
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if (chosen.isNotEmpty()) SelectionBar(chosen, shown, Modifier.align(Alignment.BottomCenter).padding(Space.l)) { open = it }
        }
    }
    FileSheets(open, go) { open = it }
}

@Composable
private fun SearchField(text: String, onChange: (String) -> Unit) = OutlinedTextField(
    value = text,
    onValueChange = onChange,
    modifier = Modifier.fillMaxWidth().padding(horizontal = Space.l, vertical = Space.xs),
    placeholder = { Text(stringResource(R.string.files_search)) },
    leadingIcon = { Glyph(R.drawable.ic_search) },
    trailingIcon = if (text.isEmpty()) null else ({ GlyphButton(R.drawable.ic_close, R.string.action_clear_field) { onChange("") } }),
    singleLine = true,
    shape = MaterialTheme.shapes.medium,
)

@Composable
private fun Filters(selected: FileFilter, onSelect: (FileFilter) -> Unit) = LazyRow(
    contentPadding = PaddingValues(horizontal = Space.l), horizontalArrangement = Arrangement.spacedBy(Space.s),
) {
    items(FileFilter.entries) { FilterChip(it == selected, { onSelect(it) }, { Text(stringResource(it.label)) }) }
}

@Composable
private fun Breadcrumb(browse: Browse, goTo: (Int) -> Unit) = Row(
    Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = Space.s), verticalAlignment = Alignment.CenterVertically,
) {
    TextButton({ goTo(0) }) { Text(stringResource(R.string.files_root)) }
    browse.path.forEachIndexed { index, crumb ->
        Glyph(R.drawable.ic_chevron_right, modifier = Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        if (index == browse.path.lastIndex) {
            Text(crumb.name, Modifier.padding(horizontal = Space.m), style = MaterialTheme.typography.labelLarge, maxLines = 1)
        } else {
            TextButton({ goTo(index + 1) }) { Text(crumb.name, maxLines = 1) }
        }
    }
}

@Composable
private fun ActiveChannel(title: String?, go: (String) -> Unit) = TextButton({ go(Route.CHANNELS) }, Modifier.padding(horizontal = Space.xs)) {
    Glyph(R.drawable.ic_cell_tower, modifier = Modifier.size(18.dp))
    Text(
        if (title == null) stringResource(R.string.files_no_channel) else stringResource(R.string.files_active_channel, title),
        Modifier.padding(start = Space.s), maxLines = 1, overflow = TextOverflow.Ellipsis,
    )
}

@Composable
private fun Listing(shown: List<Entry>, browse: Browse, grid: Boolean, onOpen: (Entry) -> Unit) {
    val vm = LocalVm.current
    val select: (Entry) -> Unit = { entry -> vm.change { it.toggle(entry.id) } }
    if (shown.isEmpty()) {
        // Scrollable, so pulling down to refresh works on an empty folder too.
        LazyColumn(Modifier.fillMaxSize()) {
            item {
                if (browse.searched.isNotEmpty() || browse.filter != FileFilter.All) {
                    val asked = browse.searched.ifEmpty { stringResource(browse.filter.label) }
                    Message(R.drawable.ic_search, stringResource(R.string.files_search_empty, asked), stringResource(R.string.files_search_empty_body))
                } else {
                    Message(R.drawable.ic_folder, stringResource(R.string.files_empty_title), stringResource(R.string.files_empty_body))
                }
            }
        }
    } else if (grid) {
        LazyVerticalGrid(
            GridCells.Adaptive(152.dp), Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Space.l, end = Space.l, top = Space.xs, bottom = 112.dp),
            horizontalArrangement = Arrangement.spacedBy(Space.m), verticalArrangement = Arrangement.spacedBy(Space.m),
        ) { items(shown, key = Entry::id) { FileTile(it, it.id in browse.selection, { onOpen(it) }, { select(it) }) } }
    } else {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = Space.s, end = Space.s, bottom = 112.dp)) {
            items(shown, key = Entry::id) { entry ->
                FileRow(entry, entry.id in browse.selection, browse.selection.isNotEmpty(), { onOpen(entry) }, { select(entry) })
            }
        }
    }
}

@Composable
fun FileRow(entry: Entry, selected: Boolean, selecting: Boolean, onClick: () -> Unit, onSelect: (() -> Unit)? = null) = Row(
    Modifier.fillMaxWidth().clip(MaterialTheme.shapes.medium).combinedClickable(onClick = onClick, onLongClick = onSelect)
        .semantics { this.selected = selected }.heightIn(min = 64.dp).padding(Space.s),
    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m),
) {
    if (selecting) Checkbox(selected, onCheckedChange = null, Modifier.size(24.dp)) else KindGlyph(entry)
    Column(Modifier.weight(1f)) {
        Text(entry.name, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, style = MaterialTheme.typography.bodyLarge)
        Text(details(entry), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall.numbers(), maxLines = 1)
    }
    Marks(entry)
}

@Composable
private fun FileTile(entry: Entry, selected: Boolean, onClick: () -> Unit, onSelect: () -> Unit) = Surface(
    color = if (selected) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.surfaceContainerLow,
    shape = MaterialTheme.shapes.medium,
    modifier = Modifier.clip(MaterialTheme.shapes.medium).combinedClickable(onClick = onClick, onLongClick = onSelect).semantics { this.selected = selected },
) {
    Column(Modifier.padding(Space.m), verticalArrangement = Arrangement.spacedBy(Space.s)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 56.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            KindGlyph(entry, 36)
            Marks(entry)
        }
        Text(entry.name, maxLines = 2, minLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium)
        Text(details(entry), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall.numbers(), maxLines = 1)
    }
}

@Composable
private fun details(entry: Entry): String {
    val format = rememberFormat()
    val date = format.dateTime(entry.modified)
    return if (entry.isFolder) date else "${format.bytes(entry.size)}, $date"
}

@Composable
private fun KindGlyph(entry: Entry, size: Int = 24) {
    val tint = if (entry.isFolder) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant
    Glyph(kindIcon(entry.kind), modifier = Modifier.size(size.dp), tint = tint)
}

@Composable
private fun Marks(entry: Entry) = Row(horizontalArrangement = Arrangement.spacedBy(Space.xs)) {
    val tint = MaterialTheme.colorScheme.onSurfaceVariant
    val size = Modifier.size(18.dp)
    if (entry.favorite) Glyph(R.drawable.ic_star_fill, stringResource(R.string.filter_favorites), size, tint)
    if (entry.pinned) Glyph(R.drawable.ic_offline_pin, stringResource(R.string.nav_offline), size, tint)
    if (entry.encrypted) Glyph(R.drawable.ic_lock, stringResource(R.string.info_encrypted_yes), size, tint)
}

@Composable
private fun SelectionBar(chosen: List<Entry>, shown: List<Entry>, modifier: Modifier, open: (Open) -> Unit) {
    val vm = LocalVm.current
    HorizontalFloatingToolbar(expanded = true, modifier) {
        GlyphButton(R.drawable.ic_close, R.string.action_clear_selection) { vm.change { it.copy(selection = emptySet()) } }
        Text(chosen.size.toString(), Modifier.align(Alignment.CenterVertically).padding(horizontal = Space.xs), style = MaterialTheme.typography.titleMedium.numbers())
        GlyphButton(R.drawable.ic_select_all, R.string.action_select_all) { vm.change { it.copy(selection = shown.map(Entry::id).toSet()) } }
        val moveFunction = moveFunctionFor(chosen)
        EngineGlyph(moveFunction ?: Fn.MOVE, R.drawable.ic_drive_file_move, R.string.file_move, enabled = moveFunction != null) {
            open(Open.Target(chosen.map(Entry::id), copy = false, folders = moveFunction == Fn.MOVE_FOLDER))
        }
        EngineGlyph(Fn.TRASH, R.drawable.ic_delete, R.string.file_to_trash) { open(Open.Trash(chosen)) }
        if (moveFunction == null) Text(stringResource(R.string.file_move_mixed_note), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        GlyphButton(R.drawable.ic_more_vert, R.string.action_more) { open(Open.More(chosen)) }
    }
}

/** What a confirmation is about: the name of one item, or the number of items. */
@Composable
fun subject(entries: List<Entry>): String = entries.singleOrNull()?.name ?: stringResource(R.string.files_items_shown, entries.size.toString())

@Composable
private fun FileSheets(open: Open?, go: (String) -> Unit, set: (Open?) -> Unit) {
    val vm = LocalVm.current
    val browse by vm.browse.collectAsStateWithLifecycle()
    val state by vm.state.collectAsStateWithLifecycle()
    val close = { set(null) }
    val upload = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { vm.upload(it) }
    val folder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) {
        if (it != null) vm.store.execute(Command.UploadFolder(it.toString(), browse.folder))
    }
    when (open) {
        null -> Unit
        Open.New -> Sheet(stringResource(R.string.files_new), close) {
            MenuRow(R.drawable.ic_upload, R.string.files_upload, Fn.UPLOAD) {
                close()
                upload.launch(arrayOf("*/*"))
            }
            MenuRow(R.drawable.ic_drive_folder_upload, R.string.files_upload_folder, Fn.UPLOAD_FOLDER) {
                close()
                folder.launch(null)
            }
            MenuRow(R.drawable.ic_create_new_folder, R.string.files_new_folder, Fn.CREATE_FOLDER) { set(Open.Folder) }
            MenuRow(R.drawable.ic_note_add, R.string.files_new_note, Fn.SAVE_NOTE) { set(Open.Note) }
            MenuRow(R.drawable.ic_link, R.string.files_add_http, Fn.PROBE_LINK) { set(Open.Link) }
            MenuRow(R.drawable.ic_download, R.string.files_add_torrent, Fn.INSPECT_MAGNET) { set(Open.Torrent) }
            MenuRow(R.drawable.ic_travel_explore, R.string.files_scan_channel, Fn.SCAN_CHANNEL, state.primaryChannel != null) { set(Open.Scan) }
        }
        Open.Sort -> Sheet(stringResource(R.string.files_sort), close) {
            SortKey.entries.forEach { key ->
                Row(
                    Modifier.fillMaxWidth().selectable(key == browse.sort, role = Role.RadioButton) { vm.change { it.copy(sort = key) } }.heightIn(min = 48.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m),
                ) {
                    RadioButton(key == browse.sort, onClick = null)
                    Text(stringResource(key.label), style = MaterialTheme.typography.bodyLarge)
                }
            }
            Toggle(R.string.sort_descending, browse.descending) { on -> vm.change { it.copy(descending = on) } }
        }
        Open.Accounts -> AccountSheet(close, go)
        Open.Folder -> NameDialog(R.string.files_new_folder, R.string.files_folder_name, R.string.files_create, Fn.CREATE_FOLDER, "", close) {
            vm.store.execute(Command.CreateFolder(browse.folder, it))
        }
        Open.Note -> NameDialog(R.string.files_new_note, R.string.files_note_name, R.string.files_create, Fn.SAVE_NOTE, "", close) {
            vm.store.execute(Command.SaveNote(null, browse.folder, if (it.endsWith(".md", ignoreCase = true)) it else "$it.md", ""))
        }
        Open.Link -> LinkSheet(close)
        Open.Torrent -> TorrentSheet("", close)
        Open.Scan -> state.primaryChannel?.let { ScanSheet(it.id, close) }
        is Open.Trash -> Confirm(
            stringResource(R.string.file_to_trash_confirm, subject(open.entries)), stringResource(R.string.file_to_trash_body), R.string.file_to_trash, Fn.TRASH,
            onDismiss = close,
        ) {
            vm.store.execute(Command.Trash(open.entries.map(Entry::id)))
            vm.change { it.copy(selection = emptySet()) }
        }
        is Open.Rename -> NameDialog(
            R.string.file_rename, R.string.file_new_name, R.string.action_save, if (open.entry.isFolder) Fn.RENAME_FOLDER else Fn.RENAME_FILE, open.entry.name, close,
        ) { vm.store.execute(Command.Rename(open.entry.id, open.entry.isFolder, it)) }
        is Open.Info -> InfoSheet(open.entry, close)
        is Open.More -> MoreSheet(open.entries, close, { set(Open.Rename(it)) }, { set(Open.Info(it)) }, { set(Open.Target(it, copy = true)) })
        is Open.Target -> TargetSheet(open.ids, open.copy, open.folders, close)
    }
}

/** Menu line for an engine function. When it is missing the line stays readable and says why. */
@Composable
fun MenuRow(@DrawableRes icon: Int, @StringRes label: Int, function: String?, enabled: Boolean = true, onClick: () -> Unit) {
    val provided = function == null || LocalVm.current.store.provides(function)
    val color = if (provided && enabled) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.small).clickable(enabled = provided && enabled, role = Role.Button, onClick = onClick).heightIn(min = 52.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.l),
    ) {
        Glyph(icon, tint = color)
        Column {
            Text(stringResource(label), color = color, style = MaterialTheme.typography.bodyLarge)
            if (!provided) Text(stringResource(R.string.engine_missing_short), color = color, style = MaterialTheme.typography.bodySmall)
        }
    }
}
