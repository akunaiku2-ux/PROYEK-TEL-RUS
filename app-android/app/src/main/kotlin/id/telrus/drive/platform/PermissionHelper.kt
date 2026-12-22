package id.telrus.drive.platform

import android.Manifest.permission.POST_NOTIFICATIONS
import android.Manifest.permission.READ_EXTERNAL_STORAGE
import android.Manifest.permission.READ_MEDIA_IMAGES
import android.Manifest.permission.READ_MEDIA_VIDEO
import android.Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat

enum class Access { Granted, Partial, Denied, NotNeeded }

/** Reads the real permission state. Nothing here asks for a permission. */
class PermissionHelper(private val context: Context, private val sdk: Int = Build.VERSION.SDK_INT) {
    private fun has(permission: String) = ContextCompat.checkSelfPermission(context, permission) == PERMISSION_GRANTED

    val mediaRequest: Array<String>
        get() = when {
            sdk >= 34 -> arrayOf(READ_MEDIA_IMAGES, READ_MEDIA_VIDEO, READ_MEDIA_VISUAL_USER_SELECTED)
            sdk == 33 -> arrayOf(READ_MEDIA_IMAGES, READ_MEDIA_VIDEO)
            else -> arrayOf(READ_EXTERNAL_STORAGE)
        }

    fun media(): Access = when {
        sdk < 33 -> if (has(READ_EXTERNAL_STORAGE)) Access.Granted else Access.Denied
        has(READ_MEDIA_IMAGES) && has(READ_MEDIA_VIDEO) -> Access.Granted
        sdk >= 34 && has(READ_MEDIA_VISUAL_USER_SELECTED) -> Access.Partial
        else -> Access.Denied
    }

    val asksForNotifications get() = sdk >= 33

    val notificationRequest get() = arrayOf(POST_NOTIFICATIONS)

    fun notifications(): Access = if (NotificationManagerCompat.from(context).areNotificationsEnabled()) Access.Granted else Access.Denied

    fun batteryUnrestricted(): Boolean =
        context.getSystemService(PowerManager::class.java)?.isIgnoringBatteryOptimizations(context.packageName) == true

    /** Folders the user granted through the system picker and that are still valid. */
    fun folders(): Int = context.contentResolver.persistedUriPermissions.count { it.isReadPermission }

    fun appSettings() = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))

    fun notificationSettings() = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)

    fun batterySettings() = Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)

    fun screenLockSettings() = Intent(Settings.ACTION_SECURITY_SETTINGS)
}
