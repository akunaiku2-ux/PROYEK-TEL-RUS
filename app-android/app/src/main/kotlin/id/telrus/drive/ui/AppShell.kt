package id.telrus.drive.ui

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ShortNavigationBar
import androidx.compose.material3.ShortNavigationBarItem
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.WideNavigationRail
import androidx.compose.material3.WideNavigationRailItem
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import id.telrus.drive.R
import id.telrus.drive.core.Format
import id.telrus.drive.ui.screens.AccountsScreen
import id.telrus.drive.ui.screens.BackupScreen
import id.telrus.drive.ui.screens.BotsScreen
import id.telrus.drive.ui.screens.ChannelsScreen
import id.telrus.drive.ui.screens.DiagnosticsScreen
import id.telrus.drive.ui.screens.EncryptionScreen
import id.telrus.drive.ui.screens.FilesScreen
import id.telrus.drive.ui.screens.LicensesScreen
import id.telrus.drive.ui.screens.MoreScreen
import id.telrus.drive.ui.screens.OfflineScreen
import id.telrus.drive.ui.screens.PermissionsScreen
import id.telrus.drive.ui.screens.PreviewScreen
import id.telrus.drive.ui.screens.ProxyScreen
import id.telrus.drive.ui.screens.SettingsScreen
import id.telrus.drive.ui.screens.SetupScreen
import id.telrus.drive.ui.screens.SignInScreen
import id.telrus.drive.ui.screens.StorageScreen
import id.telrus.drive.ui.screens.TransfersScreen
import id.telrus.drive.ui.screens.TrashScreen
import id.telrus.drive.ui.screens.WelcomeScreen
import id.telrus.drive.ui.theme.LocalReduceMotion

object Route {
    const val WELCOME = "welcome"
    const val SETUP = "setup"
    const val SIGN_IN = "signin"
    const val FILES = "files"
    const val TRANSFERS = "transfers"
    const val BACKUP = "backup"
    const val MORE = "more"
    const val ACCOUNTS = "accounts"
    const val BOTS = "bots"
    const val CHANNELS = "channels"
    const val ENCRYPTION = "encryption"
    const val TRASH = "trash"
    const val OFFLINE = "offline"
    const val STORAGE = "storage"
    const val PERMISSIONS = "permissions"
    const val PROXY = "proxy"
    const val SETTINGS = "settings"
    const val DIAGNOSTICS = "diagnostics"
    const val LICENSES = "licenses"
    const val PREVIEW = "preview"
}

private data class Tab(val route: String, @param:StringRes val label: Int, @param:DrawableRes val icon: Int, @param:DrawableRes val active: Int)

private val tabs = listOf(
    Tab(Route.FILES, R.string.nav_files, R.drawable.ic_folder, R.drawable.ic_folder_fill),
    Tab(Route.TRANSFERS, R.string.nav_transfers, R.drawable.ic_swap_vert, R.drawable.ic_swap_vert_fill),
    Tab(Route.BACKUP, R.string.nav_backup, R.drawable.ic_history, R.drawable.ic_history_fill),
    Tab(Route.MORE, R.string.nav_more, R.drawable.ic_more_horiz, R.drawable.ic_more_horiz),
)

/** Navigation of the whole app. [start] is only read once. */
@Composable
fun AppShell(vm: AppViewModel, start: String, nav: NavHostController = rememberNavController()) = CompositionLocalProvider(LocalVm provides vm) {
    val state by vm.state.collectAsStateWithLifecycle()
    val magnet by vm.magnet.collectAsStateWithLifecycle()
    val entry by nav.currentBackStackEntryAsState()
    val route = entry?.destination?.route
    val snackbar = remember { SnackbarHostState() }
    val resources = LocalResources.current

    LaunchedEffect(vm) {
        vm.store.notices.collect { notice ->
            val arg = notice.arg ?: notice.bytes?.let { Format(resources).bytes(it) }
            val text = if (arg == null) resources.getString(notice.text) else resources.getString(notice.text, arg)
            snackbar.showSnackbar(text, withDismissAction = notice.error, duration = if (notice.error) SnackbarDuration.Long else SnackbarDuration.Short)
        }
    }
    LaunchedEffect(magnet) { if (magnet != null) nav.navigate(Route.TRANSFERS) { launchSingleTop = true } }

    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        BoxWithConstraints {
            val wide = maxWidth >= 600.dp
            val showTabs = tabs.any { it.route == route }
            val select = { target: String ->
                nav.navigate(target) {
                    popUpTo(Route.FILES) { saveState = true }
                    launchSingleTop = true
                    restoreState = true
                }
            }
            val active = state.activeTransfers
            Row(Modifier.fillMaxSize()) {
                if (wide && showTabs) {
                    WideNavigationRail {
                        tabs.forEach { tab ->
                            WideNavigationRailItem(
                                selected = tab.route == route, onClick = { select(tab.route) }, icon = { TabIcon(tab, tab.route == route, active) },
                                label = { Text(stringResource(tab.label)) }, railExpanded = false,
                            )
                        }
                    }
                }
                Column(Modifier.weight(1f)) {
                    Box(
                        Modifier.weight(1f)
                            .then(if (!wide && showTabs) Modifier.consumeWindowInsets(WindowInsets.navigationBars) else Modifier)
                            .then(if (wide) Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.End)) else Modifier)
                            .imePadding(),
                    ) {
                        Destinations(vm, nav, rememberSaveable { start })
                        SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter))
                    }
                    if (!wide && showTabs) {
                        ShortNavigationBar {
                            tabs.forEach { tab ->
                                ShortNavigationBarItem(
                                    selected = tab.route == route, onClick = { select(tab.route) }, icon = { TabIcon(tab, tab.route == route, active) },
                                    label = { Text(stringResource(tab.label), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TabIcon(tab: Tab, selected: Boolean, active: Int) = BadgedBox(
    badge = { if (tab.route == Route.TRANSFERS && active > 0) Badge { Text(active.toString()) } },
) { Glyph(if (selected) tab.active else tab.icon) }

@Composable
private fun Destinations(vm: AppViewModel, nav: NavHostController, start: String) {
    val still = LocalReduceMotion.current
    val back: () -> Unit = { nav.popBackStack() }
    val go: (String) -> Unit = { nav.navigate(it) { launchSingleTop = true } }
    val finishWelcome = { target: String ->
        vm.setSettings { it.copy(welcomed = true) }
        nav.navigate(Route.FILES) { popUpTo(Route.WELCOME) { inclusive = true } }
        if (target != Route.FILES) nav.navigate(target)
    }
    NavHost(
        nav, start,
        enterTransition = { if (still) EnterTransition.None else fadeIn() + slideInHorizontally { it / 12 } },
        exitTransition = { if (still) ExitTransition.None else fadeOut() },
        popEnterTransition = { if (still) EnterTransition.None else fadeIn() },
        popExitTransition = { if (still) ExitTransition.None else fadeOut() + slideOutHorizontally { it / 12 } },
    ) {
        composable(Route.WELCOME) { WelcomeScreen(onSetup = { finishWelcome(Route.SETUP) }, onLater = { finishWelcome(Route.FILES) }) }
        composable(Route.SETUP) { SetupScreen(back, onSignIn = { go(Route.SIGN_IN) }) }
        composable(Route.SIGN_IN) { SignInScreen(back, onSetup = { go(Route.SETUP) }, onChannels = { go(Route.CHANNELS) }) }
        composable(Route.FILES) { FilesScreen(go) }
        composable(Route.TRANSFERS) { TransfersScreen() }
        composable(Route.BACKUP) { BackupScreen() }
        composable(Route.MORE) { MoreScreen(go) }
        composable(Route.ACCOUNTS) { AccountsScreen(back, onAdd = { go(Route.SIGN_IN) }) }
        composable(Route.BOTS) { BotsScreen(back) }
        composable(Route.CHANNELS) { ChannelsScreen(back) }
        composable(Route.ENCRYPTION) { EncryptionScreen(back) }
        composable(Route.TRASH) { TrashScreen(back) }
        composable(Route.OFFLINE) { OfflineScreen(back) }
        composable(Route.STORAGE) { StorageScreen(back) }
        composable(Route.PERMISSIONS) { PermissionsScreen(back) }
        composable(Route.PROXY) { ProxyScreen(back) }
        composable(Route.SETTINGS) { SettingsScreen(back, go) }
        composable(Route.DIAGNOSTICS) { DiagnosticsScreen(back) }
        composable(Route.LICENSES) { LicensesScreen(back) }
        composable(Route.PREVIEW) { PreviewScreen(back) }
    }
}
