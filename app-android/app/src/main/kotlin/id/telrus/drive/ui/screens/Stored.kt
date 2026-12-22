package id.telrus.drive.ui.screens

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.telrus.drive.R
import id.telrus.drive.core.CacheCategory
import id.telrus.drive.core.Command
import id.telrus.drive.core.Entry
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.core.Storage
import id.telrus.drive.ui.ActionButton
import id.telrus.drive.ui.Actions
import id.telrus.drive.ui.Confirm
import id.telrus.drive.ui.EngineButton
import id.telrus.drive.ui.EngineGlyph
import id.telrus.drive.ui.Fact
import id.telrus.drive.ui.Glyph
import id.telrus.drive.ui.Kind
import id.telrus.drive.ui.Loaded
import id.telrus.drive.ui.LocalVm
import id.telrus.drive.ui.Message
import id.telrus.drive.ui.Muted
import id.telrus.drive.ui.Page
import id.telrus.drive.ui.Panel
import id.telrus.drive.ui.Screen
import id.telrus.drive.ui.StatusLabel
import id.telrus.drive.ui.Steps
import id.telrus.drive.ui.rememberFormat
import id.telrus.drive.ui.theme.Space
import kotlin.math.abs
import kotlin.math.roundToInt

private const val MIB = 1024L * 1024

@Composable
fun TrashScreen(onBack: () -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    var chosen by remember { mutableStateOf(emptySet<String>()) }
    var deleting by remember { mutableStateOf<List<Entry>?>(null) }
    var emptying by remember { mutableStateOf(false) }
    val any = state[Query.Trash].data?.isNotEmpty() == true
    Screen(
        stringResource(R.string.trash_title), onBack,
        actions = { EngineGlyph(Fn.EMPTY_TRASH, R.drawable.ic_cleaning_services, R.string.trash_empty_action, any) { emptying = true } },
    ) {
        Loaded(Query.Trash) { entries ->
            // Items that are gone must not be part of the next action.
            val picked = entries.filter { it.id in chosen }
            Page {
                if (entries.isEmpty()) {
                    item { Message(R.drawable.ic_delete, stringResource(R.string.trash_empty), stringResource(R.string.trash_empty_body)) }
                } else {
                    item(key = "bar") {
                        Actions {
                            EngineButton(Fn.RESTORE, R.string.trash_restore, icon = R.drawable.ic_restore_from_trash, enabled = picked.isNotEmpty()) {
                                vm.store.execute(Command.Restore(picked.map(Entry::id)))
                                chosen = emptySet()
                            }
                            EngineButton(Fn.DELETE, R.string.trash_delete, enabled = picked.isNotEmpty()) { deleting = picked }
                            ActionButton(R.string.action_select_all, kind = Kind.Quiet) { chosen = entries.map(Entry::id).toSet() }
                        }
                    }
                    items(entries, key = { "entry-${it.id}" }) { entry ->
                        FileRow(entry, entry.id in chosen, selecting = true, onClick = { chosen = if (entry.id in chosen) chosen - entry.id else chosen + entry.id })
                    }
                    item(key = "note") { Muted(stringResource(R.string.trash_no_expiry)) }
                }
            }
        }
    }
    deleting?.let { entries ->
        Confirm(
            stringResource(R.string.trash_delete_confirm, subject(entries)), stringResource(R.string.trash_delete_body), R.string.trash_delete, Fn.DELETE,
            onDismiss = { deleting = null },
        ) {
            vm.store.execute(Command.DeleteForever(entries.map(Entry::id)))
            chosen = emptySet()
        }
    }
    if (emptying) {
        Confirm(
            stringResource(R.string.trash_delete_confirm, subject(state[Query.Trash].data.orEmpty())), stringResource(R.string.trash_delete_body),
            R.string.trash_empty_action, Fn.EMPTY_TRASH, onDismiss = { emptying = false },
        ) { vm.store.execute(Command.EmptyTrash) }
    }
}

@Composable
fun OfflineScreen(onBack: () -> Unit) {
    val vm = LocalVm.current
    val format = rememberFormat()
    var removing by remember { mutableStateOf<Entry?>(null) }
    Screen(stringResource(R.string.offline_title), onBack) {
        Loaded(Query.Offline) { entries ->
            Page {
                if (entries.isEmpty()) {
                    item { Message(R.drawable.ic_offline_pin, stringResource(R.string.offline_empty), stringResource(R.string.offline_empty_body)) }
                } else {
                    item(key = "total") { Muted(stringResource(R.string.offline_total, format.bytes(entries.sumOf { it.size }))) }
                }
                items(entries, key = { "entry-${it.id}" }) { entry ->
                    Panel {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
                            Glyph(kindIcon(entry.kind), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                            Column(Modifier.weight(1f)) {
                                Text(entry.name, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleSmall)
                                Muted(format.bytes(entry.size))
                            }
                            EngineGlyph(Fn.PIN, R.drawable.ic_close, R.string.file_unpin) { removing = entry }
                        }
                    }
                }
            }
        }
    }
    removing?.let { entry ->
        Confirm(
            stringResource(R.string.offline_unpin_confirm, entry.name), stringResource(R.string.offline_unpin_body), R.string.file_unpin, Fn.PIN,
            onDismiss = { removing = null },
        ) { vm.store.execute(Command.Pin(listOf(entry.id), on = false)) }
    }
}

@StringRes
private fun label(category: CacheCategory) = when (category) {
    CacheCategory.Downloads -> R.string.storage_downloads
    CacheCategory.Previews -> R.string.storage_previews
    CacheCategory.Thumbnails -> R.string.storage_thumbnails
    CacheCategory.Logs -> R.string.storage_logs
}

/** Cache limits on offer, in MiB. The contract minimum is 64. */
private val quotas = listOf(64L, 256L, 512L, 1024L, 2048L, 4096L, 8192L, 16_384L)

@Composable
fun StorageScreen(onBack: () -> Unit) {
    val vm = LocalVm.current
    // One category, or an empty list for all of them.
    var clearing by remember { mutableStateOf<List<CacheCategory>?>(null) }
    Screen(stringResource(R.string.storage_title), onBack) {
        Loaded(Query.StorageUse) { storage -> Page { item { StorageUse(storage) { clearing = it } } } }
    }
    clearing?.let { list ->
        val single = list.singleOrNull()
        val what = stringResource(if (single == null) R.string.storage_clear_all else label(single))
        Confirm(
            if (single == null) what else stringResource(R.string.storage_clear_confirm, what), stringResource(R.string.storage_clear_body), R.string.storage_clear,
            if (single == null) Fn.CLEAR_ALL_CACHE else Fn.CLEAR_CACHE, danger = false, onDismiss = { clearing = null },
        ) { vm.store.execute(if (single == null) Command.ClearAllCache else Command.ClearCache(single)) }
    }
}

@Composable
private fun StorageUse(storage: Storage, onClear: (List<CacheCategory>) -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(Space.m)) {
    val vm = LocalVm.current
    val format = rememberFormat()
    val cache = storage.categories.sumOf { it.second }
    Muted(stringResource(R.string.storage_free, format.bytes(storage.free)))
    Muted(stringResource(R.string.storage_measured_at, format.clock(storage.measuredAt)))
    Panel {
        Text(stringResource(R.string.storage_can_rebuild), style = MaterialTheme.typography.titleSmall)
        storage.categories.forEach { (category, bytes) ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
                Column(Modifier.weight(1f)) {
                    Text(stringResource(label(category)), style = MaterialTheme.typography.bodyLarge)
                    Muted(format.bytes(bytes))
                }
                EngineButton(Fn.CLEAR_CACHE, R.string.storage_clear, kind = Kind.Quiet, enabled = bytes > 0) { onClear(listOf(category)) }
            }
            if (cache > 0) {
                LinearProgressIndicator(
                    { bytes.toFloat() / cache }, Modifier.fillMaxWidth(), trackColor = MaterialTheme.colorScheme.surfaceContainerHighest, drawStopIndicator = {},
                )
            }
        }
        EngineButton(Fn.CLEAR_ALL_CACHE, R.string.storage_clear_all, icon = R.drawable.ic_cleaning_services, enabled = cache > 0) { onClear(emptyList()) }
    }
    Panel {
        StatusLabel(R.drawable.ic_shield, stringResource(R.string.storage_protected), MaterialTheme.colorScheme.onSurfaceVariant)
        Fact(R.string.storage_pinned, format.bytes(storage.pinned))
        Fact(R.string.storage_database, format.bytes(storage.database))
    }
    Panel {
        val nearest = quotas.indices.minBy { abs(quotas[it] * MIB - storage.quota) }
        // The stored limit is shown exactly until the slider is moved.
        Steps(
            nearest.toFloat(), 0f..quotas.lastIndex.toFloat(), quotas.size - 2,
            { value ->
                val index = value.roundToInt()
                stringResource(R.string.storage_quota, format.bytes(if (index == nearest) storage.quota else quotas[index] * MIB))
            },
            enabled = vm.store.provides(Fn.SET_QUOTA),
        ) { value -> if (value.roundToInt() != nearest) vm.store.execute(Command.SetQuota(quotas[value.roundToInt()] * MIB)) }
        Muted(stringResource(R.string.storage_quota_note))
    }
}
