package id.telrus.drive.ui.screens

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.os.PersistableBundle
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.telrus.drive.R
import id.telrus.drive.core.Command
import id.telrus.drive.core.Effect
import id.telrus.drive.core.EngineException
import id.telrus.drive.core.Entry
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.core.Reply
import id.telrus.drive.core.Validate
import id.telrus.drive.core.asUiError
import id.telrus.drive.core.textRes
import id.telrus.drive.platform.ExternalPlayer
import id.telrus.drive.platform.StreamClient
import id.telrus.drive.platform.open
import id.telrus.drive.ui.ActionButton
import id.telrus.drive.ui.Crumb
import id.telrus.drive.ui.EngineButton
import id.telrus.drive.ui.Fact
import id.telrus.drive.ui.Failure
import id.telrus.drive.ui.Glyph
import id.telrus.drive.ui.Input
import id.telrus.drive.ui.Kind
import id.telrus.drive.ui.Loading
import id.telrus.drive.ui.LocalVm
import id.telrus.drive.ui.Muted
import id.telrus.drive.ui.Sheet
import id.telrus.drive.ui.rememberFormat
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun NameDialog(
    @StringRes title: Int,
    @StringRes label: Int,
    @StringRes action: Int,
    function: String,
    initial: String,
    onDismiss: () -> Unit,
    onName: (String) -> Unit,
) {
    var name by remember { mutableStateOf(initial) }
    val focusRequester = remember { FocusRequester() }
    LaunchedEffect(focusRequester) { focusRequester.requestFocus() }
    val problem = Validate.itemName(name)
    val ready = problem == null && name.trim() != initial
    val accept = {
        if (ready) {
            onDismiss()
            onName(name.trim())
        }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(title)) },
        text = { Input(name, { name = it }, label, modifier = Modifier.focusRequester(focusRequester), problem = problem, onDone = accept) },
        confirmButton = { EngineButton(function, action, kind = Kind.Primary, enabled = ready, onClick = accept) },
        dismissButton = { ActionButton(R.string.action_cancel, kind = Kind.Quiet, onClick = onDismiss) },
    )
}

@Composable
fun InfoSheet(entry: Entry, onDismiss: () -> Unit) = Sheet(stringResource(R.string.file_info), onDismiss) {
    val format = rememberFormat()
    Fact(R.string.info_name, entry.name)
    if (!entry.isFolder) {
        Fact(R.string.info_size, format.bytes(entry.size))
        Fact(R.string.info_type, entry.mime)
        Fact(R.string.info_parts, entry.parts.toString())
        Fact(R.string.info_checksum, entry.sha256 ?: stringResource(R.string.info_checksum_pending))
    }
    Fact(R.string.info_modified, format.dateTime(entry.modified))
    Fact(R.string.info_channel, entry.channel)
    Fact(R.string.info_path, entry.path)
    Fact(R.string.info_encrypted, stringResource(if (entry.encrypted) R.string.info_encrypted_yes else R.string.info_encrypted_no))
}

fun Context.copyText(text: String, sensitive: Boolean) {
    val clip = ClipData.newPlainText("", text)
    // Keeps the value out of the clipboard preview that Android shows.
    if (sensitive && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        clip.description.extras = PersistableBundle().apply { putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true) }
    }
    getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
}

/** Actions that do not fit the toolbar. Some need exactly one file. */
@Composable
fun MoreSheet(entries: List<Entry>, onDismiss: () -> Unit, onRename: (Entry) -> Unit, onInfo: (Entry) -> Unit, onCopy: (List<String>) -> Unit) {
    val vm = LocalVm.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val format = rememberFormat()
    val ids = entries.map { it.id }
    val files = entries.none { it.isFolder }
    val single = entries.singleOrNull()
    val file = single?.takeUnless { it.isFolder }
    var link by remember { mutableStateOf<Long?>(null) }
    val run: (Command) -> Unit = {
        onDismiss()
        vm.store.execute(it)
    }
    val fail: (Int) -> Unit = { vm.store.notify(Effect.Notify(it, error = true)) }
    val download = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) {
        if (it != null) {
            context.keepAccess(it, write = true)
            run(Command.Download(ids, it.toString()))
        }
    }
    // Links expire, so every use asks for a new one.
    val withLink: (Boolean, suspend (Entry, Reply.Stream) -> Unit) -> Unit = { external, use ->
        if (file != null) {
            scope.launch {
                vm.store.call(Command.StreamUrl(file.id, external)).fold({ if (it is Reply.Stream) use(file, it) }, { fail(it.asUiError().textRes) })
            }
        }
    }

    Sheet(single?.name ?: stringResource(R.string.files_selected, entries.size.toString()), onDismiss) {
        val favorite = entries.all { it.favorite }
        val pinned = entries.all { it.pinned }
        MenuRow(R.drawable.ic_content_copy, R.string.file_copy_to, Fn.COPY, files) { onCopy(ids) }
        MenuRow(R.drawable.ic_download, R.string.file_download, Fn.DOWNLOAD, files) { download.launch(null) }
        MenuRow(R.drawable.ic_star, if (favorite) R.string.file_unfavorite else R.string.file_favorite, Fn.FAVORITE, files) { run(Command.Favorite(ids, !favorite)) }
        MenuRow(R.drawable.ic_offline_pin, if (pinned) R.string.file_unpin else R.string.file_pin, Fn.PIN, files) { run(Command.Pin(ids, !pinned)) }
        MenuRow(R.drawable.ic_edit, R.string.file_rename, if (single?.isFolder == true) Fn.RENAME_FOLDER else Fn.RENAME_FILE, single != null) { single?.let(onRename) }
        MenuRow(R.drawable.ic_info, R.string.file_info, null, single != null) { single?.let(onInfo) }
        MenuRow(R.drawable.ic_open_in_new, R.string.file_external, Fn.STREAM_URL, file != null) {
            withLink(true) { target, stream ->
                val intent = ExternalPlayer.intent(stream.url.value.toUri(), target.mime)
                if (intent != null && context.open(intent)) onDismiss() else fail(R.string.preview_no_player)
            }
        }
        MenuRow(R.drawable.ic_link, R.string.file_copy_link, Fn.STREAM_URL, file != null) {
            withLink(true) { _, stream ->
                context.copyText(stream.url.value, sensitive = true)
                link = stream.expiresAt
            }
        }
        link?.let { Muted(stringResource(R.string.file_link_note, format.clock(it))) }
        MenuRow(R.drawable.ic_share, R.string.file_share, Fn.STREAM_URL, file != null) {
            withLink(false) { target, stream ->
                try {
                    val intent = withContext(Dispatchers.IO) {
                        // Leaves half of the free space alone.
                        val limit = vm.app.cacheDir.usableSpace / 2
                        vm.app.shares.export(target.name, target.mime) { out -> StreamClient.copy(stream.url.value, out, limit) }
                    }
                    context.open(intent)
                    onDismiss()
                } catch (e: EngineException) {
                    fail(e.error.textRes)
                }
            }
        }
        if (file == null) Muted(stringResource(R.string.file_multi_note)) else Muted(stringResource(R.string.file_share_note, file.name))
    }
}

/** Folder picker for move and copy. The destination is always the folder whose name is shown. */
@Composable
fun TargetSheet(ids: List<String>, copy: Boolean, folders: Boolean, onDismiss: () -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    var path by remember { mutableStateOf(emptyList<Crumb>()) }
    val query = Query.Folder(path.lastOrNull()?.id)
    val slot = state[query]
    LaunchedEffect(query) { vm.store.load(query) }
    Sheet(stringResource(R.string.file_choose_destination), onDismiss) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton({ path = emptyList() }, enabled = path.isNotEmpty()) { Text(stringResource(R.string.files_root)) }
            path.lastOrNull()?.let {
                Glyph(R.drawable.ic_chevron_right)
                Text(it.name, maxLines = 1)
            }
        }
        val entries = slot.data
        val error = slot.error
        if (entries != null) {
            // A folder cannot be moved into itself.
            val folders = entries.filter { it.isFolder && it.id !in ids }
            LazyColumn(Modifier.heightIn(max = 320.dp)) {
                items(folders, key = Entry::id) { FileRow(it, selected = false, selecting = false, onClick = { path = path + Crumb(it.id, it.name) }) }
            }
        } else if (error != null) {
            Failure(error) { vm.store.load(query) }
        } else {
            Loading()
        }
        val target = path.lastOrNull()?.id
        val function = when {
            copy -> Fn.COPY
            folders -> Fn.MOVE_FOLDER
            else -> Fn.MOVE
        }
        EngineButton(function, if (copy) R.string.file_copy_here else R.string.file_move_here, kind = Kind.Primary, enabled = entries != null) {
            onDismiss()
            vm.store.execute(if (copy) Command.Copy(ids, target) else Command.Move(ids, target, folders))
            vm.change { it.copy(selection = emptySet()) }
        }
    }
}
