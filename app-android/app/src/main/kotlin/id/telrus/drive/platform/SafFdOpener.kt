package id.telrus.drive.platform

import android.content.ContentResolver
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import id.telrus.drive.core.EngineException
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.UiError
import java.io.FileNotFoundException

/**
 * Opens documents the user picked and lends their descriptor to the engine without copying.
 *
 * Contract: the engine borrows the descriptor during the call and this side closes it. The
 * descriptor is therefore never detached, and `use` closes it exactly once on every path.
 */
class SafFdOpener(private val resolver: ContentResolver, private val ownAuthority: String) {
    data class Source(val name: String, val size: Long)

    fun <T> lend(uri: Uri, block: (fd: Int, source: Source) -> T): T = lend(open(uri), uri, block)

    internal fun <T> lend(opened: ParcelFileDescriptor, uri: Uri, block: (fd: Int, source: Source) -> T): T = opened.use { descriptor ->
        val size = descriptor.statSize
        // Pipes and virtual documents have no size and cannot be resumed.
        if (!descriptor.fileDescriptor.valid() || size < 0) throw EngineException(UiError(ErrorCode.Unsupported))
        block(descriptor.fd, Source(name(uri), size))
    }

    /** Confirms that the document can be read before anything is queued. */
    fun check(uri: Uri): Source = lend(uri) { _, source -> source }

    private fun open(uri: Uri): ParcelFileDescriptor {
        // Another app must not make this one read its own files.
        if (uri.scheme != ContentResolver.SCHEME_CONTENT || uri.authority.isNullOrEmpty() || uri.authority == ownAuthority) {
            throw EngineException(UiError(ErrorCode.PathBlocked))
        }
        return try {
            resolver.openFileDescriptor(uri, "r")
        } catch (_: FileNotFoundException) {
            throw EngineException(UiError(ErrorCode.NotFound))
        } catch (_: SecurityException) {
            throw EngineException(UiError(ErrorCode.NotAuthorized))
        } catch (_: RuntimeException) {
            // Document providers are other apps and may fail in any way.
            throw EngineException(UiError(ErrorCode.Io))
        } ?: throw EngineException(UiError(ErrorCode.Io))
    }

    fun name(uri: Uri): String {
        val shown = try {
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
                if (it.moveToFirst() && !it.isNull(0)) it.getString(0) else null
            }
        } catch (_: RuntimeException) {
            null
        }
        return safeName(shown ?: uri.lastPathSegment.orEmpty())
    }

    companion object {
        /** Keeps only a plain file name, whatever the provider reported. */
        fun safeName(raw: String): String {
            val name = raw.substringAfterLast('/').substringAfterLast('\\').filterNot { it.isISOControl() }.replace("..", "_").trim()
            return name.take(255).ifEmpty { "file" }
        }
    }
}
