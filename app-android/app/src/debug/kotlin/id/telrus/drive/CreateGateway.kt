package id.telrus.drive

import android.content.Context
import id.telrus.drive.core.CoreEngineGateway

/** Debug builds show sample data with a permanent banner. They install as a separate app. */
@Suppress("UNUSED_PARAMETER")
fun createGateway(context: Context): CoreEngineGateway = PreviewGateway(System.currentTimeMillis() / 1000)
