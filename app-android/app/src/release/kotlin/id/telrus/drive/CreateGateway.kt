package id.telrus.drive

import android.content.Context
import id.telrus.drive.core.CoreEngineGateway
import id.telrus.drive.core.UniFFIEngineGateway
import id.telrus.drive.platform.KeystoreManager
import java.io.File

fun createGateway(context: Context): CoreEngineGateway = UniFFIEngineGateway(
    dataDir = File(context.noBackupFilesDir, "engine"),
    cacheDir = File(context.cacheDir, "engine"),
    loadMasterKey = KeystoreManager.create(context)::loadOrCreate,
)
