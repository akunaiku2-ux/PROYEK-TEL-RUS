package id.telrus.drive.core

import android.os.Build
import id.telrus.drive.BuildConfig
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.withContext
import uniffi.drive_ffi.DriveFfiException
import uniffi.drive_ffi.EngineEventListener
import uniffi.drive_ffi.EngineHandle
import uniffi.drive_ffi.FfiAuthState
import uniffi.drive_ffi.FfiBotInfo
import uniffi.drive_ffi.FfiChannelInfo
import uniffi.drive_ffi.FfiDriveConfig
import uniffi.drive_ffi.FfiEngineEvent
import uniffi.drive_ffi.FfiMasterKeyProvider
import uniffi.drive_ffi.FfiQrPollResult

/**
 * Production gateway over the generated UniFFI bindings.
 *
 * Only operations implemented by the current UI adapter are advertised. The Android Keystore
 * supplies the database master key; the engine never creates an unprotected Android key file.
 */
class UniFFIEngineGateway(
    private val dataDir: File,
    private val cacheDir: File,
    private val loadNative: () -> Unit = { uniffi.drive_ffi.uniffiEnsureInitialized() },
    private val loadMasterKey: () -> ByteArray = {
        throw EngineException(UiError(ErrorCode.KeyUnavailable))
    },
    private val supportedFunctions: Set<String> = LIVE_FUNCTIONS,
) : CoreEngineGateway {
    private val engineLock = Any()

    @Volatile
    private var engine: EngineHandle? = null

    @Volatile
    private var nativeLoaded = false

    override fun provides(function: String) = function in supportedFunctions

    override suspend fun <T> query(query: Query<T>): T = withContext(Dispatchers.IO) {
        if (!provides(query.function)) throw EngineException(UiError.notProvided(query.function))
        val live = requireEngine()
        @Suppress("UNCHECKED_CAST")
        (when (query) {
            Query.Channels -> live.listChannels().map { it.toUiChannel() }
            Query.Bots -> live.listBots().map { it.toUiBot() }
            else -> throw EngineException(UiError.notProvided(query.function))
        }) as T
    }

    override suspend fun execute(command: Command): Reply = withContext(Dispatchers.IO) {
        if (!provides(command.function)) throw EngineException(UiError.notProvided(command.function))
        val live = requireEngine()
        when (command) {
            is Command.SetApi -> ffiCall { live.setApiCredentials(command.id, command.hash.value) }
            is Command.StartPhone -> ffiCallSuspend { live.startPhoneLogin(command.phone.value) }
            is Command.SubmitCode -> ffiCallSuspend { live.submitLoginCode(command.code.value) }
            is Command.SubmitPassword -> ffiCallSuspend { live.submit2faPassword(command.password.value) }
            Command.ResendCode -> ffiCallSuspend { live.resendLoginCode() }
            Command.StartQr -> {
                val qr = ffiCallSuspend { live.startQrLogin() }
                return@withContext Reply.Qr(qr.handleId, Secret(qr.url), qr.expiresAt)
            }
            is Command.PollQr -> when (ffiCallSuspend { live.pollQrLogin(command.handle) }) {
                FfiQrPollResult.PENDING -> return@withContext Reply.QrPending
                FfiQrPollResult.EXPIRED -> throw EngineException(UiError(ErrorCode.AuthQr))
                FfiQrPollResult.AUTHORIZED -> return@withContext Reply.SignedIn
            }
            Command.CancelAuth -> ffiCallSuspend { live.cancelAuth() }
            is Command.CreateChannel -> ffiCall { live.createStorageChannel(command.title, command.about) }
            is Command.SetPrimary -> ffiCall { live.setPrimaryChannel(command.id) }
            is Command.SetRollover -> ffiCall { live.updateChannelRollover(command.channel, command.enabled, command.percent.toUInt()) }
            is Command.SetBotRate -> ffiCall { live.updateBotRateLimit(command.bot, command.intervalMs.toULong(), command.burst.toUInt()) }
            else -> throw EngineException(UiError.notProvided(command.function))
        }
        Reply.Done
    }

    override suspend fun selfCheck(): SelfCheck = withContext(Dispatchers.IO) {
        try {
            val report = ffiCall { requireEngine().selfCheck() }
            SelfCheck(
                engineVersion = report.engineVersion,
                dataWritable = report.dataDirWritable,
                cacheWritable = report.cacheDirWritable,
                components = report.components.map { ComponentStatus(it.name, it.status) },
            )
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            SelfCheck(
                engineVersion = null,
                dataWritable = writable(dataDir),
                cacheWritable = writable(cacheDir),
                components = listOf(
                    ComponentStatus(NATIVE, if (nativeLoaded) OK else FAILED),
                    ComponentStatus("database", FAILED),
                    ComponentStatus("mtproto", FAILED),
                ),
            )
        }
    }

    override val events: Flow<EngineEvent> = callbackFlow {
        val live = try {
            requireEngine()
        } catch (_: Exception) {
            close()
            return@callbackFlow
        }
        val listener = object : EngineEventListener {
            override fun onEvent(event: FfiEngineEvent) {
                if (event == FfiEngineEvent.EngineShutdown) {
                    close()
                } else {
                    event.toUiEvent()?.let { trySend(it) }
                }
            }
        }
        val subscription = live.subscribeEvents(listener)
        awaitClose { live.unsubscribeEvents(subscription) }
    }.flowOn(Dispatchers.IO)

    override fun shutdown() {
        synchronized(engineLock) {
            runCatching { engine?.shutdown() }
            engine = null
        }
    }

    private fun requireEngine(): EngineHandle = synchronized(engineLock) {
        engine ?: try {
            loadNative()
            nativeLoaded = true
            val config = FfiDriveConfig(
                dataDir = dataDir.absolutePath,
                cacheDir = cacheDir.absolutePath,
                deviceName = Build.MODEL?.takeIf { it.isNotBlank() }?.take(MAX_DEVICE_NAME) ?: "Android",
                appVersion = BuildConfig.VERSION_NAME,
                isPortable = false,
                masterKeyProvider = FfiMasterKeyProvider.EXTERNAL,
            )
            val created = ffiCall { EngineHandle.initialize(config) }
            try {
                val key = loadMasterKey()
                try {
                    ffiCall { created.supplyMasterKey(key) }
                } finally {
                    key.fill(0)
                }
                created.also { engine = it }
            } catch (e: Exception) {
                runCatching { created.shutdown() }
                throw e
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: EngineException) {
            throw e
        } catch (_: LinkageError) {
            throw EngineException(UiError(ErrorCode.Internal))
        } catch (_: Exception) {
            throw EngineException(UiError(ErrorCode.Internal))
        }
    }

    private fun writable(dir: File) = try {
        dir.mkdirs()
        val probe = File.createTempFile("check", null, dir)
        probe.delete()
    } catch (_: IOException) {
        false
    }

    private fun <T> ffiCall(call: () -> T): T = try {
        call()
    } catch (e: DriveFfiException) {
        throw e.asGatewayException()
    }

    private suspend fun <T> ffiCallSuspend(call: suspend () -> T): T = try {
        call()
    } catch (e: DriveFfiException) {
        throw e.asGatewayException()
    }

    private fun DriveFfiException.asGatewayException(): EngineException = when (this) {
        is DriveFfiException.Drive -> EngineException(UiError(code.toString().toUiErrorCode(), retryAfterSecs))
        is DriveFfiException.Panic -> EngineException(UiError(ErrorCode.Internal))
    }

    private fun ULong.toUiLong(): Long = toLong().takeIf { it >= 0 } ?: throw EngineException(UiError(ErrorCode.Internal))

    private fun String.toUiErrorCode(): ErrorCode = when (uppercase().filter(Char::isLetter)) {
        "INVALIDARGUMENT" -> ErrorCode.InvalidArgument
        "AUTHREQUIRED" -> ErrorCode.AuthRequired
        "AUTHCODE" -> ErrorCode.AuthCode
        "AUTHPASSWORD" -> ErrorCode.AuthPassword
        "AUTHQR" -> ErrorCode.AuthQr
        "NOTAUTHORIZED" -> ErrorCode.NotAuthorized
        "NETWORK" -> ErrorCode.Network
        "PROXY" -> ErrorCode.Proxy
        "DCMIGRATE" -> ErrorCode.DcMigrate
        "RPC" -> ErrorCode.Rpc
        "FLOODWAIT" -> ErrorCode.FloodWait
        "DATABASE" -> ErrorCode.Database
        "NOTFOUND" -> ErrorCode.NotFound
        "INTEGRITY" -> ErrorCode.Integrity
        "CRYPTO" -> ErrorCode.Crypto
        "KEYUNAVAILABLE" -> ErrorCode.KeyUnavailable
        "IO" -> ErrorCode.Io
        "PATHBLOCKED" -> ErrorCode.PathBlocked
        "CANCELLED" -> ErrorCode.Cancelled
        "SHUTDOWN" -> ErrorCode.Shutdown
        "CONFLICT" -> ErrorCode.Conflict
        "NOTIMPLEMENTED" -> ErrorCode.NotImplemented
        "UNSUPPORTED" -> ErrorCode.Unsupported
        else -> ErrorCode.Internal
    }

    private fun FfiEngineEvent.toUiEvent(): EngineEvent? = when (this) {
        is FfiEngineEvent.AuthStateChanged -> EngineEvent.AuthProgress(
            when (state) {
                FfiAuthState.LOGGED_OUT -> AuthProgressState.LoggedOut
                FfiAuthState.AWAITING_CODE -> AuthProgressState.AwaitingCode
                FfiAuthState.AWAITING_PASSWORD -> AuthProgressState.AwaitingPassword
                FfiAuthState.AWAITING_QR -> AuthProgressState.AwaitingQr
                FfiAuthState.AUTHORIZED -> AuthProgressState.Authorized
            },
        )
        is FfiEngineEvent.AccountChanged -> EngineEvent.AccountsChanged
        else -> null
    }

    internal fun FfiChannelInfo.toUiChannel() = Channel(
        id = channelId,
        title = title,
        primary = isPrimary,
        usedBytes = usedBytes.toUiLong(),
        capacityBytes = capacityBytes.toUiLong(),
        rollover = rolloverThresholdPct.toInt().takeIf { rolloverEnabled },
        lastSync = null,
    )

    internal fun FfiBotInfo.toUiBot(): Bot {
        val mappedState = when (state.lowercase()) {
            "active" -> BotState.Healthy
            "revoked", "banned" -> BotState.Revoked
            "retired" -> BotState.Removing
            "pending", "registering", "cooldown", "flood_wait", "degraded", "not_admin", "demoted", "offline", "disabled" -> BotState.Cold
            else -> throw EngineException(UiError(ErrorCode.Internal))
        }
        val cooldown = cooldownUntilMs.takeIf { it > 0uL && it < ULong.MAX_VALUE }?.div(1000uL)?.toUiLong()
        return Bot(
            id = botId,
            username = username,
            state = mappedState,
            waitUntil = cooldown,
            intervalMs = rateIntervalMs.toInt(),
            burst = rateBurst.toInt(),
        )
    }

    companion object {
        const val NATIVE = "native"
        const val FAILED = "failed"
        private const val MAX_DEVICE_NAME = 128
        private const val OK = "ok"
        private val LIVE_FUNCTIONS = setOf(
            Fn.SET_API,
            Fn.START_PHONE,
            Fn.SUBMIT_CODE,
            Fn.SUBMIT_PASSWORD,
            Fn.RESEND_CODE,
            Fn.START_QR,
            Fn.POLL_QR,
            Fn.CANCEL_AUTH,
            Fn.SET_BOT_RATE,
            Fn.CREATE_CHANNEL,
            Fn.SET_PRIMARY,
            Fn.SET_ROLLOVER,
            Query.Channels.function,
            Query.Bots.function,
        )
    }
}
