package id.telrus.drive.platform

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import androidx.core.net.toUri
import id.telrus.drive.core.EngineException
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.UiError
import id.telrus.drive.core.Validate
import java.io.File
import java.io.IOException
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.UUID

/** Starts another app. Returns false when no app can handle it. */
fun Context.open(intent: Intent): Boolean = try {
    startActivity(intent)
    true
} catch (_: ActivityNotFoundException) {
    false
} catch (_: SecurityException) {
    false
}

object ExternalPlayer {
    /** Only stream links of the engine and picked documents may leave the app. */
    fun intent(target: Uri, mime: String): Intent? {
        val document = target.scheme == "content"
        if (!document && !Validate.isStreamUrl(target.toString())) return null
        return Intent(Intent.ACTION_VIEW)
            .setDataAndType(target, mime.ifEmpty { "video/*" })
            .apply { if (document) addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION) }
    }
}

/** Reads from the engine's stream server. Refuses every other address. */
object StreamClient {
    fun copy(url: String, out: OutputStream, limit: Long) {
        if (!Validate.isStreamUrl(url)) throw EngineException(UiError(ErrorCode.PathBlocked))
        val connection = URL(url).openConnection() as HttpURLConnection
        connection.instanceFollowRedirects = false
        connection.connectTimeout = 10_000
        connection.readTimeout = 30_000
        try {
            when (connection.responseCode) {
                200 -> Unit
                403, 404, 410 -> throw EngineException(UiError(ErrorCode.NotFound))
                else -> throw EngineException(UiError(ErrorCode.Io))
            }
            connection.inputStream.use { input ->
                val buffer = ByteArray(64 * 1024)
                var left = limit
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    left -= read
                    if (left < 0) throw EngineException(UiError(ErrorCode.Unsupported))
                    out.write(buffer, 0, read)
                }
            }
        } catch (e: IOException) {
            throw EngineException(UiError(ErrorCode.Io)).apply { initCause(e) }
        } finally {
            connection.disconnect()
        }
    }
}

/** Temporary copies for the share sheet. They are removed at the next start. */
class ShareFolder(private val context: Context) {
    private val root = File(context.cacheDir, "shared")

    fun clear() {
        root.deleteRecursively()
    }

    /** Writes a copy with [write] and returns the share intent. */
    fun export(name: String, mime: String, write: (OutputStream) -> Unit): Intent {
        val folder = File(root, UUID.randomUUID().toString())
        val file = File(folder, SafFdOpener.safeName(name))
        try {
            folder.mkdirs()
            file.outputStream().use(write)
        } catch (e: EngineException) {
            folder.deleteRecursively()
            throw e
        } catch (e: IOException) {
            folder.deleteRecursively()
            throw EngineException(UiError(ErrorCode.Io)).apply { initCause(e) }
        }
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", file)
        val send = Intent(Intent.ACTION_SEND).setType(mime.ifEmpty { "application/octet-stream" }).putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        return Intent.createChooser(send, null)
    }
}

val myTelegram: Intent get() = Intent(Intent.ACTION_VIEW, "https://my.telegram.org".toUri())
