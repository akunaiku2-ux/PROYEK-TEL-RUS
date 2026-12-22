package id.telrus.drive

import android.content.Context
import id.telrus.drive.core.CoreEngineGateway
import id.telrus.drive.core.UniFFIEngineGateway

fun createGateway(context: Context): CoreEngineGateway = UniFFIEngineGateway(context.noBackupFilesDir, context.cacheDir)
