package id.telrus.drive

import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import id.telrus.drive.platform.BiometricGate
import id.telrus.drive.platform.Language
import id.telrus.drive.platform.localized
import id.telrus.drive.ui.ActionButton
import id.telrus.drive.ui.AppShell
import id.telrus.drive.ui.AppViewModel
import id.telrus.drive.ui.Kind
import id.telrus.drive.ui.Message
import id.telrus.drive.ui.Route
import id.telrus.drive.ui.theme.TelRusTheme
import id.telrus.drive.ui.theme.isDark
import id.telrus.drive.work.TransferForegroundService
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking

class MainActivity : ComponentActivity() {
    private val vm: AppViewModel by viewModels { viewModelFactory { initializer { AppViewModel(application as DriveApp) } } }
    private lateinit var gate: BiometricGate
    private var language = Language.System

    override fun attachBaseContext(base: Context) {
        // Resources are needed before the first frame, so this small file is read here.
        language = runBlocking { (base.applicationContext as DriveApp).settings.settings.first().language }
        super.attachBaseContext(base.localized(language))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        gate = BiometricGate(this)
        if (savedInstanceState == null) vm.incoming(intent?.data)
        lifecycleScope.launch {
            val first = vm.settings.filterNotNull().first()
            vm.lock.configure(first.appLock, freshStart = savedInstanceState == null)
            vm.settings.filterNotNull().collect {
                vm.lock.configure(it.appLock, freshStart = false)
                window.setFlags(if (it.secureScreen) WindowManager.LayoutParams.FLAG_SECURE else 0, WindowManager.LayoutParams.FLAG_SECURE)
                if (it.language != language) recreate()
            }
        }
        lifecycleScope.launch {
            // Started only while visible, as Android requires.
            repeatOnLifecycle(Lifecycle.State.RESUMED) {
                vm.state.map { it.activeTransfers > 0 }.distinctUntilChanged().collect { busy ->
                    if (busy && !vm.store.isPreview) TransferForegroundService.start(this@MainActivity)
                }
            }
        }
        setContent {
            val settings by vm.settings.collectAsStateWithLifecycle()
            val lock by vm.lock.state.collectAsStateWithLifecycle()
            settings?.let { current ->
                val dark = isDark(current)
                LaunchedEffect(dark) {
                    val style = if (dark) SystemBarStyle.dark(Color.TRANSPARENT) else SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
                    enableEdgeToEdge(style, style)
                }
                TelRusTheme(current) {
                    val saved = rememberSaveableStateHolder()
                    if (lock.locked) {
                        val prompt = stringResource(R.string.lock_prompt)
                        LaunchedEffect(Unit) { unlock(prompt) }
                        LockScreen(lock.message?.let { stringResource(it) }) { unlock(prompt) }
                    } else {
                        // Keeps the open screen while the lock is shown in its place.
                        saved.SaveableStateProvider("app") { AppShell(vm, if (current.welcomed) Route.FILES else Route.WELCOME) }
                    }
                }
            }
        }
    }

    private fun unlock(prompt: String) = gate.ask(prompt) { error -> if (error == null) vm.lock.succeeded() else vm.lock.failed(error) }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        vm.incoming(intent.data)
    }

    override fun onStart() {
        super.onStart()
        vm.lock.returned()
        vm.resumed()
    }

    override fun onStop() {
        super.onStop()
        if (!isChangingConfigurations) vm.lock.left()
    }
}

@Composable
fun LockScreen(message: String?, onUnlock: () -> Unit) = Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
    Box(contentAlignment = Alignment.Center) {
        Message(R.drawable.ic_lock, stringResource(R.string.lock_title), message) {
            ActionButton(R.string.lock_action, kind = Kind.Primary, icon = R.drawable.ic_fingerprint, onClick = onUnlock)
        }
    }
}
