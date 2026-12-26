package id.telrus.drive.core

/** Interface view of the DTOs described in `docs/contracts/core-api-spec.md`. */

/** A value that must not reach logs. */
class Secret(val value: String) {
    override fun toString() = "Secret(redacted)"
    override fun equals(other: Any?) = other is Secret && other.value == value
    override fun hashCode() = value.hashCode()
}

/** Error codes of `drive-core`, `DriveError::code()`. */
enum class ErrorCode {
    InvalidArgument, AuthRequired, AuthCode, AuthPassword, AuthQr, NotAuthorized, Network, Proxy, DcMigrate, Rpc,
    FloodWait, Database, NotFound, Integrity, Crypto, KeyUnavailable, Io, PathBlocked, Cancelled, Shutdown, Conflict,
    NotImplemented, Unsupported, Internal,
}

/** What the interface knows about a failure. The engine message is never shown to the user. */
data class UiError(val code: ErrorCode, val retryAfter: Long? = null, val function: String? = null) {
    /** Whether offering "Try again" makes sense. */
    val retryable: Boolean
        get() = when (code) {
            ErrorCode.Network, ErrorCode.Proxy, ErrorCode.DcMigrate, ErrorCode.Rpc, ErrorCode.FloodWait,
            ErrorCode.Database, ErrorCode.Io, ErrorCode.Conflict, ErrorCode.Internal,
            -> true
            else -> false
        }

    companion object {
        fun notProvided(function: String) = UiError(ErrorCode.NotImplemented, function = function)
    }
}

class EngineException(val error: UiError) : Exception(error.code.name)

data class Account(val id: String, val phoneMasked: String, val active: Boolean)

data class Channel(
    val id: String,
    val title: String,
    val primary: Boolean,
    val usedBytes: Long,
    val capacityBytes: Long?,
    val rollover: Int?,
    val lastSync: Long?,
)

enum class BotState { Healthy, Cold, Revoked, Removing }

data class Bot(val id: String, val username: String?, val state: BotState, val waitUntil: Long?, val intervalMs: Int, val burst: Int) {
    val displayName: String get() = username?.let { "@$it" } ?: id

    /** Seconds this bot still has to wait, or null. */
    fun wait(now: Long): Long? {
        if (state == BotState.Revoked || state == BotState.Removing) return null
        return ((waitUntil ?: 0) - now).takeIf { it > 0 }
    }
}

data class AdminQuota(val used: Int, val limit: Int) {
    val full get() = used >= limit

    /** The contract warns from 48 of 50, two seats before the limit. */
    val near get() = !full && used + 2 >= limit
}

enum class RatePreset { Gentle, Balanced, Fast }

/** Settings kept by the engine rather than by this app. */
data class EngineSettings(val preset: RatePreset, val autoSync: Boolean)

enum class FileKind {
    Folder, Image, Video, Audio, Document, Archive, Other;

    companion object {
        private val archives = setOf("zip", "rar", "7z", "tar", "gz", "xz", "zst")
        private val documents = setOf("pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "md", "txt")

        fun of(mime: String, name: String): FileKind {
            val ext = name.substringAfterLast('.', "").lowercase()
            return when {
                mime.startsWith("image/") -> Image
                mime.startsWith("video/") -> Video
                mime.startsWith("audio/") -> Audio
                ext in archives -> Archive
                mime.startsWith("text/") || mime == "application/pdf" || ext in documents -> Document
                else -> Other
            }
        }
    }
}

data class Entry(
    val id: String,
    val name: String,
    val path: String,
    val kind: FileKind,
    val mime: String,
    val size: Long,
    val modified: Long,
    val favorite: Boolean = false,
    val pinned: Boolean = false,
    val parts: Int = 1,
    val channel: String = "",
    val encrypted: Boolean = false,
    val sha256: String? = null,
) {
    val isFolder get() = kind == FileKind.Folder
    val isPdf get() = mime == "application/pdf" || name.endsWith(".pdf", ignoreCase = true)
    val isText get() = mime.startsWith("text/") || name.endsWith(".md", ignoreCase = true) || name.endsWith(".txt", ignoreCase = true)
}

/** A move batch must contain only files or only folders because the engine has separate APIs. */
fun moveFunctionFor(entries: List<Entry>): String? = when {
    entries.isEmpty() -> null
    entries.all(Entry::isFolder) -> Fn.MOVE_FOLDER
    entries.none(Entry::isFolder) -> Fn.MOVE
    else -> null
}

enum class TransferSource { Upload, Download, Link, Torrent }

enum class TransferState {
    Queued, Running, Paused, Completed, Failed, Cancelled,

    /** An event was missed and the engine has not confirmed the state yet. */
    Unknown;

    val canPause get() = this == Queued || this == Running
    val canResume get() = this == Paused
    val canCancel get() = this == Queued || this == Running || this == Paused
    val canRetry get() = this == Failed || this == Cancelled
}

data class Transfer(
    val id: String,
    val source: TransferSource,
    val name: String,
    val state: TransferState,
    val done: Long,
    val total: Long?,
    val speed: Long = 0,
    val error: UiError? = null,
) {
    val fraction: Float?
        get() = total?.takeIf { it > 0 }?.let { (done.toDouble() / it).coerceIn(0.0, 1.0).toFloat() }

    val etaSeconds: Long?
        get() {
            val all = total ?: return null
            if (state != TransferState.Running || speed <= 0) return null
            return ((all - done).coerceAtLeast(0) + speed - 1) / speed
        }
}

data class Encryption(val enabled: Boolean, val locked: Boolean, val backupExists: Boolean)

data class BackupRule(
    val id: String,
    val source: String,
    val target: String,
    val intervalHours: Int,
    val enabled: Boolean,
    val lastSuccess: Long? = null,
    val exclusions: List<String> = emptyList(),
)

enum class CacheCategory { Downloads, Previews, Thumbnails, Logs }

data class Storage(
    val measuredAt: Long,
    val database: Long,
    val pinned: Long,
    val free: Long,
    val quota: Long,
    val categories: List<Pair<CacheCategory, Long>>,
)

enum class ProxyKind(val label: String) { Socks5("SOCKS5"), Http("HTTP"), Mtproto("MTProto") }

data class ProxyServer(val id: String, val kind: ProxyKind, val host: String, val port: Int, val active: Boolean)

data class HttpProbe(val size: Long?, val ranges: Boolean, val fileName: String?)

data class TorrentFile(val path: String, val size: Long)

data class Torrent(val name: String, val files: List<TorrentFile>)

data class ScanReport(val found: Int, val imported: Int, val skipped: Int, val failed: Int)

data class ComponentStatus(val name: String, val status: String)

data class SelfCheck(val engineVersion: String?, val dataWritable: Boolean, val cacheWritable: Boolean, val components: List<ComponentStatus>)

/** Everything the interface reads. Each query maps to one contract method. */
sealed class Query<out T>(val function: String) {
    data object Accounts : Query<List<Account>>("list_accounts")
    data object Channels : Query<List<Channel>>("list_channels")
    data object Bots : Query<List<Bot>>("list_bots")
    data class Quota(val channel: String) : Query<AdminQuota>("get_channel_admin_quota")
    data class Folder(val id: String?) : Query<List<Entry>>("list_folder")
    data class Search(val text: String) : Query<List<Entry>>("search_files_fts")
    data object Trash : Query<List<Entry>>("list_trash")
    data object Offline : Query<List<Entry>>("list_offline_files")
    data object Transfers : Query<List<Transfer>>("list_transfers")
    data object EncryptionStatus : Query<Encryption>("get_encryption_status")
    data object BackupRules : Query<List<BackupRule>>("list_backup_rules")
    data object StorageUse : Query<Storage>("get_storage_breakdown")
    data object Proxies : Query<List<ProxyServer>>("list_proxies")
    data object Settings : Query<EngineSettings>("get_settings")
    data object EngineLog : Query<List<LogLine>>("get_redacted_logs")
}

/** Names of the contract methods behind commands. */
object Fn {
    const val SET_API = "set_api_credentials"
    const val START_PHONE = "start_phone_login"
    const val SUBMIT_CODE = "submit_login_code"
    const val RESEND_CODE = "resend_login_code"
    const val SUBMIT_PASSWORD = "submit_2fa_password"
    const val START_QR = "start_qr_login"
    const val POLL_QR = "poll_qr_login"
    const val CANCEL_AUTH = "cancel_auth"
    const val SWITCH_ACCOUNT = "switch_account"
    const val LOGOUT = "logout_account"
    const val CREATE_CHANNEL = "create_storage_channel"
    const val SET_PRIMARY = "set_primary_channel"
    const val SET_ROLLOVER = "update_channel_rollover"
    const val SYNC_CHANNEL = "sync_channel_now"
    const val SCAN_CHANNEL = "scan_and_import_channel"
    const val ADD_BOT = "add_bot_to_channel"
    const val REMOVE_BOT = "remove_bot_from_channel"
    const val CHECK_BOTS = "check_bots_health"
    const val SET_PRESET = "set_rate_limit_preset"
    const val UPDATE_SETTINGS = "update_settings"
    const val SET_BOT_RATE = "update_bot_rate_limit"
    const val CREATE_FOLDER = "create_folder"
    const val RENAME_FOLDER = "rename_folder"
    const val RENAME_FILE = "rename_file"
    const val MOVE = "move_file"
    const val MOVE_FOLDER = "move_folder"
    const val COPY = "copy_file"
    const val TRASH = "trash_file"
    const val RESTORE = "restore_file"
    const val DELETE = "delete_file_permanently"
    const val EMPTY_TRASH = "empty_trash"
    const val FAVORITE = "set_favorite"
    const val PIN = "set_offline_pinned"
    const val SAVE_NOTE = "create_or_update_note"
    const val UPLOAD = "enqueue_upload_fd"
    const val UPLOAD_FOLDER = "enqueue_folder_upload"
    const val DOWNLOAD = "enqueue_download_file"
    const val PAUSE = "pause_transfer"
    const val RESUME = "resume_transfer"
    const val CANCEL = "cancel_transfer"
    const val RETRY = "retry_transfer"
    const val PAUSE_ALL = "pause_all_transfers"
    const val RESUME_ALL = "resume_all_transfers"
    const val LIMIT_SPEED = "update_download_speed_limits"
    const val PROBE_LINK = "probe_http_url"
    const val DOWNLOAD_LINK = "enqueue_http_download"
    const val INSPECT_TORRENT = "inspect_torrent_file"
    const val INSPECT_MAGNET = "inspect_magnet_uri"
    const val DOWNLOAD_TORRENT = "enqueue_torrent_download"
    const val STREAM_URL = "create_stream_url"
    const val TEXT_PREVIEW = "read_file_text_preview"
    const val ENABLE_ENCRYPTION = "enable_drive_encryption"
    const val UNLOCK = "unlock_drive"
    const val LOCK = "lock_drive"
    const val BACKUP_KEY = "create_key_backup"
    const val RESTORE_KEY = "restore_key_backup"
    const val CHANGE_PASSPHRASE = "change_passphrase"
    const val SAVE_RULE = "upsert_backup_rule"
    const val DELETE_RULE = "delete_backup_rule"
    const val BACKUP_NOW = "trigger_backup_now"
    const val SET_QUOTA = "set_cache_quota_bytes"
    const val CLEAR_CACHE = "clear_cache_category"
    const val CLEAR_ALL_CACHE = "clear_all_non_pinned_cache"
    const val SAVE_PROXY = "upsert_proxy"
    const val DELETE_PROXY = "delete_proxy"
    const val USE_PROXY = "set_active_proxy"
    const val TEST_PROXY = "probe_proxy"
    const val EXPORT_CONFIG = "export_encrypted_config"
    const val IMPORT_CONFIG = "import_encrypted_config"

    /** Every contract method the interface depends on. */
    val all: List<String> = listOf(
        SET_API, START_PHONE, SUBMIT_CODE, RESEND_CODE, SUBMIT_PASSWORD, START_QR, POLL_QR, CANCEL_AUTH, SWITCH_ACCOUNT, LOGOUT,
        CREATE_CHANNEL, SET_PRIMARY, SET_ROLLOVER, SYNC_CHANNEL, SCAN_CHANNEL, ADD_BOT, REMOVE_BOT, CHECK_BOTS, SET_PRESET, SET_BOT_RATE, UPDATE_SETTINGS,
        CREATE_FOLDER, RENAME_FOLDER, RENAME_FILE, MOVE, MOVE_FOLDER, COPY, TRASH, RESTORE, DELETE, EMPTY_TRASH, FAVORITE, PIN, SAVE_NOTE, UPLOAD,
        UPLOAD_FOLDER, DOWNLOAD, PAUSE, RESUME, CANCEL, RETRY, PAUSE_ALL, RESUME_ALL, LIMIT_SPEED, PROBE_LINK, DOWNLOAD_LINK, INSPECT_TORRENT,
        INSPECT_MAGNET, DOWNLOAD_TORRENT, STREAM_URL, TEXT_PREVIEW, ENABLE_ENCRYPTION, UNLOCK, LOCK, BACKUP_KEY, RESTORE_KEY,
        CHANGE_PASSPHRASE, SAVE_RULE, DELETE_RULE, BACKUP_NOW, SET_QUOTA, CLEAR_CACHE, CLEAR_ALL_CACHE, SAVE_PROXY, DELETE_PROXY,
        USE_PROXY, TEST_PROXY, EXPORT_CONFIG, IMPORT_CONFIG,
    ) + listOf(
        Query.Accounts, Query.Channels, Query.Bots, Query.Quota(""), Query.Folder(null), Query.Search(""), Query.Trash,
        Query.Offline, Query.Transfers, Query.EncryptionStatus, Query.BackupRules, Query.StorageUse, Query.Proxies, Query.Settings, Query.EngineLog,
    ).map { it.function }
}

/** Everything the interface asks the engine to do. File arguments are `content://` URIs. */
sealed class Command(val function: String) {
    data class SetApi(val id: Int, val hash: Secret) : Command(Fn.SET_API)
    data class StartPhone(val phone: Secret) : Command(Fn.START_PHONE)
    data class SubmitCode(val code: Secret) : Command(Fn.SUBMIT_CODE)
    data object ResendCode : Command(Fn.RESEND_CODE)
    data class SubmitPassword(val password: Secret) : Command(Fn.SUBMIT_PASSWORD)
    data object StartQr : Command(Fn.START_QR)
    data class PollQr(val handle: String) : Command(Fn.POLL_QR)
    data object CancelAuth : Command(Fn.CANCEL_AUTH)
    data class SwitchAccount(val id: String) : Command(Fn.SWITCH_ACCOUNT)
    data class Logout(val id: String) : Command(Fn.LOGOUT)
    data class CreateChannel(val title: String, val about: String) : Command(Fn.CREATE_CHANNEL)
    data class SetPrimary(val id: String) : Command(Fn.SET_PRIMARY)
    data class SetRollover(val channel: String, val enabled: Boolean, val percent: Int) : Command(Fn.SET_ROLLOVER)
    data class SyncChannel(val id: String) : Command(Fn.SYNC_CHANNEL)
    data class ScanChannel(val id: String, val dryRun: Boolean) : Command(Fn.SCAN_CHANNEL)
    data class AddBot(val channel: String, val token: Secret) : Command(Fn.ADD_BOT)
    data class RemoveBot(val channel: String, val bot: String) : Command(Fn.REMOVE_BOT)
    data object CheckBots : Command(Fn.CHECK_BOTS)
    data class SetPreset(val preset: RatePreset) : Command(Fn.SET_PRESET)
    data class SetAutoSync(val enabled: Boolean) : Command(Fn.UPDATE_SETTINGS)
    data class SetBotRate(val bot: String, val intervalMs: Int, val burst: Int) : Command(Fn.SET_BOT_RATE)
    data class CreateFolder(val parent: String?, val name: String) : Command(Fn.CREATE_FOLDER)
    data class Rename(val id: String, val folder: Boolean, val name: String) : Command(if (folder) Fn.RENAME_FOLDER else Fn.RENAME_FILE)
    data class Move(val ids: List<String>, val to: String?, val folders: Boolean = false) : Command(if (folders) Fn.MOVE_FOLDER else Fn.MOVE)
    data class Copy(val ids: List<String>, val to: String?) : Command(Fn.COPY)
    data class Trash(val ids: List<String>) : Command(Fn.TRASH)
    data class Restore(val ids: List<String>) : Command(Fn.RESTORE)
    data class DeleteForever(val ids: List<String>) : Command(Fn.DELETE)
    data object EmptyTrash : Command(Fn.EMPTY_TRASH)
    data class Favorite(val ids: List<String>, val on: Boolean) : Command(Fn.FAVORITE)
    data class Pin(val ids: List<String>, val on: Boolean) : Command(Fn.PIN)

    /** [parent] and [name] are used when [id] is null, for a new note. */
    data class SaveNote(val id: String?, val parent: String?, val name: String, val text: String) : Command(Fn.SAVE_NOTE)
    data class Upload(val uris: List<String>, val parent: String?) : Command(Fn.UPLOAD)
    data class UploadFolder(val uri: String, val parent: String?) : Command(Fn.UPLOAD_FOLDER)
    data class Download(val ids: List<String>, val folder: String) : Command(Fn.DOWNLOAD)
    data class Pause(val id: String) : Command(Fn.PAUSE)
    data class Resume(val id: String) : Command(Fn.RESUME)
    data class Cancel(val id: String) : Command(Fn.CANCEL)
    data class Retry(val id: String) : Command(Fn.RETRY)
    data object PauseAll : Command(Fn.PAUSE_ALL)

    /** Bytes per second for all downloads together. Zero removes the limit. */
    data class LimitSpeed(val bytesPerSecond: Long) : Command(Fn.LIMIT_SPEED)
    data object ResumeAll : Command(Fn.RESUME_ALL)
    data class ProbeLink(val url: String) : Command(Fn.PROBE_LINK)
    data class DownloadLink(
        val url: String,
        val folder: String,
        val sha256: String?,
        val segments: Int,
        val upload: Boolean,
        val deleteLocal: Boolean,
    ) : Command(Fn.DOWNLOAD_LINK)
    data class InspectTorrent(val uri: String) : Command(Fn.INSPECT_TORRENT)
    data class InspectMagnet(val link: String) : Command(Fn.INSPECT_MAGNET)
    data class DownloadTorrent(val source: String, val folder: String, val files: List<Int>, val upload: Boolean, val deleteLocal: Boolean) :
        Command(Fn.DOWNLOAD_TORRENT)
    data class StreamUrl(val file: String, val external: Boolean) : Command(Fn.STREAM_URL)
    data class TextPreview(val file: String) : Command(Fn.TEXT_PREVIEW)
    data class EnableEncryption(val passphrase: Secret) : Command(Fn.ENABLE_ENCRYPTION)
    data class Unlock(val passphrase: Secret) : Command(Fn.UNLOCK)
    data object Lock : Command(Fn.LOCK)
    data class BackupKey(val passphrase: Secret, val uri: String) : Command(Fn.BACKUP_KEY)
    data class RestoreKey(val passphrase: Secret, val uri: String) : Command(Fn.RESTORE_KEY)
    data class ChangePassphrase(val old: Secret, val new: Secret) : Command(Fn.CHANGE_PASSPHRASE)
    data class SaveRule(val rule: BackupRule) : Command(Fn.SAVE_RULE)
    data class DeleteRule(val id: String) : Command(Fn.DELETE_RULE)
    data class BackupNow(val id: String) : Command(Fn.BACKUP_NOW)
    data class SetQuota(val bytes: Long) : Command(Fn.SET_QUOTA)
    data class ClearCache(val category: CacheCategory) : Command(Fn.CLEAR_CACHE)
    data object ClearAllCache : Command(Fn.CLEAR_ALL_CACHE)
    data class SaveProxy(val proxy: ProxyServer, val user: String, val password: Secret) : Command(Fn.SAVE_PROXY)
    data class DeleteProxy(val id: String) : Command(Fn.DELETE_PROXY)
    data class UseProxy(val id: String?) : Command(Fn.USE_PROXY)
    data class TestProxy(val id: String) : Command(Fn.TEST_PROXY)
    data class ExportConfig(val passphrase: Secret, val uri: String) : Command(Fn.EXPORT_CONFIG)
    data class ImportConfig(val passphrase: Secret, val uri: String) : Command(Fn.IMPORT_CONFIG)
}

sealed interface Reply {
    data object Done : Reply
    data class CodeSent(val phoneMasked: String, val resendAfter: Long) : Reply
    data object PasswordNeeded : Reply
    data object SignedIn : Reply
    data class Qr(val handle: String, val url: Secret, val expiresAt: Long) : Reply
    data object QrPending : Reply
    data class Link(val probe: HttpProbe) : Reply
    data class TorrentInfo(val torrent: Torrent) : Reply
    data class Stream(val url: Secret, val expiresAt: Long) : Reply
    data class Text(val text: String) : Reply
    data class Scan(val report: ScanReport) : Reply
    data class Freed(val bytes: Long) : Reply
    data class Latency(val ms: Int) : Reply
}

/** The engine events this interface reacts to, `docs/contracts/events-and-errors.md`. */
sealed interface EngineEvent {
    data class Progress(val id: String, val done: Long, val total: Long?, val speed: Long) : EngineEvent
    data class Changed(val id: String, val state: TransferState, val error: UiError? = null) : EngineEvent
    data object TransfersChanged : EngineEvent
    data object FilesChanged : EngineEvent
    data object ChannelsChanged : EngineEvent
    data object BotsChanged : EngineEvent
    data object AccountsChanged : EngineEvent
    data object EncryptionChanged : EngineEvent
    data class QuotaWarning(val channel: String, val quota: AdminQuota) : EngineEvent
    data class CacheCleared(val freed: Long) : EngineEvent
    data class AuthProgress(val state: AuthProgressState) : EngineEvent

    /** Events were dropped, so state must be read again. */
    data object Missed : EngineEvent
}

enum class AuthProgressState { LoggedOut, AwaitingCode, AwaitingPassword, AwaitingQr, Authorized }
