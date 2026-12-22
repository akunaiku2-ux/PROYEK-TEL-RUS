package id.telrus.drive.ui.screens

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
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
import id.telrus.drive.R
import id.telrus.drive.core.Command
import id.telrus.drive.core.Encryption
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.core.Secret
import id.telrus.drive.core.Validate
import id.telrus.drive.ui.ActionButton
import id.telrus.drive.ui.Actions
import id.telrus.drive.ui.EngineButton
import id.telrus.drive.ui.Glyph
import id.telrus.drive.ui.Input
import id.telrus.drive.ui.Kind
import id.telrus.drive.ui.Loaded
import id.telrus.drive.ui.LocalVm
import id.telrus.drive.ui.MissingNote
import id.telrus.drive.ui.Muted
import id.telrus.drive.ui.Page
import id.telrus.drive.ui.Panel
import id.telrus.drive.ui.Screen
import id.telrus.drive.ui.Sheet
import id.telrus.drive.ui.StatusLabel
import id.telrus.drive.ui.Toggle
import id.telrus.drive.ui.success
import id.telrus.drive.ui.theme.Space
import id.telrus.drive.ui.warning

/** Everything that asks for a passphrase. [file] tasks also need a document. */
enum class KeyTask(@param:StringRes val title: Int, val function: String, val isNew: Boolean = false, val file: File = File.None) {
    Enable(R.string.crypto_enable, Fn.ENABLE_ENCRYPTION, isNew = true),
    Unlock(R.string.crypto_unlock, Fn.UNLOCK),
    Change(R.string.crypto_change, Fn.CHANGE_PASSPHRASE, isNew = true),
    Backup(R.string.crypto_backup, Fn.BACKUP_KEY, isNew = true, File.Write),
    Restore(R.string.crypto_restore, Fn.RESTORE_KEY, file = File.Read),
    Export(R.string.settings_export, Fn.EXPORT_CONFIG, isNew = true, File.Write),
    Import(R.string.settings_import, Fn.IMPORT_CONFIG, file = File.Read);

    enum class File { None, Read, Write }

    fun command(old: String, passphrase: String, uri: String): Command = Secret(passphrase).let {
        when (this) {
            Enable -> Command.EnableEncryption(it)
            Unlock -> Command.Unlock(it)
            Change -> Command.ChangePassphrase(Secret(old), it)
            Backup -> Command.BackupKey(it, uri)
            Restore -> Command.RestoreKey(it, uri)
            Export -> Command.ExportConfig(it, uri)
            Import -> Command.ImportConfig(it, uri)
        }
    }
}

@Composable
fun EncryptionScreen(onBack: () -> Unit) {
    val vm = LocalVm.current
    var task by remember { mutableStateOf<KeyTask?>(null) }
    Screen(stringResource(R.string.crypto_title), onBack) {
        Loaded(Query.EncryptionStatus) { status ->
            Page {
                item { StatusCard(status) { task = it } }
                if (status.enabled) {
                    item {
                        if (status.backupExists) {
                            StatusLabel(R.drawable.ic_check_circle, stringResource(R.string.crypto_backup_exists), success)
                        } else {
                            StatusLabel(R.drawable.ic_warning, stringResource(R.string.crypto_backup_missing), warning)
                        }
                    }
                }
                item { Muted(stringResource(R.string.crypto_scope_note)) }
            }
        }
    }
    task?.let { KeySheet(it) { task = null } }
}

@Composable
private fun StatusCard(status: Encryption, onTask: (KeyTask) -> Unit) = Panel {
    val vm = LocalVm.current
    val (icon, title, color) = when {
        !status.enabled -> Triple(R.drawable.ic_lock_open, R.string.crypto_off, warning)
        status.locked -> Triple(R.drawable.ic_lock, R.string.crypto_locked, MaterialTheme.colorScheme.onSurfaceVariant)
        else -> Triple(R.drawable.ic_shield, R.string.crypto_unlocked, success)
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
        Glyph(icon, tint = color)
        Text(stringResource(title), style = MaterialTheme.typography.titleMedium)
    }
    Muted(stringResource(if (status.enabled) R.string.crypto_on_body else R.string.crypto_off_body))
    val open = status.enabled && !status.locked
    Actions {
        if (!status.enabled) KeyButton(KeyTask.Enable, Kind.Primary, onTask = onTask)
        if (status.enabled && status.locked) KeyButton(KeyTask.Unlock, Kind.Primary, onTask = onTask)
        if (open) {
            EngineButton(Fn.LOCK, R.string.crypto_lock, icon = R.drawable.ic_lock) { vm.store.execute(Command.Lock) }
            KeyButton(KeyTask.Change, onTask = onTask)
            KeyButton(KeyTask.Backup, onTask = onTask)
        }
        KeyButton(KeyTask.Restore, onTask = onTask)
    }
}

@Composable
fun KeyButton(task: KeyTask, kind: Kind = Kind.Plain, onTask: (KeyTask) -> Unit) = EngineButton(task.function, task.title, kind = kind) { onTask(task) }

/** Passphrases live only in this sheet. Closing it drops them. */
@Composable
fun KeySheet(task: KeyTask, onDismiss: () -> Unit) {
    val vm = LocalVm.current
    var old by remember { mutableStateOf("") }
    var first by remember { mutableStateOf("") }
    var second by remember { mutableStateOf("") }
    var file by remember { mutableStateOf<String?>(null) }
    var understood by remember { mutableStateOf(false) }
    val create = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { if (it != null) file = it.toString() }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { if (it != null) file = it.toString() }
    val warns = task == KeyTask.Enable || task == KeyTask.Change
    val short = if (task.isNew) Validate.passphrase(first, first) else null
    val differs = if (task.isNew && short == null) Validate.passphrase(first, second) else null
    val ready = first.isNotEmpty() && short == null && differs == null && (!warns || understood) && (task != KeyTask.Change || old.isNotEmpty()) &&
        (task.file == KeyTask.File.None || file != null)
    Sheet(stringResource(task.title), onDismiss) {
        if (task == KeyTask.Import) Muted(stringResource(R.string.settings_import_confirm))
        if (task == KeyTask.Change) Input(old, { old = it }, R.string.crypto_current_passphrase, secret = true)
        Input(first, { first = it }, if (task == KeyTask.Change) R.string.crypto_new_passphrase else R.string.crypto_passphrase, problem = short, secret = true)
        if (task.isNew) {
            if (first.isNotEmpty() && short == null) {
                when (Validate.passphraseStrength(first)) {
                    0 -> StatusLabel(R.drawable.ic_warning, stringResource(R.string.crypto_strength_weak), warning)
                    1 -> StatusLabel(R.drawable.ic_info, stringResource(R.string.crypto_strength_fair), MaterialTheme.colorScheme.onSurfaceVariant)
                    else -> StatusLabel(R.drawable.ic_check_circle, stringResource(R.string.crypto_strength_good), success)
                }
                Muted(stringResource(R.string.crypto_strength_note))
            }
            Input(second, { second = it }, R.string.crypto_passphrase_repeat, problem = differs, secret = true)
        }
        if (warns) {
            StatusLabel(R.drawable.ic_warning, stringResource(R.string.crypto_loss_warning), warning)
            Toggle(R.string.crypto_loss_ack, understood) { understood = it }
        }
        if (task.file != KeyTask.File.None) {
            file?.let { Text(folderLabel(it)) }
            ActionButton(R.string.action_choose_file, icon = R.drawable.ic_draft) {
                if (task.file == KeyTask.File.Read) pick.launch(arrayOf("*/*")) else create.launch(if (task == KeyTask.Backup) "telrus-key.tdkb" else "telrus-settings.bin")
            }
        }
        EngineButton(task.function, task.title, Modifier.fillMaxWidth(), Kind.Primary, enabled = ready) {
            onDismiss()
            vm.store.execute(task.command(old, first, file.orEmpty()))
        }
        MissingNote(task.function)
    }
}
