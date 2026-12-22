package id.telrus.drive.work

import android.app.ForegroundServiceStartNotAllowedException
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import id.telrus.drive.DriveApp
import id.telrus.drive.MainActivity
import id.telrus.drive.R
import id.telrus.drive.core.AppState
import id.telrus.drive.core.Command
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Format
import id.telrus.drive.core.TransferState
import id.telrus.drive.platform.localized
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.sample
import kotlinx.coroutines.launch

/**
 * Keeps the process alive while transfers run and shows their progress. The engine does the
 * work, this service only observes it, so there is never a second copy of a transfer.
 */
class TransferForegroundService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private lateinit var app: DriveApp

    override fun onBind(intent: Intent?) = null

    @OptIn(FlowPreview::class)
    override fun onCreate() {
        super.onCreate()
        app = application as DriveApp
        val manager = getSystemService(NotificationManager::class.java)
        try {
            val type = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0
            ServiceCompat.startForeground(this, ID, notification(this, app.store.state.value, app.store::provides), type)
        } catch (e: IllegalStateException) {
            // Android refused because the app is in the background. Transfers keep their state in the engine.
            if (Build.VERSION.SDK_INT >= 31 && e !is ForegroundServiceStartNotAllowedException) throw e
            stopSelf()
            return
        }
        scope.launch {
            app.store.state.map(::Shown).distinctUntilChanged().combine(app.settings.settings.map { it.language }.distinctUntilChanged()) { s, l -> s to l }
                .sample(500).collect { (shown, language) ->
                    if (shown.active == 0) stopSelf() else manager.notify(ID, notification(localized(language), app.store.state.value, app.store::provides))
                }
        }
        if (app.store.state.value.activeTransfers == 0) stopSelf()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == PAUSE) app.store.execute(Command.PauseAll)
        return START_NOT_STICKY
    }

    /** Android 15 limits this service type to six hours a day. */
    override fun onTimeout(startId: Int, fgsType: Int) {
        app.store.execute(Command.PauseAll)
        stopSelf()
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    /** The parts of the state that change the notification. */
    private data class Shown(val active: Int, val percent: Int) {
        constructor(state: AppState) : this(state.activeTransfers, ((progress(state) ?: 0f) * 100).toInt())
    }

    companion object {
        private const val ID = 1
        private const val CHANNEL = "transfers"
        private const val PAUSE = "id.telrus.drive.PAUSE"

        /** Must be called while the app is visible. */
        fun start(context: Context) {
            context.startForegroundService(Intent(context, TransferForegroundService::class.java))
        }

        /** Combined progress of the running transfers, or null while any size is unknown. */
        fun progress(state: AppState): Float? {
            val running = state.transfers.filter { it.state.canPause }
            val total = running.sumOf { it.total ?: return null }
            return if (total > 0) (running.sumOf { it.done }.toDouble() / total).coerceIn(0.0, 1.0).toFloat() else null
        }

        fun notification(context: Context, state: AppState, provides: (String) -> Boolean): Notification {
            val channel = NotificationChannel(CHANNEL, context.getString(R.string.notif_channel), NotificationManager.IMPORTANCE_LOW)
            channel.description = context.getString(R.string.notif_channel_note)
            context.getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
            val open = PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
            val fraction = progress(state)
            val speed = state.transfers.filter { it.state == TransferState.Running }.sumOf { it.speed }
            // File names stay out of the notification because it can show on the lock screen.
            val builder = NotificationCompat.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_swap_vert)
                .setContentTitle(context.getString(R.string.notif_running, state.activeTransfers.toString()))
                .setContentText(Format(context.resources).speed(speed))
                .setProgress(100, ((fraction ?: 0f) * 100).toInt(), fraction == null)
                .setContentIntent(open)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setCategory(NotificationCompat.CATEGORY_PROGRESS)
            if (provides(Fn.PAUSE_ALL)) builder.addAction(0, context.getString(R.string.transfer_pause_all), pause(context))
            return builder.build()
        }

        private fun pause(context: Context) = PendingIntent.getService(
            context, 0, Intent(context, TransferForegroundService::class.java).setAction(PAUSE), PendingIntent.FLAG_IMMUTABLE,
        )
    }
}
