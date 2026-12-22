package id.telrus.drive.media

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.os.Build
import android.os.ParcelFileDescriptor
import androidx.core.graphics.createBitmap
import androidx.core.net.toUri
import id.telrus.drive.DriveApp
import id.telrus.drive.core.Command
import id.telrus.drive.core.EngineException
import id.telrus.drive.core.EngineStore
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.Reply
import id.telrus.drive.core.UiError
import id.telrus.drive.core.asUiError
import id.telrus.drive.platform.ExternalPlayer
import id.telrus.drive.platform.StreamClient
import id.telrus.drive.platform.open
import id.telrus.drive.ui.PreviewTarget
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.io.InputStream
import java.nio.ByteBuffer
import java.util.UUID
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

const val IMAGE_LIMIT = 64L * 1024 * 1024
const val PDF_LIMIT = 256L * 1024 * 1024
const val TEXT_LIMIT = 1024 * 1024
private const val LONGEST_SIDE = 4096
private const val PAGE_PIXELS = 12_000_000

private fun failure(code: ErrorCode) = EngineException(UiError(code))

/** Reads previews with fixed limits. Every function throws [EngineException] only. */
class Documents(private val app: DriveApp, private val store: EngineStore) {
    private val folder = File(app.cacheDir, "preview")

    /** Address for a player: a fresh stream link, or the picked document itself. */
    suspend fun playable(target: PreviewTarget): Uri = when (target) {
        is PreviewTarget.Local -> target.uri
        is PreviewTarget.Stored -> stream(target).url.value.toUri().also {
            if (ExternalPlayer.intent(it, target.mime) == null) throw failure(ErrorCode.PathBlocked)
        }
    }

    suspend fun stream(target: PreviewTarget.Stored, external: Boolean = false): Reply.Stream =
        ask(Command.StreamUrl(target.entry.id, external)) as? Reply.Stream ?: throw failure(ErrorCode.Internal)

    suspend fun text(target: PreviewTarget): String = when (target) {
        is PreviewTarget.Stored -> (ask(Command.TextPreview(target.entry.id)) as? Reply.Text)?.text ?: throw failure(ErrorCode.Internal)
        is PreviewTarget.Local -> io { decodeText(input(target.uri).use { it.readUpTo(TEXT_LIMIT + 1) }) }
    }

    suspend fun image(target: PreviewTarget): Bitmap {
        val bytes = when (target) {
            is PreviewTarget.Local -> io { input(target.uri).use { it.readUpTo(IMAGE_LIMIT.toInt() + 1) } }
            is PreviewTarget.Stored -> {
                val url = stream(target).url.value
                io { ByteArrayOutputStream().also { StreamClient.copy(url, it, IMAGE_LIMIT) }.toByteArray() }
            }
        }
        if (bytes.size > IMAGE_LIMIT) throw failure(ErrorCode.Unsupported)
        return io { decodeImage(bytes) }
    }

    suspend fun pdf(target: PreviewTarget): PdfPages = when (target) {
        is PreviewTarget.Local -> io { PdfPages.open(app.contentResolver.openFileDescriptor(target.uri, "r") ?: throw failure(ErrorCode.NotFound), null) }
        is PreviewTarget.Stored -> {
            val url = stream(target).url.value
            // The renderer needs a file it can jump around in. The copy goes away with the preview.
            io {
                folder.mkdirs()
                val copy = File(folder, UUID.randomUUID().toString())
                try {
                    copy.outputStream().use { StreamClient.copy(url, it, PDF_LIMIT) }
                    PdfPages.open(ParcelFileDescriptor.open(copy, ParcelFileDescriptor.MODE_READ_ONLY), copy)
                } catch (e: EngineException) {
                    copy.delete()
                    throw e
                }
            }
        }
    }

    private suspend fun ask(command: Command): Reply = store.call(command).getOrElse { throw EngineException(it.asUiError()) }

    private fun input(uri: Uri): InputStream = app.contentResolver.openInputStream(uri) ?: throw failure(ErrorCode.NotFound)

    private suspend fun <T> io(block: () -> T): T = withContext(Dispatchers.IO) {
        try {
            block()
        } catch (_: FileNotFoundException) {
            throw failure(ErrorCode.NotFound)
        } catch (_: IOException) {
            throw failure(ErrorCode.Io)
        } catch (_: SecurityException) {
            throw failure(ErrorCode.NotAuthorized)
        }
    }
}

/** Reads at most [limit] bytes, whatever size the source claims to have. */
fun InputStream.readUpTo(limit: Int): ByteArray {
    val out = ByteArrayOutputStream()
    val buffer = ByteArray(64 * 1024)
    while (out.size() < limit) {
        val read = read(buffer, 0, min(buffer.size, limit - out.size()))
        if (read < 0) break
        out.write(buffer, 0, read)
    }
    return out.toByteArray()
}

fun decodeText(bytes: ByteArray): String {
    if (bytes.size > TEXT_LIMIT || bytes.any { it == 0.toByte() }) throw failure(ErrorCode.Unsupported)
    return bytes.decodeToString()
}

/** Decodes at a reduced size, so a small file cannot expand to a huge bitmap. */
fun decodeImage(bytes: ByteArray): Bitmap {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        try {
            return ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(bytes))) { decoder, info, _ ->
                val longest = max(info.size.width, info.size.height)
                if (longest > LONGEST_SIDE) {
                    val scale = LONGEST_SIDE.toFloat() / longest
                    decoder.setTargetSize(max(1, (info.size.width * scale).toInt()), max(1, (info.size.height * scale).toInt()))
                }
            }
        } catch (_: IOException) {
            throw failure(ErrorCode.Unsupported)
        }
    }
    val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
    options.inJustDecodeBounds = false
    options.inSampleSize = sampleSize(options.outWidth, options.outHeight)
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options) ?: throw failure(ErrorCode.Unsupported)
}

/** Smallest power of two that brings the longest side under the limit. */
fun sampleSize(width: Int, height: Int): Int {
    var sample = 1
    while (max(width, height) / sample > LONGEST_SIDE) sample *= 2
    return sample
}

/** One open PDF. Android renders one page at a time, so calls are serialized. */
class PdfPages private constructor(private val renderer: PdfRenderer, private val copy: File?) : AutoCloseable {
    val count = renderer.pageCount
    private var closed = false

    /** Renders [index] as wide as [width], within a fixed number of pixels. */
    @Synchronized
    fun render(index: Int, width: Int): Bitmap? {
        if (closed) return null
        return renderer.openPage(index).use { page ->
            val wanted = width.toDouble() / page.width
            val largest = sqrt(PAGE_PIXELS / (page.width.toDouble() * page.height))
            val scale = min(wanted, largest)
            createBitmap(max(1, (page.width * scale).toInt()), max(1, (page.height * scale).toInt())).also {
                it.eraseColor(android.graphics.Color.WHITE)
                page.render(it, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
            }
        }
    }

    @Synchronized
    override fun close() {
        if (closed) return
        closed = true
        renderer.close()
        copy?.delete()
    }

    companion object {
        fun open(descriptor: ParcelFileDescriptor, copy: File?): PdfPages = try {
            PdfPages(PdfRenderer(descriptor), copy)
        } catch (_: IOException) {
            descriptor.close()
            throw failure(ErrorCode.Unsupported)
        } catch (_: SecurityException) {
            // Password-protected documents.
            descriptor.close()
            throw failure(ErrorCode.Unsupported)
        }
    }
}
