package id.telrus.drive.core

import androidx.annotation.StringRes
import id.telrus.drive.R

private fun maskPhone(phone: String): String {
    val digits = phone.filter(Char::isDigit)
    val prefix = digits.take(2)
    val suffix = digits.takeLast(2)
    val hidden = "•".repeat((digits.length - prefix.length - suffix.length).coerceAtLeast(3))
    return "+$prefix $hidden $suffix"
}

/** Data loaded from the engine. Old data stays visible while it reloads or when a reload fails. */
data class Slot<out T>(val data: T? = null, val error: UiError? = null, val loading: Boolean = false)

sealed interface AuthStep {
    data object Phone : AuthStep
    data class Code(val phoneMasked: String, val resendAt: Long) : AuthStep
    data object Password : AuthStep
    data class Qr(val handle: String, val url: Secret, val expiresAt: Long) : AuthStep
    data object Done : AuthStep
}

data class Auth(val step: AuthStep = AuthStep.Phone, val error: UiError? = null, val retryAt: Long? = null) {
    fun resendIn(now: Long) = ((step as? AuthStep.Code)?.resendAt?.minus(now) ?: 0).coerceAtLeast(0)
    fun retryIn(now: Long) = ((retryAt ?: 0) - now).coerceAtLeast(0)
    fun qrExpired(now: Long) = step is AuthStep.Qr && step.expiresAt <= now
}

data class LogLine(val at: Long, val text: String)

data class Latency(val ms: Int, val at: Long)

/** Engine-facing state. It is a view of what the engine reported, never a source of truth. */
data class AppState(
    private val slots: Map<Query<*>, Slot<*>> = emptyMap(),
    private val busy: Map<String, Int> = emptyMap(),
    val auth: Auth = Auth(),
    val apiSaved: Boolean = false,
    val probe: Slot<HttpProbe> = Slot(),
    val torrent: Slot<Torrent> = Slot(),
    val scan: Slot<ScanReport> = Slot(),
    val latency: Map<String, Latency> = emptyMap(),
    val botsChecked: Long? = null,
    /** Limit accepted by the engine since the app opened. The engine cannot be asked for it. */
    val speedLimit: Long? = null,
    val selfCheck: SelfCheck? = null,
    val online: Boolean = true,
    /** Codes and function names only, so nothing private can appear here. */
    val log: List<LogLine> = emptyList(),
) {
    @Suppress("UNCHECKED_CAST")
    operator fun <T> get(query: Query<T>): Slot<T> = slots[query] as Slot<T>? ?: Slot()

    fun <T> with(query: Query<T>, slot: Slot<T>) = copy(slots = slots + (query to slot))

    /** Results of earlier searches are dropped when another search starts. */
    fun forgetSearches(next: Query<*>) = if (next is Query.Search) copy(slots = slots.filterKeys { it !is Query.Search || it == next }) else this
    fun withoutSlots() = copy(slots = emptyMap())
    fun isBusy(function: String) = busy.containsKey(function)
    fun started(function: String) = copy(busy = busy + (function to (busy[function] ?: 0) + 1))
    fun ended(function: String): AppState {
        val left = (busy[function] ?: 0) - 1
        return copy(busy = if (left > 0) busy + (function to left) else busy - function)
    }

    fun note(now: Long, text: String) = copy(log = (log + LogLine(now, text)).takeLast(LOG_LIMIT))

    val transfers: List<Transfer> get() = this[Query.Transfers].data.orEmpty()
    val activeTransfers: Int get() = transfers.count { it.state.canPause }
    val primaryChannel: Channel? get() = this[Query.Channels].data?.firstOrNull { it.primary }

    private companion object {
        const val LOG_LIMIT = 500
    }
}

/** What has to happen after a state change. */
sealed interface Effect {
    data class Load(val query: Query<*>) : Effect

    /** Reload every folder listing that is on screen. */
    data object ReloadFiles : Effect
    data class Notify(@param:StringRes val text: Int, val arg: String? = null, val bytes: Long? = null, val error: Boolean = false) : Effect
}

data class Step(val state: AppState, val effects: List<Effect> = emptyList())

/** Pure state transitions. No I/O and no clock. */
object Reducer {
    fun loading(state: AppState, query: Query<*>): AppState = update(state.forgetSearches(query), query) { it.copy(loading = true) }

    fun <T> loaded(state: AppState, query: Query<T>, result: Result<T>, now: Long): AppState = result.fold(
        onSuccess = { state.with(query, Slot(data = it)) },
        onFailure = {
            val error = it.asUiError()
            update(state, query) { slot -> slot.copy(error = error, loading = false) }.note(now, "${query.function} -> ${error.code}")
        },
    )

    private fun <T> update(state: AppState, query: Query<T>, change: (Slot<T>) -> Slot<T>) = state.with(query, change(state[query]))

    /** What was loaded stays when the connection drops, and is read again when it returns. */
    fun network(state: AppState, online: Boolean): Step =
        Step(state.copy(online = online), if (online && !state.online) loads(Query.Transfers) + Effect.ReloadFiles else emptyList())

    fun executing(state: AppState, command: Command): AppState = state.started(command.function).let {
        when (command) {
            is Command.ProbeLink -> it.copy(probe = Slot(loading = true))
            is Command.InspectTorrent, is Command.InspectMagnet -> it.copy(torrent = Slot(loading = true))
            is Command.ScanChannel -> it.copy(scan = Slot(loading = true))
            else -> it
        }
    }

    fun replied(before: AppState, command: Command, result: Result<Reply>, now: Long): Step {
        val state = before.ended(command.function)
        return result.fold(
            onSuccess = { succeeded(state.note(now, "${command.function} -> ok"), command, it, now) },
            onFailure = {
                val error = it.asUiError()
                failed(state.note(now, "${command.function} -> ${error.code}"), command, error, now)
            },
        )
    }

    private fun failed(state: AppState, command: Command, error: UiError, now: Long): Step = when (command) {
        is Command.StartPhone, is Command.SubmitCode, Command.ResendCode, is Command.SubmitPassword, Command.StartQr, is Command.PollQr -> {
            if (command is Command.SubmitCode && error.code == ErrorCode.AuthPassword) {
                Step(state.copy(auth = Auth(AuthStep.Password)))
            } else {
                val step = state.auth.step
                val next = if (error.code == ErrorCode.AuthQr && step is AuthStep.Qr) step.copy(expiresAt = now) else step
                Step(state.copy(auth = Auth(next, error, error.retryAfter?.let { now + it })))
            }
        }
        is Command.ProbeLink -> Step(state.copy(probe = Slot(error = error)))
        is Command.InspectTorrent, is Command.InspectMagnet -> Step(state.copy(torrent = Slot(error = error)))
        is Command.ScanChannel -> Step(state.copy(scan = Slot(error = error)))
        // The previews show their own error in place.
        is Command.TextPreview, is Command.StreamUrl -> Step(state)
        else -> Step(state, listOf(Effect.Notify(error.textRes, error = true)))
    }

    private fun succeeded(state: AppState, command: Command, reply: Reply, now: Long): Step = when (reply) {
        Reply.Done -> finished(state, command, now)
        is Reply.Freed -> finished(state, command, now).let { it.copy(effects = it.effects + Effect.Notify(R.string.storage_freed, bytes = reply.bytes)) }
        is Reply.CodeSent -> Step(state.copy(auth = Auth(AuthStep.Code(reply.phoneMasked, now + reply.resendAfter))))
        Reply.PasswordNeeded -> Step(state.copy(auth = Auth(AuthStep.Password)))
        Reply.SignedIn -> Step(state.copy(auth = Auth(AuthStep.Done)), loads(Query.Accounts, Query.Channels) + Effect.ReloadFiles)
        is Reply.Qr -> Step(state.copy(auth = Auth(AuthStep.Qr(reply.handle, reply.url, reply.expiresAt))))
        is Reply.Link -> Step(state.copy(probe = Slot(data = reply.probe)))
        is Reply.TorrentInfo -> Step(state.copy(torrent = Slot(data = reply.torrent)))
        is Reply.Scan -> Step(
            state.copy(scan = Slot(data = reply.report)),
            if (command is Command.ScanChannel && !command.dryRun) listOf(Effect.ReloadFiles) else emptyList(),
        )
        is Reply.Latency -> Step(
            if (command is Command.TestProxy) state.copy(latency = state.latency + (command.id to Latency(reply.ms, now))) else state,
        )
        Reply.QrPending, is Reply.Stream, is Reply.Text -> Step(state)
    }

    private fun loads(vararg queries: Query<*>): List<Effect> = queries.map { Effect.Load(it) }

    /** Decides what to read again after a command. Nothing is assumed about the new state. */
    private fun finished(state: AppState, command: Command, now: Long): Step = when (command) {
        is Command.SetApi -> Step(state.copy(apiSaved = true), listOf(Effect.Notify(R.string.setup_saved)))
        is Command.StartPhone -> if (state.auth.step == AuthStep.Done) Step(state) else {
            Step(state.copy(auth = Auth(AuthStep.Code(maskPhone(command.phone.value), now))))
        }
        is Command.SubmitCode, is Command.SubmitPassword -> Step(
            state.copy(auth = Auth(AuthStep.Done)),
            loads(Query.Accounts, Query.Channels) + Effect.ReloadFiles,
        )
        Command.CancelAuth -> Step(state.copy(auth = Auth()))
        // Lists of the previous account must not stay visible.
        is Command.SwitchAccount, is Command.Logout ->
            Step(state.withoutSlots(), loads(Query.Accounts, Query.Channels, Query.Transfers) + Effect.ReloadFiles)
        is Command.CreateChannel, is Command.SetPrimary, is Command.SetRollover, is Command.SyncChannel -> Step(state, loads(Query.Channels))
        is Command.AddBot -> Step(state, loads(Query.Bots, Query.Quota(command.channel)))
        is Command.RemoveBot -> Step(state, loads(Query.Bots, Query.Quota(command.channel)))
        Command.CheckBots -> Step(state.copy(botsChecked = now), loads(Query.Bots))
        is Command.LimitSpeed -> Step(state.copy(speedLimit = command.bytesPerSecond), listOf(Effect.Notify(R.string.transfer_limit_set)))
        is Command.SetPreset -> Step(state, loads(Query.Settings, Query.Bots))
        is Command.SetAutoSync -> Step(state, loads(Query.Settings))
        is Command.SetBotRate -> Step(state, loads(Query.Bots))
        is Command.Restore ->
            Step(state, loads(Query.Trash) + Effect.ReloadFiles + Effect.Notify(R.string.trash_restored, command.ids.size.toString()))
        is Command.DeleteForever, Command.EmptyTrash -> Step(state, loads(Query.Trash))
        is Command.Pin -> Step(state, loads(Query.Offline) + Effect.ReloadFiles)
        is Command.SaveNote -> Step(state, listOf(Effect.ReloadFiles, Effect.Notify(R.string.preview_note_saved)))
        is Command.CreateFolder, is Command.Rename, is Command.Move, is Command.Copy, is Command.Trash, is Command.Favorite ->
            Step(state, listOf(Effect.ReloadFiles))
        is Command.Upload, is Command.UploadFolder, is Command.Download, is Command.Pause, is Command.Resume, is Command.Cancel, is Command.Retry,
        Command.PauseAll, Command.ResumeAll, is Command.DownloadLink, is Command.DownloadTorrent,
        -> Step(state, loads(Query.Transfers))
        is Command.EnableEncryption, is Command.Unlock, Command.Lock, is Command.BackupKey, is Command.RestoreKey, is Command.ChangePassphrase ->
            Step(state, loads(Query.EncryptionStatus) + Effect.Notify(R.string.crypto_done))
        is Command.SaveRule, is Command.DeleteRule -> Step(state, loads(Query.BackupRules))
        is Command.BackupNow -> Step(state, loads(Query.Transfers, Query.BackupRules) + Effect.Notify(R.string.backup_started))
        is Command.ClearCache, Command.ClearAllCache, is Command.SetQuota -> Step(state, loads(Query.StorageUse))
        is Command.SaveProxy, is Command.DeleteProxy, is Command.UseProxy -> Step(state, loads(Query.Proxies))
        is Command.ExportConfig, is Command.ImportConfig -> Step(state, listOf(Effect.Notify(R.string.settings_saved)))
        else -> Step(state)
    }

    fun event(state: AppState, event: EngineEvent, now: Long): Step = when (event) {
        is EngineEvent.Progress -> change(state, event.id) {
            // A late progress event must not revive a finished or paused transfer.
            if (it.state.canPause || it.state == TransferState.Unknown) {
                it.copy(state = TransferState.Running, done = event.done, total = event.total ?: it.total, speed = event.speed.coerceAtLeast(0))
            } else {
                it
            }
        }
        is EngineEvent.Changed -> {
            val noted = if (event.error != null) state.note(now, "transfer -> ${event.error.code}") else state
            val step = change(noted, event.id) {
                it.copy(
                    state = event.state,
                    error = event.error,
                    speed = if (event.state == TransferState.Running) it.speed else 0,
                    done = if (event.state == TransferState.Completed) it.total ?: it.done else it.done,
                )
            }
            if (event.state == TransferState.Completed) step.copy(effects = step.effects + Effect.ReloadFiles) else step
        }
        EngineEvent.TransfersChanged -> Step(state, loads(Query.Transfers))
        EngineEvent.FilesChanged -> Step(state, listOf(Effect.ReloadFiles))
        EngineEvent.ChannelsChanged -> Step(state, loads(Query.Channels))
        EngineEvent.BotsChanged -> Step(state, loads(Query.Bots))
        EngineEvent.AccountsChanged -> Step(state, loads(Query.Accounts))
        is EngineEvent.AuthProgress -> when (event.state) {
            AuthProgressState.AwaitingPassword -> Step(state.copy(auth = Auth(AuthStep.Password)))
            AuthProgressState.Authorized -> Step(
                state.copy(auth = Auth(AuthStep.Done)),
                loads(Query.Accounts, Query.Channels) + Effect.ReloadFiles,
            )
            AuthProgressState.LoggedOut, AuthProgressState.AwaitingCode, AuthProgressState.AwaitingQr -> Step(state)
        }
        EngineEvent.EncryptionChanged -> Step(state, loads(Query.EncryptionStatus))
        is EngineEvent.QuotaWarning -> Step(state.with(Query.Quota(event.channel), Slot(data = event.quota)))
        is EngineEvent.CacheCleared -> Step(state, loads(Query.StorageUse) + Effect.Notify(R.string.storage_freed, bytes = event.freed))
        EngineEvent.Missed -> {
            // The contract says events are best effort, so the real state has to be read again.
            val list = state[Query.Transfers]
            val unsure = list.copy(data = list.data?.map { if (it.state.canCancel) it.copy(state = TransferState.Unknown, speed = 0) else it })
            Step(state.with(Query.Transfers, unsure), loads(Query.Transfers) + Effect.ReloadFiles)
        }
    }

    private fun change(state: AppState, id: String, update: (Transfer) -> Transfer): Step {
        val slot = state[Query.Transfers]
        val list = slot.data
        if (list == null || list.none { it.id == id }) return Step(state, loads(Query.Transfers))
        return Step(state.with(Query.Transfers, slot.copy(data = list.map { if (it.id == id) update(it) else it })))
    }
}

fun Throwable.asUiError() = (this as? EngineException)?.error ?: UiError(ErrorCode.Internal)
