package id.telrus.drive

import android.Manifest
import android.app.Application
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Intent
import android.content.res.Configuration
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import androidx.biometric.BiometricPrompt
import androidx.core.net.toUri
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import id.telrus.drive.core.EngineException
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.Format
import id.telrus.drive.core.UiError
import id.telrus.drive.core.textRes
import id.telrus.drive.media.TEXT_LIMIT
import id.telrus.drive.media.decodeText
import id.telrus.drive.media.readUpTo
import id.telrus.drive.media.sampleSize
import id.telrus.drive.platform.Accent
import id.telrus.drive.platform.Access
import id.telrus.drive.platform.AppLock
import id.telrus.drive.platform.AppSettings
import id.telrus.drive.platform.ExternalPlayer
import id.telrus.drive.platform.KeystoreManager
import id.telrus.drive.platform.Language
import id.telrus.drive.platform.PermissionHelper
import id.telrus.drive.platform.SafFdOpener
import id.telrus.drive.platform.SettingsStore
import id.telrus.drive.platform.StreamClient
import id.telrus.drive.platform.ThemeMode
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileNotFoundException
import java.time.ZoneOffset
import java.util.Locale
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Document provider of another app. */
class SampleProvider : ContentProvider() {
    var file: File? = null
    var problem: Exception? = null
    var given: ParcelFileDescriptor? = null

    override fun onCreate() = true
    override fun getType(uri: Uri) = "text/plain"
    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor? {
        problem?.let { throw it }
        given = ParcelFileDescriptor.open(file ?: throw FileNotFoundException(), ParcelFileDescriptor.MODE_READ_ONLY)
        return given
    }

    override fun query(uri: Uri, projection: Array<String>?, selection: String?, selectionArgs: Array<String>?, sortOrder: String?): Cursor =
        MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME)).apply { addRow(arrayOf("../shown name.txt")) }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<String>?) = 0
}

@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class)
class PlatformTest {
    @get:Rule
    val folder = TemporaryFolder()
    private val app: Application get() = RuntimeEnvironment.getApplication()

    private fun resources(tag: String) =
        app.createConfigurationContext(Configuration(app.resources.configuration).apply { setLocale(Locale.forLanguageTag(tag)) }).resources

    private fun code(block: () -> Unit) = assertThrows(EngineException::class.java) { block() }.error.code

    @Test
    fun `every error has its own sentence in both languages`() {
        val english = ErrorCode.entries.map { resources("en").getString(UiError(it).textRes) }
        val indonesian = ErrorCode.entries.map { resources("id").getString(UiError(it).textRes) }
        assertEquals(ErrorCode.entries.size, english.toSet().size)
        assertEquals(ErrorCode.entries.size, indonesian.toSet().size)
        english.zip(indonesian).forEach { (en, id) -> assertNotEquals(en, id) }
        // Names such as FloodWait are for the log, not for people.
        val internal = ErrorCode.entries.map { it.name }.filter { name -> name.count(Char::isUpperCase) > 1 }
        (english + indonesian).forEach { text -> assertTrue(text, internal.none { it in text }) }
    }

    @Test
    fun `both languages define the same keys and placeholders`() {
        val rows = File(System.getProperty("telrus.strings")!!).readLines().filter { it.isNotBlank() && !it.startsWith("#") }.map { it.split("|").map(String::trim) }
        assertTrue(rows.size > 400)
        assertEquals(rows.size, rows.map { it[0] }.toSet().size)
        for (row in rows) {
            assertEquals(row[0], 3, row.size)
            assertTrue(row[0], row[1].isNotEmpty() && row[2].isNotEmpty())
            fun marks(text: String) = Regex("\\{\\d}").findAll(text).map { it.value }.toSet()
            assertEquals(row[0], marks(row[1]), marks(row[2]))
        }
    }

    @Test
    fun `cooldown and sizes read naturally in both languages`() {
        val en = Format(resources("en"), ZoneOffset.UTC)
        val id = Format(resources("id"), ZoneOffset.UTC)
        assertNotEquals(en.duration(5), id.duration(5))
        assertTrue(en.duration(3_723).let { "1" in it && "2" in it })
        assertFalse("0" in en.duration(120))
        assertEquals("1.5 MB", en.bytes(1_572_864))
        assertEquals("1,5 MB", id.bytes(1_572_864))
        assertEquals("1.0 MB", en.bytes(1_048_575))
        assertEquals("99.9%", en.percent(0.99999f))
        assertEquals("100%", en.percent(1f))
        assertEquals("2027-01-15 08:00", en.dateTime(NOW))
        assertEquals("15/01/2027 08.00", id.dateTime(NOW))
        assertEquals("1:02:09", en.position(3_729_000))
        assertEquals("3:07", en.position(187_000))
    }

    @Test
    fun `denied, partial and full media access are told apart`() {
        val shadow = shadowOf(app)
        val new = PermissionHelper(app, sdk = 36)
        assertEquals(Access.Denied, new.media())
        shadow.grantPermissions(Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
        assertEquals(Access.Partial, new.media())
        shadow.grantPermissions(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO)
        assertEquals(Access.Granted, new.media())
        val old = PermissionHelper(app, sdk = 28)
        assertEquals(Access.Denied, old.media())
        assertArrayEquals(arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE), old.mediaRequest)
        assertFalse(old.asksForNotifications)
    }

    @Test
    fun `borrowed descriptor is closed on success and on failure`() {
        val provider = Robolectric.buildContentProvider(SampleProvider::class.java).create("other.app").get()
        provider.file = folder.newFile("a.txt").apply { writeText("hello") }
        val opener = SafFdOpener(app.contentResolver, "own.files")
        val uri = "content://other.app/a".toUri()
        opener.lend(uri) { fd, source ->
            assertTrue(fd >= 0)
            assertEquals(SafFdOpener.Source("shown name.txt", 5), source)
        }
        assertFalse(provider.given!!.fileDescriptor.valid())
        assertThrows(IllegalStateException::class.java) { opener.lend(uri) { _, _ -> error("engine failed") } }
        assertFalse(provider.given!!.fileDescriptor.valid())
    }

    @Test
    fun `unusable documents are reported with a reason`() {
        val provider = Robolectric.buildContentProvider(SampleProvider::class.java).create("other.app").get()
        val opener = SafFdOpener(app.contentResolver, "own.files")
        val uri = "content://other.app/a".toUri()
        assertEquals(ErrorCode.NotFound, code { opener.check(uri) })
        provider.problem = SecurityException()
        assertEquals(ErrorCode.NotAuthorized, code { opener.check(uri) })
        provider.problem = IllegalStateException()
        assertEquals(ErrorCode.Io, code { opener.check(uri) })
        provider.problem = null
        assertEquals(ErrorCode.PathBlocked, code { opener.check("content://own.files/shared/a".toUri()) })
        assertEquals(ErrorCode.PathBlocked, code { opener.check("file:///data/data/id.telrus.drive/x".toUri()) })
    }

    /** Robolectric backs pipes with plain files, so the missing size is reported by hand. */
    @Test
    fun `document without a size is refused and closed`() {
        val file = folder.newFile("b.txt")
        var closed = 0
        val stream = object : ParcelFileDescriptor(ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)) {
            override fun getStatSize() = -1L
            override fun close() {
                closed++
                super.close()
            }
        }
        val opener = SafFdOpener(app.contentResolver, "own.files")
        assertEquals(ErrorCode.Unsupported, code { opener.lend(stream, "content://other.app/b".toUri()) { _, _ -> fail("lent to the engine") } })
        assertEquals(1, closed)
    }

    @Test
    fun `external player only receives loopback streams and picked documents`() {
        val intent = ExternalPlayer.intent("http://127.0.0.1:5000/s/token".toUri(), "video/mp4")!!
        assertEquals(Intent.ACTION_VIEW, intent.action)
        assertEquals("video/mp4", intent.type)
        assertEquals(0, intent.flags and Intent.FLAG_GRANT_READ_URI_PERMISSION)
        assertNotEquals(0, ExternalPlayer.intent("content://a/b".toUri(), "")!!.flags and Intent.FLAG_GRANT_READ_URI_PERMISSION)
        for (bad in listOf("https://example.org/a.mp4", "file:///sdcard/a.mp4", "http://127.0.0.1.example:80/x")) assertNull(bad, ExternalPlayer.intent(bad.toUri(), "video/mp4"))
        assertEquals(ErrorCode.PathBlocked, code { StreamClient.copy("http://example.org/x", ByteArrayOutputStream(), 10) })
    }

    @Test
    fun `settings survive a restart and unknown values fall back`() = runBlocking {
        val file = File(folder.root, "settings.preferences_pb")
        val wanted = AppSettings(ThemeMode.Black, true, Accent.Moss, Language.Indonesian, true, true, true, true, true, false, true, 40)
        suspend fun session(block: suspend (SettingsStore) -> Unit) {
            val job = Job()
            block(SettingsStore(PreferenceDataStoreFactory.create(scope = CoroutineScope(Dispatchers.IO + job)) { file }))
            job.cancelAndJoin()
        }
        session { store ->
            assertEquals(AppSettings(), store.settings.first())
            store.update { wanted }
        }
        session { assertEquals(wanted, it.settings.first()) }
        file.writeBytes(byteArrayOf(1, 2, 3))
        session { assertEquals(AppSettings(), it.settings.first()) }
    }

    @Test
    fun `lost wrapping key is reported and the stored key is never replaced`() {
        class Wrapping : KeystoreManager.WrappingKey {
            var key: SecretKey? = null
            override fun find() = key
            override fun create(): SecretKey = KeyGenerator.getInstance("AES").apply { init(256) }.generateKey().also { key = it }
        }
        val wrapping = Wrapping()
        val file = File(folder.root, "db.key")
        val keys = KeystoreManager(file, wrapping)
        assertEquals(KeystoreManager.Status.None, keys.status())
        val first = keys.loadOrCreate()
        assertEquals(32, first.size)
        assertArrayEquals(first, KeystoreManager(file, wrapping).loadOrCreate())
        assertEquals(KeystoreManager.Status.Stored, keys.status())
        val sealed = file.readBytes()
        assertFalse(String(sealed, Charsets.ISO_8859_1).contains(String(first, Charsets.ISO_8859_1)))
        wrapping.key = null
        assertEquals(KeystoreManager.Status.Lost, keys.status())
        assertEquals(ErrorCode.KeyUnavailable, code { keys.loadOrCreate() })
        assertArrayEquals(sealed, file.readBytes())
    }

    @Test
    fun `app lock returns after a break and keeps the reason of a failure`() {
        var now = 100L
        val lock = AppLock { now }
        lock.configure(on = true, freshStart = true)
        assertTrue(lock.state.value.locked)
        lock.failed(BiometricPrompt.ERROR_LOCKOUT)
        assertEquals(AppLock.State(true, R.string.lock_lockout), lock.state.value)
        lock.succeeded()
        lock.left()
        now += AppLock.GRACE_SECONDS - 1
        lock.returned()
        assertFalse(lock.state.value.locked)
        lock.left()
        now += AppLock.GRACE_SECONDS
        lock.returned()
        assertTrue(lock.state.value.locked)
        lock.configure(on = false, freshStart = false)
        assertFalse(lock.state.value.locked)
    }

    @Test
    fun `previews stop at their limits`() {
        assertEquals(10, ByteArrayInputStream(ByteArray(50)).readUpTo(10).size)
        assertEquals("héllo", decodeText("héllo".toByteArray()))
        assertEquals(ErrorCode.Unsupported, code { decodeText(ByteArray(TEXT_LIMIT + 1) { 65 }) })
        assertEquals(ErrorCode.Unsupported, code { decodeText(byteArrayOf(65, 0)) })
        assertEquals(1, sampleSize(4096, 10))
        assertEquals(4, sampleSize(12_000, 9_000))
    }

    @Test
    fun `only magnet links open the app from outside`() {
        fun handles(uri: String) = app.packageManager.resolveActivity(Intent(Intent.ACTION_VIEW, uri.toUri()).addCategory(Intent.CATEGORY_BROWSABLE).setPackage(app.packageName), 0)
        assertNotNull(handles("magnet:?xt=urn:btih:abc"))
        assertNull(handles("https://example.org"))
    }
}
