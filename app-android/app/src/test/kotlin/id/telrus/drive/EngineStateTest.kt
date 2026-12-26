package id.telrus.drive

import id.telrus.drive.core.Account
import id.telrus.drive.core.AdminQuota
import id.telrus.drive.core.AuthStep
import id.telrus.drive.core.AuthProgressState
import id.telrus.drive.core.BackupRule
import id.telrus.drive.core.Bot
import id.telrus.drive.core.BotState
import id.telrus.drive.core.Command
import id.telrus.drive.core.EngineEvent
import id.telrus.drive.core.Entry
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.FileKind
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.core.Reply
import id.telrus.drive.core.Secret
import id.telrus.drive.core.Transfer
import id.telrus.drive.core.TransferFilter
import id.telrus.drive.core.TransferSource
import id.telrus.drive.core.TransferState
import id.telrus.drive.core.UiError
import id.telrus.drive.core.UniFFIEngineGateway
import id.telrus.drive.core.asUiError
import uniffi.drive_ffi.FfiBotInfo
import uniffi.drive_ffi.FfiChannelInfo
import id.telrus.drive.core.moveFunctionFor
import id.telrus.drive.platform.AppSettings
import id.telrus.drive.work.BackupSchedule
import java.nio.file.Files
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class EngineStateTest {
    private val gateway = FakeGateway()
    private val store = gateway.store()
    private val auth get() = store.state.value.auth

    private fun transfer(id: String, state: TransferState, source: TransferSource = TransferSource.Upload) =
        Transfer(id, source, "$id.bin", state, 50, 100, 10)

    private fun transfers(vararg list: Transfer) {
        gateway.answer(Query.Transfers, list.toList())
        store.load(Query.Transfers)
    }

    @Test
    fun `move actions separate files from folders and reject mixed selections`() {
        fun entry(id: String, kind: FileKind) = Entry(id, id, "/$id", kind, "", 0, 0)
        val file = entry("file", FileKind.Other)
        val folder = entry("folder", FileKind.Folder)
        assertEquals(Fn.MOVE, moveFunctionFor(listOf(file)))
        assertEquals(Fn.MOVE_FOLDER, moveFunctionFor(listOf(folder)))
        assertNull(moveFunctionFor(listOf(file, folder)))
        assertNull(moveFunctionFor(emptyList()))
        assertEquals(Fn.MOVE, Command.Move(listOf(file.id), null).function)
        assertEquals(Fn.MOVE_FOLDER, Command.Move(listOf(folder.id), null, folders = true).function)
    }

    @Test
    fun `sign in walks from phone to code to password to done`() {
        gateway.run = {
            when (it) {
                is Command.StartPhone -> Reply.CodeSent("+62 *** 01", 60)
                is Command.SubmitCode -> Reply.PasswordNeeded
                is Command.SubmitPassword -> Reply.SignedIn
                else -> Reply.Done
            }
        }
        gateway.answer(Query.Accounts, listOf(Account("a", "+62 *** 01", true)))
        store.execute(Command.StartPhone(Secret("+628120000001")))
        assertEquals(AuthStep.Code("+62 *** 01", NOW + 60), auth.step)
        store.execute(Command.SubmitCode(Secret("12345")))
        assertEquals(AuthStep.Password, auth.step)
        store.execute(Command.SubmitPassword(Secret("x")))
        assertEquals(AuthStep.Done, auth.step)
        assertEquals("a", store.state.value[Query.Accounts].data?.single()?.id)
    }

    @Test
    fun `live auth done replies and state events advance phone and password steps without exposing the number`() {
        gateway.run = { Reply.Done }
        store.execute(Command.SetApi(1234, Secret("a".repeat(32))))
        assertTrue(store.state.value.apiSaved)

        val phone = "+628123456789"
        store.execute(Command.StartPhone(Secret(phone)))
        val codeStep = auth.step as AuthStep.Code
        assertTrue(codeStep.phoneMasked.endsWith("89"))
        assertFalse(codeStep.phoneMasked.contains("8123456789"))
        assertEquals(NOW, codeStep.resendAt)

        gateway.run = { failure(ErrorCode.AuthPassword) }
        store.execute(Command.SubmitCode(Secret("12345")))
        assertEquals(AuthStep.Password, auth.step)
        assertNull(auth.error)

        gateway.events.tryEmit(EngineEvent.AuthProgress(AuthProgressState.Authorized))
        assertEquals(AuthStep.Done, auth.step)
        assertTrue(Query.Accounts in gateway.queried)
        assertTrue(Query.Channels in gateway.queried)
    }

    @Test
    fun `resend countdown reaches zero and never goes below`() {
        gateway.run = { Reply.CodeSent("+62 *** 01", 60) }
        store.execute(Command.ResendCode)
        assertEquals(60, auth.resendIn(NOW))
        assertEquals(1, auth.resendIn(NOW + 59))
        assertEquals(0, auth.resendIn(NOW + 60))
        assertEquals(0, auth.resendIn(NOW + 500))
    }

    @Test
    fun `wrong password keeps the password step and shows the error`() {
        gateway.run = { if (it is Command.SubmitCode) Reply.PasswordNeeded else failure(ErrorCode.AuthPassword) }
        store.execute(Command.SubmitCode(Secret("12345")))
        store.execute(Command.SubmitPassword(Secret("wrong")))
        assertEquals(AuthStep.Password, auth.step)
        assertEquals(ErrorCode.AuthPassword, auth.error?.code)
        assertFalse(store.state.value.isBusy(Fn.SUBMIT_PASSWORD))
    }

    @Test
    fun `flood wait blocks sign in until the given time`() {
        gateway.run = { failure(ErrorCode.FloodWait, retryAfter = 90) }
        store.execute(Command.StartPhone(Secret("+628120000001")))
        assertEquals(90, auth.retryIn(NOW))
        assertEquals(0, auth.retryIn(NOW + 90))
    }

    @Test
    fun `qr code expires by time and by engine answer`() {
        gateway.run = { if (it is Command.StartQr) Reply.Qr("h", Secret("tg://login?token=x"), NOW + 30) else Reply.QrPending }
        store.execute(Command.StartQr)
        assertFalse(auth.qrExpired(NOW + 29))
        assertTrue(auth.qrExpired(NOW + 30))
        store.execute(Command.PollQr("h"))
        assertFalse(auth.qrExpired(NOW))
        gateway.run = { failure(ErrorCode.AuthQr) }
        store.execute(Command.PollQr("h"))
        assertTrue(auth.qrExpired(NOW))
    }

    @Test
    fun `secrets never appear in text or logs`() {
        gateway.run = { failure(ErrorCode.AuthCode) }
        val command = Command.SubmitCode(Secret("98765"))
        store.execute(command)
        assertFalse("98765" in command.toString())
        assertFalse(store.state.value.log.any { "98765" in it.text })
        assertTrue(store.state.value.log.any { Fn.SUBMIT_CODE in it.text })
    }

    @Test
    fun `transfer filters keep only their source`() {
        val all = TransferSource.entries.map { transfer(it.name, TransferState.Queued, it) }
        assertEquals(4, all.count(TransferFilter.All::matches))
        for ((filter, source) in listOf(
            TransferFilter.Uploads to TransferSource.Upload, TransferFilter.Downloads to TransferSource.Download,
            TransferFilter.Links to TransferSource.Link, TransferFilter.Torrents to TransferSource.Torrent,
        )) {
            assertEquals(listOf(source), all.filter(filter::matches).map { it.source })
        }
    }

    @Test
    fun `pause and cancel show what the engine reports, not what was asked`() {
        transfers(transfer("t", TransferState.Running))
        store.execute(Command.Pause("t"))
        assertEquals(TransferState.Running, store.state.value.transfers.single().state)
        gateway.answer(Query.Transfers, listOf(transfer("t", TransferState.Paused)))
        store.execute(Command.Pause("t"))
        assertEquals(TransferState.Paused, store.state.value.transfers.single().state)
        assertEquals(0, store.state.value.activeTransfers)
        gateway.events.tryEmit(EngineEvent.Changed("t", TransferState.Cancelled))
        assertEquals(TransferState.Cancelled, store.state.value.transfers.single().state)
    }

    @Test
    fun `offered transfer actions follow the state`() {
        fun actions(s: TransferState) = listOf(s.canPause, s.canResume, s.canCancel, s.canRetry)
        assertEquals(listOf(true, false, true, false), actions(TransferState.Running))
        assertEquals(listOf(false, true, true, false), actions(TransferState.Paused))
        assertEquals(listOf(false, false, false, true), actions(TransferState.Failed))
        assertEquals(listOf(false, false, false, false), actions(TransferState.Completed))
        assertEquals(listOf(false, false, false, false), actions(TransferState.Unknown))
    }

    @Test
    fun `missed events make the store read transfers again`() {
        transfers(transfer("t", TransferState.Running))
        gateway.answer(Query.Transfers, listOf(transfer("t", TransferState.Completed)))
        gateway.events.tryEmit(EngineEvent.Missed)
        assertEquals(TransferState.Completed, store.state.value.transfers.single().state)
    }

    @Test
    fun `failed reload keeps old data next to the error`() {
        transfers(transfer("t", TransferState.Running))
        gateway.answer(Query.Transfers, null)
        store.load(Query.Transfers)
        val slot = store.state.value[Query.Transfers]
        assertEquals("t", slot.data?.single()?.id)
        assertEquals(ErrorCode.Network, slot.error?.code)
        assertFalse(slot.loading)
    }

    @Test
    fun `switching the account drops data of the previous one`() {
        gateway.answer(Query.StorageUse, null)
        transfers(transfer("old", TransferState.Running))
        gateway.answer(Query.Transfers, emptyList<Transfer>())
        store.execute(Command.SwitchAccount("b"))
        assertTrue(store.state.value.transfers.isEmpty())
    }

    @Test
    fun `remaining time needs speed and size`() {
        assertEquals(5L, transfer("t", TransferState.Running).etaSeconds)
        assertNull(transfer("t", TransferState.Paused).etaSeconds)
        assertNull(transfer("t", TransferState.Running).copy(total = null).fraction)
        assertNull(transfer("t", TransferState.Running).copy(speed = 0).etaSeconds)
        assertNull(transfer("t", TransferState.Running).copy(total = 0).fraction)
    }

    @Test
    fun `bot seats warn at 48 and 49 and block at 50`() {
        assertFalse(AdminQuota(47, 50).near)
        assertTrue(AdminQuota(48, 50).near)
        assertTrue(AdminQuota(49, 50).near)
        assertFalse(AdminQuota(49, 50).full)
        assertTrue(AdminQuota(50, 50).full)
        assertFalse(AdminQuota(50, 50).near)
    }

    @Test
    fun `bot cooldown ends and does not hide a revoked token`() {
        val bot = Bot("1", "x_bot", BotState.Healthy, NOW + 10, 60, 5)
        assertEquals(10L, bot.wait(NOW))
        assertNull(bot.wait(NOW + 10))
        assertNull(bot.copy(state = BotState.Revoked).wait(NOW))
    }

    @Test
    fun `clearing the cache sends one category and reads the sizes again`() {
        store.execute(Command.ClearCache(id.telrus.drive.core.CacheCategory.Previews))
        assertEquals(listOf<Command>(Command.ClearCache(id.telrus.drive.core.CacheCategory.Previews)), gateway.executed)
        assertTrue(Query.StorageUse in gateway.queried)
    }

    @Test
    fun `failed cache clearing leaves the measured sizes alone`() {
        val before = store.state.value[Query.StorageUse]
        gateway.run = { failure(ErrorCode.Io) }
        store.execute(Command.ClearAllCache)
        assertEquals(before, store.state.value[Query.StorageUse])
    }

    @Test
    fun `uniffi channel and bot records map their v1 fields without inventing remote status`() {
        val dir = Files.createTempDirectory("engine-mapping").toFile()
        val gateway = UniFFIEngineGateway(dir, dir, loadNative = {}, supportedFunctions = emptySet())
        val channel = FfiChannelInfo(
            channelId = "local-channel",
            title = "Local storage",
            isPrimary = true,
            capacityBytes = 10_000uL,
            usedBytes = 2_500uL,
            partLimit = 4u,
            rolloverEnabled = true,
            rolloverThresholdPct = 75u,
            tgChannelId = null, // M7c: baris lokal belum terhubung server
            tgAccessHash = null,
        ).let { gateway.run { it.toUiChannel() } }
        assertEquals("local-channel", channel.id)
        assertEquals(75, channel.rollover)
        assertNull(channel.lastSync)

        val bot = FfiBotInfo(
            botId = "123456789",
            username = null,
            state = "active",
            adminCount = 0u,
            ratePreset = "balanced",
            rateIntervalMs = 125uL,
            rateBurst = 9u,
            cooldownUntilMs = (NOW * 1000 + 30_000).toULong(),
        ).let { gateway.run { it.toUiBot() } }
        assertEquals("123456789", bot.displayName)
        assertEquals(125, bot.intervalMs)
        assertEquals(9, bot.burst)
        assertEquals(NOW + 30, bot.waitUntil)
    }

    @Test
    fun `production gateway exposes auth actions implemented by the FFI adapter`() {
        val dir = Files.createTempDirectory("auth-functions").toFile()
        val live = UniFFIEngineGateway(dir, dir, loadNative = {})
        assertTrue(live.provides(Fn.SET_API))
        assertTrue(live.provides(Fn.START_PHONE))
        assertTrue(live.provides(Fn.SUBMIT_CODE))
        assertTrue(live.provides(Fn.SUBMIT_PASSWORD))
        assertTrue(live.provides(Fn.RESEND_CODE))
        assertTrue(live.provides(Fn.START_QR))
        assertTrue(live.provides(Fn.POLL_QR))
        assertTrue(live.provides(Fn.CANCEL_AUTH))
    }

    @Test
    fun `production gateway offers nothing the test engine lacks`() = runBlocking {
        val dir = Files.createTempDirectory("engine").toFile()
        val real = UniFFIEngineGateway(dir, dir, loadNative = { throw UnsatisfiedLinkError("no library") }, supportedFunctions = emptySet())
        assertFalse(real.isPreview)
        assertTrue(Fn.all.none(real::provides))
        val error = real.store().fetch(Query.Transfers).exceptionOrNull()?.asUiError()
        assertEquals(UiError.notProvided("list_transfers"), error)
        val check = real.selfCheck()
        assertNull(check.engineVersion)
        assertEquals(UniFFIEngineGateway.FAILED, check.components.first { it.name == UniFFIEngineGateway.NATIVE }.status)
        assertTrue(check.dataWritable)
    }

    private fun UniFFIEngineGateway.store() =
        id.telrus.drive.core.EngineStore(this, kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Unconfined))

    @Test
    fun `contract names are listed once`() {
        assertEquals(Fn.all.size, Fn.all.toSet().size)
    }

    @Test
    fun `scheduled backup waits for battery and separates errors`() = runBlocking {
        val settings = AppSettings(backupMinBattery = 20)
        suspend fun run(battery: Int, charging: Boolean, rule: String? = "r") = BackupSchedule.run(store, rule, battery, charging, settings)
        assertEquals(BackupSchedule.Outcome.Later, run(10, charging = false))
        assertTrue(gateway.executed.isEmpty())
        assertEquals(BackupSchedule.Outcome.Started, run(10, charging = true))
        assertEquals(BackupSchedule.Outcome.Started, run(20, charging = false))
        assertEquals(BackupSchedule.Outcome.Failed, run(90, charging = true, rule = null))
        gateway.run = { failure(ErrorCode.Network) }
        assertEquals(BackupSchedule.Outcome.Later, run(90, charging = false))
        gateway.run = { failure(ErrorCode.KeyUnavailable) }
        assertEquals(BackupSchedule.Outcome.Failed, run(90, charging = false))
        gateway.run = { failure(ErrorCode.Conflict) }
        assertEquals(BackupSchedule.Outcome.Started, run(90, charging = false))
    }

    @Test
    fun `backup work runs at the interval of the rule and on the chosen network`() {
        val rule = BackupRule("r", "content://a", "/b", 6, true)
        val spec = BackupSchedule.request(rule, AppSettings(backupWifiOnly = true, backupChargingOnly = true)).workSpec
        assertEquals(6 * 3_600_000L, spec.intervalDuration)
        assertEquals(androidx.work.NetworkType.UNMETERED, spec.constraints.requiredNetworkType)
        assertTrue(spec.constraints.requiresCharging())
        assertNotNull(spec.input.getString("rule"))
    }

    @Test
    fun `losing the network keeps data and coming back reads it again`() {
        transfers(transfer("a", TransferState.Running))
        gateway.queried.clear()
        store.setOnline(true)
        store.setOnline(false)
        assertFalse(store.state.value.online)
        assertEquals("a", store.state.value.transfers.single().id)
        assertTrue(gateway.queried.isEmpty())
        store.setOnline(true)
        assertEquals(listOf(Query.Transfers, Query.Folder(null)), gateway.queried)
    }
}
