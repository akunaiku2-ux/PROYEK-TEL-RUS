package id.telrus.drive

import id.telrus.drive.core.Account
import id.telrus.drive.core.AdminQuota
import id.telrus.drive.core.BackupRule
import id.telrus.drive.core.Bot
import id.telrus.drive.core.BotState
import id.telrus.drive.core.CacheCategory
import id.telrus.drive.core.Channel
import id.telrus.drive.core.Command
import id.telrus.drive.core.ComponentStatus
import id.telrus.drive.core.CoreEngineGateway
import id.telrus.drive.core.Encryption
import id.telrus.drive.core.EngineEvent
import id.telrus.drive.core.EngineException
import id.telrus.drive.core.EngineSettings
import id.telrus.drive.core.Entry
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.FileKind
import id.telrus.drive.core.HttpProbe
import id.telrus.drive.core.LogLine
import id.telrus.drive.core.ProxyKind
import id.telrus.drive.core.ProxyServer
import id.telrus.drive.core.Query
import id.telrus.drive.core.RatePreset
import id.telrus.drive.core.Reply
import id.telrus.drive.core.ScanReport
import id.telrus.drive.core.Secret
import id.telrus.drive.core.SelfCheck
import id.telrus.drive.core.Storage
import id.telrus.drive.core.Torrent
import id.telrus.drive.core.TorrentFile
import id.telrus.drive.core.Transfer
import id.telrus.drive.core.TransferSource
import id.telrus.drive.core.TransferState
import id.telrus.drive.core.UiError
import kotlinx.coroutines.flow.MutableSharedFlow

/** Sample data for design work and tests. It lives in src/debug, so release builds cannot contain it. */
class PreviewGateway(private val now: Long) : CoreEngineGateway {
    override val isPreview = true
    override fun provides(function: String) = true
    override val events = MutableSharedFlow<EngineEvent>(extraBufferCapacity = 16)

    private var transfers = listOf(
        Transfer("t1", TransferSource.Upload, "sample-video.mp4", TransferState.Running, 420_000_000, 900_000_000, 5_400_000),
        Transfer("t2", TransferSource.Download, "sample-archive.zip", TransferState.Paused, 120_000_000, 900_000_000),
        Transfer("t3", TransferSource.Link, "sample-disk.iso", TransferState.Failed, 60_000_000, 900_000_000, error = UiError(ErrorCode.Network)),
        Transfer("t4", TransferSource.Torrent, "sample-photos.tar", TransferState.Completed, 900_000_000, 900_000_000),
    )

    private var settings = EngineSettings(RatePreset.Balanced, autoSync = true)

    private fun entry(id: String, name: String, mime: String, size: Long, age: Long) = Entry(
        id = id, name = name, path = "/$name", kind = if (mime.isEmpty()) FileKind.Folder else FileKind.of(mime, name), mime = mime, size = size,
        modified = now - age, favorite = id == "f2", pinned = id == "f3", parts = if (size > 1_900_000_000) 2 else 1, channel = "Sample channel", encrypted = true,
    )

    private val files = listOf(
        entry("d1", "Sample folder", "", 0, 86_400),
        entry("d2", "Another folder with a rather long name that has to be shortened somewhere", "", 0, 8_000),
        entry("f1", "sample-photo.jpg", "image/jpeg", 3_400_000, 3_600),
        entry("f2", "sample-video.mp4", "video/mp4", 2_900_000_000, 40_000),
        entry("f3", "notes.md", "text/markdown", 2_048, 500_000),
        entry("f4", "sample-report.pdf", "application/pdf", 910_000, 900_000),
        entry("f5", "sample-archive.zip", "application/zip", 120_000_000, 1_900_000),
    )

    @Suppress("UNCHECKED_CAST")
    override suspend fun <T> query(query: Query<T>): T = when (query) {
        Query.Accounts -> listOf(Account("a1", "+62 *** 0001", true), Account("a2", "+62 *** 0002", false))
        Query.Channels -> listOf(
            Channel("c1", "Sample channel", true, 48_000_000_000, 100_000_000_000, 90, now - 600),
            Channel("c2", "Sample archive", false, 9_000_000_000, null, null, null),
        )
        Query.Bots -> listOf(
            Bot("1", "sample_one_bot", BotState.Healthy, null, 60, 5),
            Bot("2", "sample_two_bot", BotState.Healthy, now + 600, 60, 5),
            Bot("3", "sample_three_bot", BotState.Revoked, null, 60, 5),
        )
        is Query.Quota -> AdminQuota(48, 50)
        is Query.Folder -> if (query.id == null) files else emptyList()
        is Query.Search -> files.filter { it.name.contains(query.text, ignoreCase = true) }
        Query.Trash -> listOf(entry("x1", "old-sample.txt", "text/plain", 9_000, 90_000))
        Query.Offline -> files.filter { it.pinned }
        Query.Transfers -> transfers
        Query.EncryptionStatus -> Encryption(enabled = true, locked = false, backupExists = false)
        Query.BackupRules -> listOf(BackupRule("r1", "content://sample/tree/Photos", "/Backup/Photos", 6, true, now - 7_200, listOf("*.tmp")))
        Query.StorageUse -> Storage(
            now, 14_000_000, 2_048, 21_000_000_000, 2L shl 30,
            listOf(
                CacheCategory.Downloads to 640_000_000L, CacheCategory.Previews to 81_000_000L,
                CacheCategory.Thumbnails to 12_000_000L, CacheCategory.Logs to 0L,
            ),
        )
        Query.Settings -> settings
        Query.EngineLog -> listOf(LogLine(now - 60, "sample engine line"), LogLine(now - 30, "sample transfer t1 running"))
        Query.Proxies -> listOf(ProxyServer("p1", ProxyKind.Socks5, "proxy.example", 1080, true))
    } as T

    private fun set(id: String?, state: TransferState): Reply {
        transfers = transfers.map {
            val hit = if (id == null) it.state.canCancel else it.id == id
            if (hit) it.copy(state = state, speed = if (state == TransferState.Running) 3_000_000 else 0, error = null) else it
        }
        return Reply.Done
    }

    override suspend fun execute(command: Command): Reply = when (command) {
        is Command.StartPhone, Command.ResendCode -> Reply.CodeSent("+62 *** 0001", 60)
        is Command.SubmitCode -> Reply.PasswordNeeded
        is Command.SubmitPassword -> Reply.SignedIn
        Command.StartQr -> Reply.Qr("sample", Secret("tg://login?token=sample"), now + 60)
        is Command.PollQr -> Reply.QrPending
        is Command.SetPreset -> Reply.Done.also { settings = settings.copy(preset = command.preset) }
        is Command.SetAutoSync -> Reply.Done.also { settings = settings.copy(autoSync = command.enabled) }
        is Command.Pause -> set(command.id, TransferState.Paused)
        is Command.Resume -> set(command.id, TransferState.Running)
        is Command.Retry -> set(command.id, TransferState.Running)
        is Command.Cancel -> set(command.id, TransferState.Cancelled)
        Command.PauseAll -> set(null, TransferState.Paused)
        Command.ResumeAll -> set(null, TransferState.Running)
        is Command.ProbeLink -> Reply.Link(HttpProbe(48_000_000, true, "sample.bin"))
        is Command.InspectTorrent, is Command.InspectMagnet ->
            Reply.TorrentInfo(Torrent("Sample torrent", listOf(TorrentFile("sample/disk.iso", 700_000_000), TorrentFile("sample/readme.txt", 4_000))))
        is Command.ScanChannel -> Reply.Scan(ScanReport(12, if (command.dryRun) 0 else 9, 3, 0))
        is Command.TextPreview -> Reply.Text("# Sample note\n\nThis text comes from the **preview adapter**.\n\n- First point\n- Second point")
        is Command.StreamUrl -> throw EngineException(UiError(ErrorCode.NotFound))
        is Command.TestProxy -> Reply.Latency(84)
        else -> Reply.Done
    }

    override suspend fun selfCheck() = SelfCheck("preview", true, true, listOf(ComponentStatus("database", "not_wired"), ComponentStatus("mtproto", "not_wired")))

    override fun shutdown() = Unit
}
