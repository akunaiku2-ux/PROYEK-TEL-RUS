package id.telrus.drive.work

import android.content.Context
import android.os.BatteryManager
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequest
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import id.telrus.drive.DriveApp
import id.telrus.drive.core.BackupRule
import id.telrus.drive.core.Command
import id.telrus.drive.core.EngineStore
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.asUiError
import id.telrus.drive.platform.AppSettings
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.first

/** Mirrors the engine's backup rules as periodic work. The system picks the exact time. */
object BackupSchedule {
    private const val TAG = "backup"
    private const val RULE = "rule"

    fun request(rule: BackupRule, settings: AppSettings): PeriodicWorkRequest =
        PeriodicWorkRequestBuilder<BackupWorker>(rule.intervalHours.coerceAtLeast(1).toLong(), TimeUnit.HOURS)
            .setConstraints(
                Constraints.Builder()
                    .setRequiredNetworkType(if (settings.backupWifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED)
                    .setRequiresCharging(settings.backupChargingOnly)
                    .build(),
            )
            .setInputData(workDataOf(RULE to rule.id))
            .addTag(TAG)
            .addTag(tag(rule.id))
            .build()

    private fun tag(rule: String) = "$TAG:$rule"

    /** Only call this with a list the engine returned, never after a failed read. */
    suspend fun sync(context: Context, rules: List<BackupRule>, settings: AppSettings) {
        val work = WorkManager.getInstance(context)
        val wanted = rules.filter { it.enabled }
        val names = wanted.map { tag(it.id) }.toSet()
        val current = work.getWorkInfosByTagFlow(TAG).first().filterNot { it.state.isFinished }.flatMap { it.tags }.filter { it.startsWith("$TAG:") }
        (current.toSet() - names).forEach(work::cancelUniqueWork)
        wanted.forEach { work.enqueueUniquePeriodicWork(tag(it.id), ExistingPeriodicWorkPolicy.UPDATE, request(it, settings)) }
    }

    suspend fun run(store: EngineStore, rule: String?, battery: Int, charging: Boolean, settings: AppSettings): Outcome {
        if (rule == null) return Outcome.Failed
        if (!charging && battery in 0 until settings.backupMinBattery) return Outcome.Later
        val error = store.call(Command.BackupNow(rule)).exceptionOrNull()?.asUiError() ?: return Outcome.Started
        return when {
            // The same rule is still uploading, so a second run would duplicate it.
            error.code == ErrorCode.Conflict -> Outcome.Started
            error.retryable -> Outcome.Later
            else -> Outcome.Failed
        }
    }

    fun ruleOf(params: WorkerParameters) = params.inputData.getString(RULE)

    enum class Outcome { Started, Later, Failed }
}

class BackupWorker(context: Context, private val params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val app = applicationContext as DriveApp
        val battery = applicationContext.getSystemService(BatteryManager::class.java)
        val outcome = BackupSchedule.run(
            store = app.store,
            rule = BackupSchedule.ruleOf(params),
            battery = battery.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY),
            charging = battery.isCharging,
            settings = app.settings.settings.first(),
        )
        return when (outcome) {
            BackupSchedule.Outcome.Started -> Result.success()
            BackupSchedule.Outcome.Later -> Result.retry()
            BackupSchedule.Outcome.Failed -> Result.failure()
        }
    }
}
