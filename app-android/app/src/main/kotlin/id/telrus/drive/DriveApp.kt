package id.telrus.drive

import android.app.Application
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.preferencesDataStoreFile
import id.telrus.drive.core.CoreEngineGateway
import id.telrus.drive.core.EngineStore
import id.telrus.drive.core.Query
import id.telrus.drive.platform.KeystoreManager
import id.telrus.drive.platform.PermissionHelper
import id.telrus.drive.platform.SafFdOpener
import id.telrus.drive.platform.SettingsStore
import id.telrus.drive.platform.ShareFolder
import id.telrus.drive.platform.onlineFlow
import id.telrus.drive.work.BackupSchedule
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/** Owns everything that outlives a screen. */
class DriveApp : Application() {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    private val gateway: CoreEngineGateway by lazy { createGateway(this) }
    val store: EngineStore by lazy { EngineStore(gateway, scope) }
    val settings: SettingsStore by lazy {
        SettingsStore(PreferenceDataStoreFactory.create(scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)) { preferencesDataStoreFile("settings") })
    }
    val keys: KeystoreManager by lazy { KeystoreManager.create(this) }
    val permissions: PermissionHelper by lazy { PermissionHelper(this) }
    val documents: SafFdOpener by lazy { SafFdOpener(contentResolver, "$packageName.files") }
    val shares: ShareFolder by lazy { ShareFolder(this) }

    override fun onCreate() {
        super.onCreate()
        scope.launch(Dispatchers.IO) {
            shares.clear()
            // Left over when the process was stopped during a PDF preview.
            File(cacheDir, "preview").deleteRecursively()
        }
        scope.launch { onlineFlow(this@DriveApp).collect(store::setOnline) }
        scope.launch {
            // Only a list the engine returned may change the schedule.
            val rules = store.state.map { it[Query.BackupRules].data }.filterNotNull().distinctUntilChanged()
            rules.combine(settings.settings.distinctUntilChanged()) { list, chosen -> list to chosen }
                .collect { (list, chosen) -> BackupSchedule.sync(this@DriveApp, list, chosen) }
        }
    }
}
