package id.telrus.drive.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import id.telrus.drive.core.BackupRule
import id.telrus.drive.core.Command
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.core.Validate
import id.telrus.drive.ui.Choice
import id.telrus.drive.ui.Confirm
import id.telrus.drive.ui.EngineButton
import id.telrus.drive.ui.EngineGlyph
import id.telrus.drive.ui.Fact
import id.telrus.drive.ui.Glyph
import id.telrus.drive.ui.GlyphButton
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
import kotlin.math.roundToInt

@Composable
fun BackupScreen() {
    val vm = LocalVm.current
    val settings by vm.settings.collectAsStateWithLifecycle()
    val format = rememberFormat()
    var editing by remember { mutableStateOf<BackupRule?>(null) }
    var deleting by remember { mutableStateOf<BackupRule?>(null) }
    val add = { editing = BackupRule(id = "", source = "", target = "/Backup", intervalHours = 24, enabled = true) }
    Screen(stringResource(R.string.backup_title), actions = { EngineGlyph(Fn.SAVE_RULE, R.drawable.ic_add, R.string.backup_add, onClick = add) }) {
        Loaded(Query.BackupRules) { rules ->
            Page {
                if (rules.isEmpty()) {
                    item {
                        Message(R.drawable.ic_history, stringResource(R.string.backup_empty), stringResource(R.string.backup_empty_body)) {
                            EngineButton(Fn.SAVE_RULE, R.string.backup_add, kind = Kind.Primary, onClick = add)
                        }
                    }
                }
                items(rules, key = BackupRule::id) { rule -> RuleCard(rule, { editing = rule }, { deleting = rule }) }
                settings?.let { current ->
                    item {
                        Panel {
                            Toggle(R.string.backup_wifi_only, current.backupWifiOnly) { on -> vm.setSettings { it.copy(backupWifiOnly = on) } }
                            Toggle(R.string.backup_charging_only, current.backupChargingOnly) { on -> vm.setSettings { it.copy(backupChargingOnly = on) } }
                            Steps(
                                current.backupMinBattery.toFloat(), 0f..90f, 8,
                                { stringResource(R.string.backup_min_battery, format.percent(it / 100)) }, enabled = !current.backupChargingOnly,
                            ) { value -> vm.setSettings { it.copy(backupMinBattery = value.roundToInt()) } }
                        }
                    }
                }
                item { Muted(stringResource(R.string.backup_schedule_note)) }
            }
        }
    }
    editing?.let { rule -> RuleSheet(rule) { editing = null } }
    deleting?.let { rule ->
        Confirm(
            stringResource(R.string.proxy_delete_confirm, folderLabel(rule.source)), stringResource(R.string.backup_delete_body), R.string.action_delete, Fn.DELETE_RULE,
            onDismiss = { deleting = null },
        ) { vm.store.execute(Command.DeleteRule(rule.id)) }
    }
}

@Composable
private fun RuleCard(rule: BackupRule, onEdit: () -> Unit, onDelete: () -> Unit) = Panel {
    val vm = LocalVm.current
    val format = rememberFormat()
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
        Glyph(R.drawable.ic_folder, tint = MaterialTheme.colorScheme.primary)
        Text(folderLabel(rule.source), Modifier.weight(1f), style = MaterialTheme.typography.titleSmall)
        GlyphButton(R.drawable.ic_edit, R.string.backup_edit, onClick = onEdit)
        EngineGlyph(Fn.DELETE_RULE, R.drawable.ic_delete, R.string.action_delete, onClick = onDelete)
    }
    Fact(R.string.backup_target, rule.target)
    if (rule.enabled) {
        StatusLabel(R.drawable.ic_schedule, stringResource(R.string.backup_interval, rule.intervalHours.toString()), success)
    } else {
        StatusLabel(R.drawable.ic_pause, stringResource(R.string.status_paused), MaterialTheme.colorScheme.onSurfaceVariant)
    }
    Muted(rule.lastSuccess?.let { stringResource(R.string.backup_last_success, format.dateTime(it)) } ?: stringResource(R.string.backup_never))
    EngineButton(Fn.BACKUP_NOW, R.string.backup_now, icon = R.drawable.ic_upload) { vm.store.execute(Command.BackupNow(rule.id)) }
}

@Composable
private fun RuleSheet(rule: BackupRule, onDismiss: () -> Unit) {
    val vm = LocalVm.current
    var source by remember { mutableStateOf(rule.source) }
    var target by remember { mutableStateOf(rule.target) }
    var hours by remember { mutableIntStateOf(rule.intervalHours) }
    var enabled by remember { mutableStateOf(rule.enabled) }
    var skip by remember { mutableStateOf(rule.exclusions.joinToString("\n")) }
    val skipProblem = Validate.exclusions(skip)
    val targetProblem = if (target.isBlank()) R.string.invalid_required else null
    Sheet(stringResource(if (rule.id.isEmpty()) R.string.backup_add else R.string.backup_edit), onDismiss) {
        FolderField(R.string.backup_source, source.ifEmpty { null }, write = false) { source = it }
        Input(target, { target = it }, R.string.backup_target, problem = targetProblem)
        val choices = (listOf(1, 6, 12, 24, 168) + hours).distinct().sorted()
        Choice(choices.map { it to stringResource(R.string.backup_interval, it.toString()) }, hours) { hours = it }
        Toggle(R.string.backup_enabled, enabled) { enabled = it }
        Input(skip, { skip = it }, R.string.backup_exclusions, problem = skipProblem, help = R.string.backup_exclusion_hint, lines = 3)
        EngineButton(Fn.SAVE_RULE, R.string.action_save, Modifier.fillMaxWidth(), Kind.Primary, enabled = source.isNotEmpty() && targetProblem == null && skipProblem == null) {
            onDismiss()
            val saved = rule.copy(source = source, target = target.trim(), intervalHours = hours, enabled = enabled, exclusions = Validate.patterns(skip))
            vm.store.execute(Command.SaveRule(saved))
        }
    }
}
