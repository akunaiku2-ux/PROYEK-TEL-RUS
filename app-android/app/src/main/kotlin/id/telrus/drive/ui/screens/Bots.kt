package id.telrus.drive.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.telrus.drive.R
import id.telrus.drive.core.AdminQuota
import id.telrus.drive.core.Bot
import id.telrus.drive.core.BotState
import id.telrus.drive.core.Command
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.core.RatePreset
import id.telrus.drive.core.Secret
import id.telrus.drive.core.Validate
import id.telrus.drive.ui.ActionButton
import id.telrus.drive.ui.Choice
import id.telrus.drive.ui.Confirm
import id.telrus.drive.ui.EngineButton
import id.telrus.drive.ui.EngineGlyph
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
import id.telrus.drive.ui.SectionTitle
import id.telrus.drive.ui.Sheet
import id.telrus.drive.ui.StatusLabel
import id.telrus.drive.ui.Steps
import id.telrus.drive.ui.rememberFormat
import id.telrus.drive.ui.rememberNow
import id.telrus.drive.ui.success
import id.telrus.drive.ui.theme.Space
import id.telrus.drive.ui.warning
import kotlin.math.roundToInt

private val presets = listOf(
    Triple(RatePreset.Gentle, R.string.bots_preset_gentle, R.string.bots_preset_gentle_note),
    Triple(RatePreset.Balanced, R.string.bots_preset_balanced, R.string.bots_preset_balanced_note),
    Triple(RatePreset.Fast, R.string.bots_preset_fast, R.string.bots_preset_fast_note),
)

@Composable
fun BotsScreen(onBack: () -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    val now = rememberNow()
    val format = rememberFormat()
    val channel = state.primaryChannel?.id
    val quota = channel?.let { state[Query.Quota(it)].data }
    var adding by remember { mutableStateOf(false) }
    var pacing by remember { mutableStateOf<Bot?>(null) }
    var removing by remember { mutableStateOf<Bot?>(null) }
    // The engine has no call that returns the current preset, so none is marked until one is chosen here.
    var preset by rememberSaveable { mutableStateOf<RatePreset?>(null) }
    LaunchedEffect(Unit) { vm.store.load(Query.Channels) }
    LaunchedEffect(channel) { if (channel != null) vm.store.load(Query.Quota(channel)) }
    val canAdd = channel != null && quota?.full != true
    Screen(stringResource(R.string.bots_title), onBack, actions = { EngineGlyph(Fn.ADD_BOT, R.drawable.ic_add, R.string.bots_add, canAdd) { adding = true } }) {
        Loaded(Query.Bots) { bots ->
            Page {
                item {
                    Panel {
                        if (quota != null) QuotaLine(quota)
                        Muted(state.botsChecked?.let { stringResource(R.string.bots_checked_at, format.dateTime(it)) } ?: stringResource(R.string.bots_never_checked))
                        EngineButton(Fn.CHECK_BOTS, R.string.bots_check, icon = R.drawable.ic_refresh, enabled = channel != null) { vm.store.execute(Command.CheckBots) }
                    }
                }
                if (bots.isEmpty()) {
                    item { Message(R.drawable.ic_smart_toy, stringResource(R.string.bots_empty), stringResource(R.string.bots_empty_body)) }
                }
                items(bots, key = Bot::id) { bot -> BotCard(bot, bot.wait(now), channel != null, { pacing = bot }, { removing = bot }) }
                if (bots.isNotEmpty()) {
                    item {
                        SectionTitle(R.string.bots_pace)
                        Choice(presets.map { (value, label) -> value to stringResource(label) }, preset, enabled = vm.store.provides(Fn.SET_PRESET)) {
                            preset = it
                            if (it != null) vm.store.execute(Command.SetPreset(it))
                        }
                        presets.firstOrNull { it.first == preset }?.let { Muted(stringResource(it.third)) }
                    }
                }
            }
        }
    }
    if (adding && channel != null) AddBotDialog(channel) { adding = false }
    pacing?.let { bot -> PaceSheet(bot) { pacing = null } }
    val target = removing
    if (target != null && channel != null) {
        Confirm(
            stringResource(R.string.bots_remove_confirm, "@${target.username}"), stringResource(R.string.bots_remove_body), R.string.action_delete, Fn.REMOVE_BOT,
            onDismiss = { removing = null },
        ) { vm.store.execute(Command.RemoveBot(channel, target.id)) }
    }
}

@Composable
private fun QuotaLine(quota: AdminQuota) {
    val text = stringResource(R.string.bots_quota, quota.used.toString(), quota.limit.toString())
    when {
        quota.full -> {
            StatusLabel(R.drawable.ic_error, text, MaterialTheme.colorScheme.error)
            Muted(stringResource(R.string.bots_quota_full))
        }
        quota.near -> {
            StatusLabel(R.drawable.ic_warning, text, warning)
            Muted(stringResource(R.string.bots_quota_warning, quota.limit.toString()))
        }
        else -> StatusLabel(R.drawable.ic_shield, text, MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun BotCard(bot: Bot, wait: Long?, removable: Boolean, onPace: () -> Unit, onRemove: () -> Unit) = Panel {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
        Glyph(R.drawable.ic_smart_toy, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Column(Modifier.weight(1f)) {
            Text("@${bot.username}", style = MaterialTheme.typography.titleSmall)
            val muted = MaterialTheme.colorScheme.onSurfaceVariant
            when {
                wait != null -> StatusLabel(R.drawable.ic_schedule, stringResource(R.string.bot_state_cooldown, rememberFormat().duration(wait)), warning)
                bot.state == BotState.Healthy -> StatusLabel(R.drawable.ic_check_circle, stringResource(R.string.bot_state_healthy), success)
                bot.state == BotState.Cold -> StatusLabel(R.drawable.ic_pause, stringResource(R.string.bot_state_cold), muted)
                bot.state == BotState.Revoked -> StatusLabel(R.drawable.ic_cancel, stringResource(R.string.bot_state_revoked), MaterialTheme.colorScheme.error)
                else -> StatusLabel(R.drawable.ic_schedule, stringResource(R.string.bot_state_removing), muted)
            }
        }
        EngineGlyph(Fn.SET_BOT_RATE, R.drawable.ic_tune, R.string.bots_advanced, onClick = onPace)
        EngineGlyph(Fn.REMOVE_BOT, R.drawable.ic_delete, R.string.action_delete, removable && bot.state != BotState.Removing, onRemove)
    }
}

@Composable
private fun AddBotDialog(channel: String, onDismiss: () -> Unit) {
    val vm = LocalVm.current
    var token by remember { mutableStateOf("") }
    val problem = Validate.botToken(token)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.bots_add)) },
        text = { Input(token, { token = it.trim().take(128) }, R.string.bots_token, problem = problem, help = R.string.bots_token_note, secret = true) },
        confirmButton = {
            EngineButton(Fn.ADD_BOT, R.string.action_add, kind = Kind.Primary, enabled = problem == null) {
                onDismiss()
                vm.store.execute(Command.AddBot(channel, Secret(token)))
            }
        },
        dismissButton = { ActionButton(R.string.action_cancel, kind = Kind.Quiet, onClick = onDismiss) },
    )
}

@Composable
private fun PaceSheet(bot: Bot, onDismiss: () -> Unit) {
    val vm = LocalVm.current
    var interval by remember { mutableIntStateOf(bot.intervalMs) }
    var burst by remember { mutableIntStateOf(bot.burst) }
    Sheet(stringResource(R.string.bots_advanced), onDismiss) {
        Text("@${bot.username}", style = MaterialTheme.typography.titleSmall)
        Steps(interval.toFloat(), 10f..maxOf(1000f, bot.intervalMs.toFloat()), 0, { stringResource(R.string.bots_interval, it.roundToInt().toString()) }) {
            interval = it.roundToInt()
        }
        Steps(burst.toFloat(), 1f..maxOf(50f, bot.burst.toFloat()), 0, { stringResource(R.string.bots_burst, it.roundToInt().toString()) }) { burst = it.roundToInt() }
        EngineButton(Fn.SET_BOT_RATE, R.string.action_save, Modifier.fillMaxWidth(), Kind.Primary) {
            onDismiss()
            vm.store.execute(Command.SetBotRate(bot.id, interval, burst))
        }
    }
}
