package id.telrus.drive.core

import java.io.File
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.withContext

/**
 * Production gateway over the generated UniFFI bindings.
 *
 * `drive-ffi` 0.1.0 exports no contract method yet, so [provided] is empty and every call reports
 * `NotImplemented` with the name of the missing method. When the core exports a method, map it
 * here and add its name to [provided]. Nothing else in the app has to change.
 */
class UniFFIEngineGateway(
    private val dataDir: File,
    private val cacheDir: File,
    private val loadNative: () -> Unit = { uniffi.drive_ffi.uniffiEnsureInitialized() },
) : CoreEngineGateway {
    private val provided: Set<String> = emptySet()

    override fun provides(function: String) = function in provided

    override suspend fun <T> query(query: Query<T>): T = throw EngineException(UiError.notProvided(query.function))

    override suspend fun execute(command: Command): Reply = throw EngineException(UiError.notProvided(command.function))

    override suspend fun selfCheck(): SelfCheck = withContext(Dispatchers.IO) {
        SelfCheck(
            engineVersion = null,
            dataWritable = writable(dataDir),
            cacheWritable = writable(cacheDir),
            components = listOf(
                ComponentStatus(NATIVE, if (loadsNative()) OK else FAILED),
                ComponentStatus("database", NOT_WIRED),
                ComponentStatus("mtproto", NOT_WIRED),
            ),
        )
    }

    override val events: Flow<EngineEvent> = emptyFlow()

    override fun shutdown() = Unit

    /** A library that is missing or was built for another ABI throws a [LinkageError]. */
    private fun loadsNative() = try {
        loadNative()
        true
    } catch (_: LinkageError) {
        false
    } catch (e: CancellationException) {
        throw e
    } catch (_: RuntimeException) {
        false
    }

    private fun writable(dir: File) = try {
        dir.mkdirs()
        val probe = File.createTempFile("check", null, dir)
        probe.delete()
    } catch (_: IOException) {
        false
    }

    companion object {
        const val NATIVE = "native"
        const val OK = "ok"
        const val NOT_WIRED = "not_wired"
        const val FAILED = "failed"
    }
}
