package id.telrus.drive.ui.screens

import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.documentfile.provider.DocumentFile
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import id.telrus.drive.BuildConfig
import id.telrus.drive.R
import id.telrus.drive.core.Command
import id.telrus.drive.core.Effect
import id.telrus.drive.core.Fn
import id.telrus.drive.core.LogLine
import id.telrus.drive.core.Markdown
import id.telrus.drive.core.ProxyKind
import id.telrus.drive.core.ProxyServer
import id.telrus.drive.core.Query
import id.telrus.drive.core.Secret
import id.telrus.drive.core.Validate
import id.telrus.drive.platform.Accent
import id.telrus.drive.platform.Access
import id.telrus.drive.platform.AppLock
import id.telrus.drive.platform.AppSettings
import id.telrus.drive.platform.KeystoreManager
import id.telrus.drive.platform.Language
import id.telrus.drive.platform.ThemeMode
import id.telrus.drive.platform.open
import id.telrus.drive.ui.ActionButton
import id.telrus.drive.ui.Actions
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
import id.telrus.drive.ui.MissingNote
import id.telrus.drive.ui.Muted
import id.telrus.drive.ui.Page
import id.telrus.drive.ui.Panel
import id.telrus.drive.ui.PreviewTarget
import id.telrus.drive.ui.Route
import id.telrus.drive.ui.Screen
import id.telrus.drive.ui.SectionTitle
import id.telrus.drive.ui.Sheet
import id.telrus.drive.ui.StatusLabel
import id.telrus.drive.ui.Toggle
import id.telrus.drive.ui.rememberFormat
import id.telrus.drive.ui.success
import id.telrus.drive.ui.theme.Space
import id.telrus.drive.ui.theme.numbers
import id.telrus.drive.ui.warning
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun MoreScreen(go: (String) -> Unit) {
    val vm = LocalVm.current
    val context = LocalContext.current
    val local = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            val name = DocumentFile.fromSingleUri(context, uri)?.name ?: uri.lastPathSegment.orEmpty()
            vm.preview.value = PreviewTarget.Local(uri, name, context.contentResolver.getType(uri).orEmpty())
            go(Route.PREVIEW)
        }
    }
    Screen(stringResource(R.string.nav_more)) {
        Page {
            item {
                Panel {
                    SectionTitle(R.string.nav_group_drive)
                    Destination(R.drawable.ic_offline_pin, R.string.nav_offline) { go(Route.OFFLINE) }
                    Destination(R.drawable.ic_delete, R.string.nav_trash) { go(Route.TRASH) }
                    Destination(R.drawable.ic_hard_drive, R.string.nav_storage) { go(Route.STORAGE) }
                    Destination(R.drawable.ic_draft, R.string.preview_open_local) {
                        local.launch(arrayOf("image/*", "video/*", "audio/*", "text/*", "application/pdf"))
                    }
                }
            }
            item {
                Panel {
                    SectionTitle(R.string.nav_group_manage)
                    Destination(R.drawable.ic_group, R.string.nav_accounts) { go(Route.ACCOUNTS) }
                    Destination(R.drawable.ic_smart_toy, R.string.nav_bots) { go(Route.BOTS) }
                    Destination(R.drawable.ic_cell_tower, R.string.nav_channels) { go(Route.CHANNELS) }
                    Destination(R.drawable.ic_shield, R.string.nav_encryption) { go(Route.ENCRYPTION) }
                    Destination(R.drawable.ic_key, R.string.nav_setup) { go(Route.SETUP) }
                }
            }
            item {
                Panel {
                    SectionTitle(R.string.nav_group_app)
                    Destination(R.drawable.ic_settings, R.string.nav_settings) { go(Route.SETTINGS) }
                    Destination(R.drawable.ic_verified_user, R.string.nav_permissions) { go(Route.PERMISSIONS) }
                    Destination(R.drawable.ic_public, R.string.nav_proxy) { go(Route.PROXY) }
                    Destination(R.drawable.ic_monitoring, R.string.nav_diagnostics) { go(Route.DIAGNOSTICS) }
                }
            }
        }
    }
}

@Composable
private fun Destination(@DrawableRes icon: Int, @StringRes label: Int, onClick: () -> Unit) = MenuRow(icon, label, null, onClick = onClick)

@Composable
fun PermissionsScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    val permissions = LocalVm.current.app.permissions
    // Permissions change outside the app, so they are read again on every return.
    var round by remember { mutableIntStateOf(0) }
    LifecycleResumeEffect(Unit) {
        round++
        onPauseOrDispose {}
    }
    val media = remember(round) { permissions.media() }
    val notifications = remember(round) { permissions.notifications() }
    val battery = remember(round) { permissions.batteryUnrestricted() }
    val lock = remember(round) { AppLock.available(context) }
    val folders = remember(round) { permissions.folders() }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { round++ }
    Screen(stringResource(R.string.perm_title), onBack) {
        Page {
            item { Muted(stringResource(R.string.perm_intro)) }
            item {
                PermissionCard(R.drawable.ic_photo_library, R.string.perm_media, R.string.perm_media_why, { AccessLabel(media) }) {
                    if (media != Access.Granted) ActionButton(R.string.perm_allow) { ask.launch(permissions.mediaRequest) }
                    ActionButton(R.string.action_open_settings, kind = Kind.Quiet) { context.open(permissions.appSettings()) }
                }
            }
            item {
                PermissionCard(R.drawable.ic_folder, R.string.perm_files, R.string.perm_files_why, {
                    StatusLabel(R.drawable.ic_folder, stringResource(R.string.perm_folders, folders.toString()), MaterialTheme.colorScheme.onSurfaceVariant)
                })
            }
            item {
                PermissionCard(R.drawable.ic_notifications, R.string.perm_notifications, R.string.perm_notifications_why, { AccessLabel(notifications) }) {
                    if (notifications != Access.Granted && permissions.asksForNotifications) {
                        ActionButton(R.string.perm_allow) { ask.launch(permissions.notificationRequest) }
                    }
                    ActionButton(R.string.action_open_settings, kind = Kind.Quiet) { context.open(permissions.notificationSettings()) }
                }
            }
            item {
                PermissionCard(R.drawable.ic_battery_full, R.string.perm_battery, R.string.perm_battery_why, {
                    ReadyLabel(battery, R.string.perm_battery_exempt, R.string.perm_battery_limited)
                }) { ActionButton(R.string.action_open_settings, kind = Kind.Quiet) { context.open(permissions.batterySettings()) } }
            }
            item {
                PermissionCard(R.drawable.ic_fingerprint, R.string.perm_biometric, R.string.perm_biometric_why, {
                    ReadyLabel(lock, R.string.perm_biometric_ready, R.string.perm_biometric_none)
                }) { ActionButton(R.string.action_open_settings, kind = Kind.Quiet) { context.open(permissions.screenLockSettings()) } }
            }
        }
    }
}

@Composable
private fun PermissionCard(
    @DrawableRes icon: Int,
    @StringRes title: Int,
    @StringRes why: Int,
    status: @Composable () -> Unit,
    actions: @Composable () -> Unit = {},
) = Panel {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
        Glyph(icon, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(stringResource(title), style = MaterialTheme.typography.titleSmall)
    }
    status()
    Muted(stringResource(why))
    Actions { actions() }
}

@Composable
private fun ReadyLabel(ready: Boolean, @StringRes yes: Int, @StringRes no: Int) =
    if (ready) StatusLabel(R.drawable.ic_check_circle, stringResource(yes), success)
    else StatusLabel(R.drawable.ic_info, stringResource(no), MaterialTheme.colorScheme.onSurfaceVariant)

@Composable
private fun AccessLabel(access: Access) = when (access) {
    Access.Partial -> StatusLabel(R.drawable.ic_info, stringResource(R.string.perm_partial), warning)
    Access.NotNeeded -> StatusLabel(R.drawable.ic_info, stringResource(R.string.perm_not_needed), MaterialTheme.colorScheme.onSurfaceVariant)
    Access.Granted, Access.Denied -> ReadyLabel(access == Access.Granted, R.string.perm_granted, R.string.perm_denied)
}

@Composable
fun ProxyScreen(onBack: () -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    val format = rememberFormat()
    var editing by remember { mutableStateOf<ProxyServer?>(null) }
    var deleting by remember { mutableStateOf<ProxyServer?>(null) }
    val add = { editing = ProxyServer("", ProxyKind.Socks5, "", 1080, active = false) }
    Screen(stringResource(R.string.proxy_title), onBack, actions = { EngineGlyph(Fn.SAVE_PROXY, R.drawable.ic_add, R.string.proxy_add, onClick = add) }) {
        Loaded(Query.Proxies) { proxies ->
            Page {
                if (proxies.isEmpty()) {
                    item {
                        Message(R.drawable.ic_public, stringResource(R.string.proxy_empty), stringResource(R.string.proxy_empty_body)) {
                            EngineButton(Fn.SAVE_PROXY, R.string.proxy_add, kind = Kind.Primary, onClick = add)
                        }
                    }
                }
                if (proxies.any { it.active }) {
                    item { EngineButton(Fn.USE_PROXY, R.string.proxy_off) { vm.store.execute(Command.UseProxy(null)) } }
                }
                items(proxies, key = ProxyServer::id) { proxy ->
                    Panel {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
                            Column(Modifier.weight(1f)) {
                                Text("${proxy.host}:${proxy.port}", style = MaterialTheme.typography.titleSmall.numbers())
                                Muted(proxy.kind.label)
                            }
                            GlyphButton(R.drawable.ic_edit, R.string.proxy_edit) { editing = proxy }
                            EngineGlyph(Fn.DELETE_PROXY, R.drawable.ic_delete, R.string.action_delete) { deleting = proxy }
                        }
                        if (proxy.active) StatusLabel(R.drawable.ic_check_circle, stringResource(R.string.proxy_in_use), success)
                        state.latency[proxy.id]?.let { Muted(stringResource(R.string.proxy_result, it.ms.toString(), format.clock(it.at))) }
                        Actions {
                            EngineButton(Fn.TEST_PROXY, R.string.proxy_test) { vm.store.execute(Command.TestProxy(proxy.id)) }
                            if (!proxy.active) EngineButton(Fn.USE_PROXY, R.string.proxy_use) { vm.store.execute(Command.UseProxy(proxy.id)) }
                        }
                    }
                }
                if (state.latency.isNotEmpty()) item { Muted(stringResource(R.string.proxy_result_note)) }
            }
        }
    }
    editing?.let { proxy -> ProxySheet(proxy) { editing = null } }
    deleting?.let { proxy ->
        Confirm(
            stringResource(R.string.proxy_delete_confirm, proxy.host), stringResource(R.string.proxy_delete_body), R.string.action_delete, Fn.DELETE_PROXY,
            onDismiss = { deleting = null },
        ) { vm.store.execute(Command.DeleteProxy(proxy.id)) }
    }
}

@Composable
private fun ProxySheet(proxy: ProxyServer, onDismiss: () -> Unit) {
    val vm = LocalVm.current
    var kind by remember { mutableStateOf(proxy.kind) }
    var host by remember { mutableStateOf(proxy.host) }
    var port by remember { mutableStateOf(proxy.port.toString()) }
    var user by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    val mtproto = kind == ProxyKind.Mtproto
    val hostProblem = Validate.host(host)
    val portProblem = Validate.port(port)
    // MTProto servers cannot be used without their secret. It is never read back from the engine.
    val ready = hostProblem == null && portProblem == null && (!mtproto || password.isNotBlank())
    Sheet(stringResource(if (proxy.id.isEmpty()) R.string.proxy_add else R.string.proxy_edit), onDismiss) {
        Muted(stringResource(R.string.proxy_kind))
        Choice(ProxyKind.entries.map { it to it.label }, kind) { kind = it }
        Input(host, { host = it.trim() }, R.string.proxy_host, problem = hostProblem, keyboard = KeyboardType.Uri)
        Input(port, { port = it.filter(Char::isDigit).take(5) }, R.string.proxy_port, problem = portProblem, keyboard = KeyboardType.Number)
        if (!mtproto) Input(user, { user = it }, R.string.proxy_user)
        Input(password, { password = it }, if (mtproto) R.string.proxy_secret else R.string.proxy_password, secret = true)
        EngineButton(Fn.SAVE_PROXY, R.string.action_save, Modifier.fillMaxWidth(), Kind.Primary, enabled = ready) {
            onDismiss()
            val saved = proxy.copy(kind = kind, host = host, port = port.toInt())
            vm.store.execute(Command.SaveProxy(saved, if (mtproto) "" else user, Secret(password)))
        }
    }
}

@Composable
fun SettingsScreen(onBack: () -> Unit, go: (String) -> Unit) {
    val vm = LocalVm.current
    val stored by vm.settings.collectAsStateWithLifecycle()
    var task by remember { mutableStateOf<KeyTask?>(null) }
    val settings = stored ?: return
    Screen(stringResource(R.string.settings_title), onBack) {
        Page {
            item { Appearance(settings, vm::setSettings) }
            item { Security(settings, vm::setSettings) }
            item {
                Panel {
                    SectionTitle(R.string.settings_config)
                    Actions {
                        KeyButton(KeyTask.Export) { task = it }
                        KeyButton(KeyTask.Import) { task = it }
                    }
                    MissingNote(Fn.EXPORT_CONFIG)
                }
            }
            item {
                Panel {
                    SectionTitle(R.string.settings_about)
                    Fact(R.string.diag_app_version, BuildConfig.VERSION_NAME)
                    Actions {
                        ActionButton(R.string.settings_licenses) { go(Route.LICENSES) }
                        ActionButton(R.string.nav_diagnostics, kind = Kind.Quiet) { go(Route.DIAGNOSTICS) }
                    }
                }
            }
        }
    }
    task?.let { KeySheet(it) { task = null } }
}

@Composable
private fun Appearance(settings: AppSettings, set: ((AppSettings) -> AppSettings) -> Unit) = Panel {
    val dynamic = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
    SectionTitle(R.string.settings_appearance)
    Muted(stringResource(R.string.settings_theme))
    Choice(ThemeMode.entries.map { it to stringResource(it.label) }, settings.theme) { value -> set { it.copy(theme = value) } }
    Toggle(R.string.settings_dynamic, settings.dynamicColor && dynamic, if (dynamic) null else stringResource(R.string.settings_dynamic_note), enabled = dynamic) { on ->
        set { it.copy(dynamicColor = on) }
    }
    Muted(stringResource(R.string.settings_palette))
    if (settings.dynamicColor && dynamic) Muted(stringResource(R.string.settings_palette_dynamic_note))
    Choice(Accent.entries.map { it to stringResource(it.label) }, settings.accent, enabled = !(settings.dynamicColor && dynamic)) { value ->
        set { it.copy(accent = value) }
    }
    Muted(stringResource(R.string.settings_language))
    Choice(Language.entries.map { it to stringResource(it.label) }, settings.language) { value -> set { it.copy(language = value) } }
    Toggle(R.string.settings_reduce_motion, settings.reduceMotion) { on -> set { it.copy(reduceMotion = on) } }
}

@Composable
private fun Security(settings: AppSettings, set: ((AppSettings) -> AppSettings) -> Unit) = Panel {
    val app = LocalVm.current.app
    val canLock = AppLock.available(LocalContext.current)
    val key by produceState<KeystoreManager.Status?>(null) { value = withContext(Dispatchers.IO) { app.keys.status() } }
    SectionTitle(R.string.settings_security)
    Toggle(
        R.string.settings_app_lock, settings.appLock, stringResource(if (canLock) R.string.settings_app_lock_note else R.string.lock_unavailable),
        enabled = canLock || settings.appLock,
    ) { on -> set { it.copy(appLock = on) } }
    if (settings.appLock) Muted(stringResource(R.string.lock_background))
    Toggle(R.string.settings_secure_screen, settings.secureScreen, stringResource(R.string.settings_secure_screen_note)) { on -> set { it.copy(secureScreen = on) } }
    Text(stringResource(R.string.settings_protection), style = MaterialTheme.typography.bodyLarge)
    when (key) {
        KeystoreManager.Status.None -> Muted(stringResource(R.string.protection_none))
        KeystoreManager.Status.Stored -> Muted(stringResource(R.string.protection_keystore))
        KeystoreManager.Status.Lost -> StatusLabel(R.drawable.ic_error, stringResource(R.string.protection_lost), MaterialTheme.colorScheme.error)
        null -> Muted(stringResource(R.string.state_loading))
    }
}

private const val DIAGNOSTIC_LOG_LIMIT = 100

@Composable
fun DiagnosticsScreen(onBack: () -> Unit) {
    val vm = LocalVm.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val state by vm.state.collectAsStateWithLifecycle()
    val format = rememberFormat()
    val check = state.selfCheck
    val engineLog = state[Query.EngineLog]
    LaunchedEffect(Unit) {
        vm.store.load(Query.EngineLog)
        vm.store.selfCheck()
    }
    val native = when {
        "arm64-v8a" !in Build.SUPPORTED_ABIS -> R.string.diag_native_missing
        check?.engineVersion != null -> R.string.diag_native_ok
        else -> R.string.diag_native_fail
    }
    val facts = listOf(
        R.string.diag_app_version to "${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})",
        R.string.diag_engine_version to (check?.engineVersion ?: stringResource(R.string.state_not_measured)),
        R.string.diag_contract to BuildConfig.CONTRACT_VERSION,
        R.string.diag_platform to "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})",
        R.string.diag_abi to Build.SUPPORTED_ABIS.joinToString(),
        R.string.diag_native to stringResource(native),
        R.string.diag_functions to stringResource(R.string.diag_functions_value, Fn.all.count(vm.store::provides).toString(), Fn.all.size.toString()),
    ).map { (name, value) -> Triple(name, stringResource(name), value) }
    // Keep diagnostics rendering bounded; the app state retains a larger ring buffer for recent history.
    fun lines(log: List<LogLine>) = log.sortedByDescending { it.at }.take(DIAGNOSTIC_LOG_LIMIT).map { "${format.clock(it.at)}  ${it.text}" }
    val appLog = state.log.asReversed()
    val log = lines(appLog)
    val appLogLimitNote = if (appLog.size > log.size) stringResource(R.string.diag_logs_limited, log.size, appLog.size) else null
    val engineLogLines = engineLog.data
    val engineLines = engineLogLines?.let(::lines)
    val engineLogLimitNote = if (engineLogLines != null && engineLines != null && engineLogLines.size > engineLines.size) {
        stringResource(R.string.diag_logs_limited, engineLines.size, engineLogLines.size)
    } else null
    Screen(
        stringResource(R.string.diag_title), onBack,
        actions = {
            GlyphButton(R.drawable.ic_content_copy, R.string.diag_copy) {
                context.copyText((facts.map { "${it.second}: ${it.third}" } + "" + listOfNotNull(appLogLimitNote) + log + "" + listOfNotNull(engineLogLimitNote) + engineLines.orEmpty()).joinToString("\n"), sensitive = false)
                vm.store.notify(Effect.Notify(R.string.diag_copied))
            }
        },
    ) {
        Page {
            item { Panel { facts.forEach { Fact(it.first, it.third) } } }
            item { ActionButton(R.string.diag_self_check, icon = R.drawable.ic_refresh) { scope.launch { vm.store.selfCheck() } } }
            if (check != null) {
                item {
                    Panel {
                        CheckLine(stringResource(R.string.diag_data_writable), if (check.dataWritable) "ok" else "error")
                        CheckLine(stringResource(R.string.diag_cache_writable), if (check.cacheWritable) "ok" else "error")
                        // The two folders are already listed above.
                        check.components.filter { it.name != "data_dir" && it.name != "cache_dir" }.forEach { CheckLine(partName(it.name), it.status) }
                    }
                }
            }
            item {
                SectionTitle(R.string.diag_logs)
                Muted(stringResource(if (log.isEmpty()) R.string.diag_logs_empty else R.string.diag_logs_note))
                if (appLogLimitNote != null) Muted(appLogLimitNote)
            }
            items(log) { Text(it, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall) }
            item {
                SectionTitle(R.string.diag_engine_log)
                if (engineLogLimitNote != null) Muted(engineLogLimitNote)
                when {
                    engineLines?.isEmpty() == true -> Muted(stringResource(R.string.diag_logs_empty))
                    engineLines == null && engineLog.error != null -> Muted(stringResource(R.string.diag_engine_log_missing))
                    engineLines == null -> Muted(stringResource(R.string.state_loading))
                }
            }
            items(engineLines.orEmpty()) { Text(it, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall) }
        }
    }
}

/** Known engine parts get a readable name. A part this version does not know keeps its own. */
@Composable
private fun partName(name: String) = when (name) {
    "database" -> stringResource(R.string.storage_database)
    "mtproto" -> stringResource(R.string.diag_part_mtproto)
    else -> name
}

@Composable
private fun CheckLine(name: String, status: String) = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
    Text(name, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
    when (status) {
        "ok" -> StatusLabel(R.drawable.ic_check_circle, stringResource(R.string.diag_check_ok), success)
        "not_wired" -> StatusLabel(R.drawable.ic_info, stringResource(R.string.diag_check_not_wired), MaterialTheme.colorScheme.onSurfaceVariant)
        else -> StatusLabel(R.drawable.ic_error, stringResource(R.string.diag_check_failed), MaterialTheme.colorScheme.error)
    }
}

@Composable
fun LicensesScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    val blocks by produceState<List<Markdown.Block>>(emptyList()) {
        value = withContext(Dispatchers.IO) {
            listOf("NOTICE-UI.md", "NOTICE-CORE.md").flatMap { name -> Markdown.parse(context.assets.open(name).bufferedReader().use { it.readText() }) }
        }
    }
    Screen(stringResource(R.string.settings_licenses), onBack) { Page { items(blocks) { MarkdownBlock(it) } } }
}
