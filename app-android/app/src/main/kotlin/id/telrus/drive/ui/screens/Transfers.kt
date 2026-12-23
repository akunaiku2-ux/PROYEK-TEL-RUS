package id.telrus.drive.ui.screens

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryScrollableTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.telrus.drive.R
import id.telrus.drive.core.Command
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.core.Torrent
import id.telrus.drive.core.TorrentChoice
import id.telrus.drive.core.Transfer
import id.telrus.drive.core.TransferFilter
import id.telrus.drive.core.TransferSource
import id.telrus.drive.core.TransferState
import id.telrus.drive.core.Validate
import id.telrus.drive.ui.ActionButton
import id.telrus.drive.ui.Actions
import id.telrus.drive.ui.Choice
import id.telrus.drive.ui.Confirm
import id.telrus.drive.ui.EngineButton
import id.telrus.drive.ui.EngineGlyph
import id.telrus.drive.ui.Glyph
import id.telrus.drive.ui.InlineError
import id.telrus.drive.ui.Input
import id.telrus.drive.ui.Kind
import id.telrus.drive.ui.Loaded
import id.telrus.drive.ui.Loading
import id.telrus.drive.ui.LocalVm
import id.telrus.drive.ui.Message
import id.telrus.drive.ui.Muted
import id.telrus.drive.ui.Page
import id.telrus.drive.ui.Panel
import id.telrus.drive.ui.Screen
import id.telrus.drive.ui.Sheet
import id.telrus.drive.ui.StatusLabel
import id.telrus.drive.ui.Steps
import id.telrus.drive.ui.Toggle
import id.telrus.drive.ui.rememberFormat
import id.telrus.drive.ui.success
import id.telrus.drive.ui.theme.LocalReduceMotion
import id.telrus.drive.ui.theme.Space
import id.telrus.drive.ui.theme.numbers
import id.telrus.drive.ui.warning

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TransfersScreen() {
    val vm = LocalVm.current
    var limiting by remember { mutableStateOf(false) }
    if (limiting) LimitSheet { limiting = false }
    val magnet by vm.magnet.collectAsStateWithLifecycle()
    var tab by rememberSaveable { mutableIntStateOf(0) }
    var cancelling by remember { mutableStateOf<Transfer?>(null) }
    val filter = TransferFilter.entries[tab]
    Screen(stringResource(R.string.transfers_title)) {
        PrimaryScrollableTabRow(tab, edgePadding = Space.s) {
            TransferFilter.entries.forEachIndexed { index, item -> Tab(tab == index, { tab = index }, text = { Text(stringResource(item.label)) }) }
        }
        Loaded(Query.Transfers) { all ->
            val shown = all.filter(filter::matches)
            val speed = all.filter { it.state == TransferState.Running }.sumOf { it.speed }
            Page {
                if (all.isNotEmpty()) {
                    item(key = "all") {
                        Actions {
                            EngineButton(Fn.PAUSE_ALL, R.string.transfer_pause_all, icon = R.drawable.ic_pause, enabled = all.any { it.state.canPause }) {
                                vm.store.execute(Command.PauseAll)
                            }
                            EngineButton(Fn.RESUME_ALL, R.string.transfer_resume_all, icon = R.drawable.ic_play_arrow, enabled = all.any { it.state.canResume }) {
                                vm.store.execute(Command.ResumeAll)
                            }
                            EngineButton(Fn.LIMIT_SPEED, R.string.transfer_limit, onClick = { limiting = true })
                        }
                    }
                }
                if (speed > 0) {
                    item(key = "speed") {
                        Text(
                            stringResource(R.string.transfer_total_speed, rememberFormat().speed(speed)), color = MaterialTheme.colorScheme.onSurfaceVariant,
                            style = MaterialTheme.typography.bodyMedium.numbers(),
                        )
                    }
                }
                if (shown.isEmpty()) {
                    item {
                        if (filter != TransferFilter.All && all.isNotEmpty()) {
                            Message(
                                R.drawable.ic_swap_vert,
                                stringResource(R.string.transfers_filter_empty),
                                stringResource(R.string.transfers_filter_empty_body),
                            ) {
                                ActionButton(R.string.transfers_show_all, kind = Kind.Quiet) { tab = TransferFilter.All.ordinal }
                            }
                        } else {
                            Message(R.drawable.ic_swap_vert, stringResource(R.string.transfers_empty), stringResource(R.string.transfers_empty_body))
                        }
                    }
                }
                items(shown, key = { "transfer-${it.id}" }) { transfer -> TransferCard(transfer) { cancelling = transfer } }
            }
        }
    }
    cancelling?.let { transfer ->
        Confirm(
            stringResource(R.string.transfer_cancel_confirm, transfer.name), stringResource(R.string.transfer_cancel_body), R.string.transfer_cancel, Fn.CANCEL,
            onDismiss = { cancelling = null },
        ) { vm.store.execute(Command.Cancel(transfer.id)) }
    }
    magnet?.let { TorrentSheet(it) { vm.magnet.value = null } }
}

@Composable
fun TransferCard(transfer: Transfer, onCancel: () -> Unit) = Panel {
    val vm = LocalVm.current
    val format = rememberFormat()
    val status = status(transfer.state)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.xs)) {
        val icon = when (transfer.source) {
            TransferSource.Upload -> R.drawable.ic_upload
            TransferSource.Download, TransferSource.Torrent -> R.drawable.ic_download
            TransferSource.Link -> R.drawable.ic_link
        }
        Glyph(icon, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(transfer.name, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.MiddleEllipsis, style = MaterialTheme.typography.titleSmall)
        if (transfer.state.canPause) EngineGlyph(Fn.PAUSE, R.drawable.ic_pause, R.string.transfer_pause) { vm.store.execute(Command.Pause(transfer.id)) }
        if (transfer.state.canResume) EngineGlyph(Fn.RESUME, R.drawable.ic_play_arrow, R.string.transfer_resume) { vm.store.execute(Command.Resume(transfer.id)) }
        if (transfer.state.canRetry) EngineGlyph(Fn.RETRY, R.drawable.ic_refresh, R.string.transfer_retry) { vm.store.execute(Command.Retry(transfer.id)) }
        if (transfer.state.canCancel) EngineGlyph(Fn.CANCEL, R.drawable.ic_close, R.string.transfer_cancel, onClick = onCancel)
    }
    Progress(transfer.fraction, status.color, moving = transfer.state == TransferState.Running)
    Actions {
        StatusLabel(status.icon, stringResource(status.label), status.color)
        val total = transfer.total
        Figure(if (total == null) format.bytes(transfer.done) else stringResource(R.string.transfer_progress, format.bytes(transfer.done), format.bytes(total)))
        if (transfer.state == TransferState.Running) {
            transfer.fraction?.let { Figure(format.percent(it)) }
            Figure(format.speed(transfer.speed))
            Figure(transfer.etaSeconds?.let { stringResource(R.string.transfer_eta, format.duration(it)) } ?: stringResource(R.string.state_calculating))
        }
    }
    transfer.error?.let { InlineError(it) }
}

@Composable
private fun Figure(text: String) = Text(text, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall.numbers())

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Progress(fraction: Float?, color: Color, moving: Boolean) {
    val track = MaterialTheme.colorScheme.surfaceContainerHighest
    val size = Modifier.fillMaxWidth()
    if (moving && !LocalReduceMotion.current) {
        if (fraction == null) {
            LinearWavyProgressIndicator(modifier = size, color = color, trackColor = track)
        } else {
            LinearWavyProgressIndicator(progress = { fraction }, modifier = size, color = color, trackColor = track)
        }
    } else {
        LinearProgressIndicator(progress = { fraction ?: 0f }, modifier = size, color = color, trackColor = track, drawStopIndicator = {})
    }
}

private class Status(val icon: Int, @param:StringRes val label: Int, val color: Color)

@Composable
private fun status(state: TransferState): Status {
    val colors = MaterialTheme.colorScheme
    return when (state) {
        TransferState.Queued -> Status(R.drawable.ic_schedule, R.string.status_queued, colors.onSurfaceVariant)
        TransferState.Running -> Status(R.drawable.ic_swap_vert, R.string.status_running, colors.primary)
        TransferState.Paused -> Status(R.drawable.ic_pause, R.string.status_paused, warning)
        TransferState.Completed -> Status(R.drawable.ic_check_circle, R.string.status_completed, success)
        TransferState.Failed -> Status(R.drawable.ic_error, R.string.status_failed, colors.error)
        TransferState.Cancelled -> Status(R.drawable.ic_cancel, R.string.status_cancelled, colors.onSurfaceVariant)
        TransferState.Unknown -> Status(R.drawable.ic_hourglass_top, R.string.status_unknown, warning)
    }
}

/** Keeps access to a picked folder after a restart. */
fun Context.keepAccess(uri: Uri, write: Boolean) {
    val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or if (write) Intent.FLAG_GRANT_WRITE_URI_PERMISSION else 0
    try {
        contentResolver.takePersistableUriPermission(uri, flags)
    } catch (_: SecurityException) {
        // The provider offers access for this session only.
    }
}

/** Last part of a folder URI in readable form, for example "Pictures/Trips". */
fun folderLabel(uri: String): String = uri.toUri().lastPathSegment?.substringAfterLast(':')?.ifEmpty { "/" } ?: uri

@Composable
fun FolderField(@StringRes label: Int, uri: String?, write: Boolean, onPick: (String) -> Unit) = Panel {
    val context = LocalContext.current
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) {
        if (it != null) {
            context.keepAccess(it, write)
            onPick(it.toString())
        }
    }
    Text(stringResource(label), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
    if (uri != null) Text(folderLabel(uri), style = MaterialTheme.typography.bodyLarge)
    ActionButton(R.string.action_choose_folder, icon = R.drawable.ic_folder) { picker.launch(null) }
}

@Composable
private fun AfterDownload(upload: Boolean, delete: Boolean, onUpload: (Boolean) -> Unit, onDelete: (Boolean) -> Unit) {
    Toggle(R.string.http_auto_upload, upload, onChange = onUpload)
    // Deleting makes sense only when there is an uploaded copy.
    Toggle(R.string.http_delete_local, delete && upload, enabled = upload, onChange = onDelete)
}

@Composable
fun LinkSheet(onDismiss: () -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    val format = rememberFormat()
    var url by remember { mutableStateOf("") }
    var probed by remember { mutableStateOf<String?>(null) }
    var folder by remember { mutableStateOf<String?>(null) }
    var checksum by remember { mutableStateOf("") }
    var segments by remember { mutableIntStateOf(4) }
    var upload by remember { mutableStateOf(true) }
    var delete by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { vm.store.clearForms() }
    val problem = Validate.downloadUrl(url)
    val check = {
        if (problem == null) {
            probed = url.trim()
            vm.store.execute(Command.ProbeLink(url.trim()))
        }
    }
    Sheet(stringResource(R.string.http_title), onDismiss) {
        Input(url, { url = it.take(4096) }, R.string.http_url, problem = problem, keyboard = KeyboardType.Uri, onDone = check)
        EngineButton(Fn.PROBE_LINK, R.string.http_probe, enabled = problem == null, onClick = check)
        // A result belongs to the link it was asked for.
        val current = probed == url.trim()
        val probe = state.probe.data.takeIf { current }
        if (current && state.probe.loading) Loading()
        if (current) state.probe.error?.let { InlineError(it) }
        if (probe != null) {
            Muted(probe.size?.let { stringResource(R.string.http_probe_size, format.bytes(it)) } ?: stringResource(R.string.http_probe_size_unknown))
            Muted(stringResource(if (probe.ranges) R.string.http_range_yes else R.string.http_range_no))
            if (probe.ranges) Steps(segments.toFloat(), 1f..16f, 14, { stringResource(R.string.http_segments, it.toInt().toString()) }) { segments = it.toInt() }
            FolderField(R.string.http_destination, folder, write = true) { folder = it }
            Input(checksum, { checksum = it }, R.string.http_checksum, problem = Validate.sha256(checksum))
            AfterDownload(upload, delete, { upload = it }, { delete = it })
            val target = folder
            EngineButton(Fn.DOWNLOAD_LINK, R.string.http_start, Modifier.fillMaxWidth(), Kind.Primary, enabled = target != null && Validate.sha256(checksum) == null) {
                if (target != null) {
                    val sum = checksum.trim().lowercase().ifEmpty { null }
                    vm.store.execute(Command.DownloadLink(url.trim(), target, sum, if (probe.ranges) segments else 1, upload, delete && upload))
                    onDismiss()
                }
            }
        }
    }
}

@Composable
fun TorrentSheet(initial: String, onDismiss: () -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    var magnet by remember { mutableStateOf(initial) }
    var source by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { vm.store.clearForms() }
    val problem = Validate.magnet(magnet)
    val inspect = {
        if (problem == null) {
            source = magnet.trim()
            vm.store.execute(Command.InspectMagnet(magnet.trim()))
        }
    }
    // Providers disagree about the type of .torrent files, so every file can be picked. The engine checks the content.
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        if (it != null) {
            source = it.toString()
            vm.store.execute(Command.InspectTorrent(it.toString()))
        }
    }
    Sheet(stringResource(R.string.torrent_title), onDismiss) {
        Input(magnet, { magnet = it.take(8192) }, R.string.torrent_magnet, problem = problem, keyboard = KeyboardType.Uri, onDone = inspect)
        Actions {
            EngineButton(Fn.INSPECT_MAGNET, R.string.torrent_inspect, enabled = problem == null, onClick = inspect)
            EngineButton(Fn.INSPECT_TORRENT, R.string.torrent_choose_file, icon = R.drawable.ic_draft) { picker.launch(arrayOf("*/*")) }
        }
        if (state.torrent.loading) Loading()
        state.torrent.error?.let { InlineError(it) }
        val torrent = state.torrent.data
        val from = source
        if (torrent != null && from != null) {
            Text(torrent.name, style = MaterialTheme.typography.titleMedium)
            if (torrent.files.isEmpty()) Muted(stringResource(R.string.torrent_no_metadata)) else TorrentFiles(from, torrent, onDismiss)
        }
    }
}

@Composable
private fun TorrentFiles(source: String, torrent: Torrent, onDismiss: () -> Unit) {
    val vm = LocalVm.current
    val format = rememberFormat()
    var choice by remember(torrent) { mutableStateOf(TorrentChoice(torrent.files.map { it.size })) }
    var folder by remember { mutableStateOf<String?>(null) }
    var upload by remember { mutableStateOf(true) }
    var delete by remember { mutableStateOf(false) }
    Muted(stringResource(R.string.torrent_total, format.bytes(choice.total)))
    Text(stringResource(R.string.torrent_selected, format.bytes(choice.selected)), style = MaterialTheme.typography.bodyLarge.numbers())
    Actions {
        ActionButton(R.string.action_select_all, kind = Kind.Quiet) { choice = choice.all(true) }
        ActionButton(R.string.action_clear_selection, kind = Kind.Quiet) { choice = choice.all(false) }
    }
    torrent.files.forEachIndexed { index, file ->
        Row(
            Modifier.fillMaxWidth().toggleable(index in choice.chosen, role = Role.Checkbox) { choice = choice.toggle(index) }.heightIn(min = 48.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m),
        ) {
            Checkbox(index in choice.chosen, onCheckedChange = null)
            Text(file.path, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
            Text(format.bytes(file.size), style = MaterialTheme.typography.bodySmall.numbers())
        }
    }
    if (!choice.valid) StatusLabel(R.drawable.ic_warning, stringResource(R.string.torrent_no_files), warning)
    FolderField(R.string.http_destination, folder, write = true) { folder = it }
    AfterDownload(upload, delete, { upload = it }, { delete = it })
    StatusLabel(R.drawable.ic_warning, stringResource(R.string.torrent_data_warning), warning)
    Muted(stringResource(R.string.torrent_seeding_note))
    val target = folder
    EngineButton(Fn.DOWNLOAD_TORRENT, R.string.http_start, Modifier.fillMaxWidth(), Kind.Primary, enabled = choice.valid && target != null) {
        if (target != null) {
            vm.store.execute(Command.DownloadTorrent(source, target, choice.chosen.sorted(), upload, delete && upload))
            onDismiss()
        }
    }
}

@Composable
fun ScanSheet(channel: String, onDismiss: () -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    LaunchedEffect(channel) { vm.store.clearForms() }
    Sheet(stringResource(R.string.channels_scan), onDismiss) {
        Muted(stringResource(R.string.channels_scan_body))
        if (state.scan.loading) Loading()
        state.scan.error?.let { InlineError(it) }
        state.scan.data?.let {
            Text(stringResource(R.string.channels_scan_result, it.found.toString(), it.imported.toString(), it.skipped.toString(), it.failed.toString()))
        }
        Actions {
            EngineButton(Fn.SCAN_CHANNEL, R.string.channels_scan_check) { vm.store.execute(Command.ScanChannel(channel, dryRun = true)) }
            // Importing is offered only after a check showed what would be added.
            EngineButton(Fn.SCAN_CHANNEL, R.string.channels_scan_import, kind = Kind.Primary, enabled = (state.scan.data?.found ?: 0) > 0) {
                vm.store.execute(Command.ScanChannel(channel, dryRun = false))
            }
        }
    }
}

private const val MIB = 1L shl 20
private val limits = listOf(0L, MIB, 2 * MIB, 5 * MIB, 10 * MIB, 20 * MIB)

@Composable
private fun LimitSheet(onDismiss: () -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    val format = rememberFormat()
    var chosen by remember { mutableStateOf(state.speedLimit) }
    Sheet(stringResource(R.string.transfer_limit), onDismiss) {
        Muted(stringResource(R.string.transfer_limit_note))
        Choice<Long?>(limits.map { it to if (it == 0L) stringResource(R.string.transfer_limit_none) else format.speed(it) }, chosen) { chosen = it }
        EngineButton(Fn.LIMIT_SPEED, R.string.action_save, Modifier.fillMaxWidth(), Kind.Primary, enabled = chosen != null) {
            chosen?.let { vm.store.execute(Command.LimitSpeed(it)) }
            onDismiss()
        }
    }
}
