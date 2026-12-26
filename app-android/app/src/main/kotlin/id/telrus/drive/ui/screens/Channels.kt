package id.telrus.drive.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.telrus.drive.R
import id.telrus.drive.core.Channel
import id.telrus.drive.core.Command
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.core.Validate
import id.telrus.drive.ui.Actions
import id.telrus.drive.ui.Confirm
import id.telrus.drive.ui.EngineButton
import id.telrus.drive.ui.EngineGlyph
import id.telrus.drive.ui.Fact
import id.telrus.drive.ui.Glyph
import id.telrus.drive.ui.Input
import id.telrus.drive.ui.Kind
import id.telrus.drive.ui.Loaded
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
import id.telrus.drive.ui.theme.Space
import id.telrus.drive.ui.theme.numbers
import kotlin.math.roundToInt

@Composable
fun ChannelsScreen(onBack: () -> Unit) {
    val vm = LocalVm.current
    var creating by remember { mutableStateOf(false) }
    var rolling by remember { mutableStateOf<Channel?>(null) }
    var scanning by remember { mutableStateOf<Channel?>(null) }
    var promoting by remember { mutableStateOf<Channel?>(null) }
    val state by vm.state.collectAsStateWithLifecycle()
    val settings = state[Query.Settings].data
    LaunchedEffect(Unit) { vm.store.load(Query.Settings) }
    val add = { creating = true }
    Screen(stringResource(R.string.channels_title), onBack, actions = { EngineGlyph(Fn.CREATE_CHANNEL, R.drawable.ic_add, R.string.channels_create, onClick = add) }) {
        Loaded(Query.Channels) { channels ->
            Page {
                if (channels.isEmpty()) {
                    item {
                        Message(R.drawable.ic_cell_tower, stringResource(R.string.channels_empty), stringResource(R.string.channels_empty_body)) {
                            EngineButton(Fn.CREATE_CHANNEL, R.string.channels_create, kind = Kind.Primary, onClick = add)
                        }
                    }
                }
                if (settings != null && channels.isNotEmpty()) {
                    item {
                        Toggle(R.string.settings_auto_sync, settings.autoSync, enabled = vm.store.provides(Fn.UPDATE_SETTINGS)) { vm.store.execute(Command.SetAutoSync(it)) }
                    }
                }
                items(channels, key = Channel::id) { channel -> ChannelCard(channel, { scanning = channel }, { rolling = channel }, { promoting = channel }) }
            }
        }
    }
    if (creating) CreateChannelSheet { creating = false }
    rolling?.let { channel -> RolloverSheet(channel) { rolling = null } }
    scanning?.let { channel -> ScanSheet(channel.id) { scanning = null } }
    promoting?.let { channel ->
        Confirm(
            stringResource(R.string.channels_make_primary_confirm, channel.title), stringResource(R.string.channels_make_primary_body), R.string.channels_make_primary,
            Fn.SET_PRIMARY, danger = false, onDismiss = { promoting = null },
        ) { vm.store.execute(Command.SetPrimary(channel.id)) }
    }
}

@Composable
private fun ChannelCard(channel: Channel, onScan: () -> Unit, onRollover: () -> Unit, onPrimary: () -> Unit) = Panel {
    val vm = LocalVm.current
    val format = rememberFormat()
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
        Glyph(R.drawable.ic_cell_tower, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(channel.title, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall)
        if (channel.primary) StatusLabel(R.drawable.ic_check_circle, stringResource(R.string.channels_primary), success)
    }
    val total = channel.capacityBytes?.takeIf { it > 0 }
    Text(
        if (total == null) format.bytes(channel.usedBytes) else stringResource(R.string.transfer_progress, format.bytes(channel.usedBytes), format.bytes(total)),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium.numbers(),
    )
    if (total != null) {
        LinearProgressIndicator(
            { (channel.usedBytes.toFloat() / total).coerceIn(0f, 1f) }, Modifier.fillMaxWidth(), trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
            drawStopIndicator = {},
        )
    }
    Muted(channel.lastSync?.let { stringResource(R.string.channels_last_scan, format.dateTime(it)) } ?: stringResource(R.string.channels_never_synced))
    channel.rollover?.let { Fact(R.string.channels_rollover, stringResource(R.string.channels_rollover_at, format.percent(it / 100f))) }
    Actions {
        EngineButton(Fn.SYNC_CHANNEL, R.string.channels_sync, icon = R.drawable.ic_refresh) { vm.store.execute(Command.SyncChannel(channel.id)) }
        EngineButton(Fn.SCAN_CHANNEL, R.string.channels_scan, icon = R.drawable.ic_travel_explore, onClick = onScan)
        EngineButton(Fn.SET_ROLLOVER, R.string.channels_rollover, onClick = onRollover)
        if (!channel.primary) EngineButton(Fn.SET_PRIMARY, R.string.channels_make_primary, onClick = onPrimary)
    }
}

@Composable
private fun CreateChannelSheet(onDismiss: () -> Unit) {
    val vm = LocalVm.current
    var title by remember { mutableStateOf("") }
    var about by remember { mutableStateOf("") }
    val problem = Validate.channelTitle(title)
    Sheet(stringResource(R.string.channels_create), onDismiss) {
        Muted(stringResource(R.string.channels_local_note))
        Input(title, { title = it }, R.string.channels_name, problem = problem)
        Input(about, { about = it.take(255) }, R.string.channels_about, lines = 2)
        EngineButton(Fn.CREATE_CHANNEL, R.string.files_create, Modifier.fillMaxWidth(), Kind.Primary, enabled = problem == null) {
            onDismiss()
            vm.store.execute(Command.CreateChannel(title.trim(), about.trim()))
        }
    }
}

@Composable
private fun RolloverSheet(channel: Channel, onDismiss: () -> Unit) {
    val vm = LocalVm.current
    val format = rememberFormat()
    var enabled by remember { mutableStateOf(channel.rollover != null) }
    var percent by remember { mutableIntStateOf(channel.rollover ?: 90) }
    Sheet(channel.title, onDismiss) {
        Toggle(R.string.channels_rollover, enabled, stringResource(R.string.channels_rollover_note)) { enabled = it }
        Steps(percent.toFloat(), 50f..95f, 8, { stringResource(R.string.channels_rollover_at, format.percent(it / 100)) }, enabled = enabled) { percent = it.roundToInt() }
        EngineButton(Fn.SET_ROLLOVER, R.string.action_save, Modifier.fillMaxWidth(), Kind.Primary) {
            onDismiss()
            vm.store.execute(Command.SetRollover(channel.id, enabled, percent))
        }
    }
}
