package id.telrus.drive

import android.content.ActivityNotFoundException
import android.content.ContextWrapper
import android.content.Intent
import android.graphics.Bitmap
import android.os.Build
import android.os.Looper
import androidx.activity.ComponentActivity
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.navigation.NavHostController
import androidx.navigation.compose.rememberNavController
import androidx.test.ext.junit.rules.ActivityScenarioRule
import id.telrus.drive.core.AdminQuota
import id.telrus.drive.core.Bot
import id.telrus.drive.core.BotState
import id.telrus.drive.core.Channel
import id.telrus.drive.core.Command
import id.telrus.drive.core.CoreEngineGateway
import id.telrus.drive.core.EngineStore
import id.telrus.drive.core.Effect
import id.telrus.drive.core.ErrorCode
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Query
import id.telrus.drive.core.Reply
import id.telrus.drive.core.Secret
import id.telrus.drive.core.Transfer
import id.telrus.drive.core.TransferSource
import id.telrus.drive.core.TransferState
import id.telrus.drive.core.UniFFIEngineGateway
import id.telrus.drive.platform.AppSettings
import id.telrus.drive.platform.ThemeMode
import id.telrus.drive.ui.AppShell
import id.telrus.drive.ui.AppViewModel
import id.telrus.drive.ui.PreviewTarget
import id.telrus.drive.ui.Route
import id.telrus.drive.ui.screens.openApiSite
import id.telrus.drive.ui.theme.TelRusTheme
import java.io.File
import java.time.Duration
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.shadows.ShadowDialog

private typealias ScreenRule = AndroidComposeTestRule<ActivityScenarioRule<ComponentActivity>, ComponentActivity>

/** Opens the whole app at [route] with the given engine. */
private class Session(private val rule: ScreenRule, gateway: CoreEngineGateway, settings: AppSettings = AppSettings(), route: String) {
    val store = EngineStore(gateway, CoroutineScope(Dispatchers.Unconfined), Dispatchers.Unconfined)
    val vm = AppViewModel(RuntimeEnvironment.getApplication() as DriveApp, store)
    lateinit var nav: NavHostController

    init {
        rule.setContent {
            nav = rememberNavController()
            TelRusTheme(settings) { AppShell(vm, if (route == Route.WELCOME) route else Route.FILES, nav) }
        }
        rule.waitUntil(5_000) { vm.settings.value != null }
        if (route != Route.WELCOME && route != Route.FILES) rule.runOnIdle { nav.navigate(route) }
        rule.waitForIdle()
    }

    fun text(id: Int, vararg args: Any) = rule.activity.getString(id, *args)

    /** Saves what is on screen, a dialog or sheet included. */
    fun shot(name: String) {
        val folder = File(System.getProperty("telrus.shots") ?: return).apply { mkdirs() }
        rule.waitForIdle()
        val dialog = ShadowDialog.getLatestDialog()?.takeIf { it.isShowing }
        val bitmap = if (dialog == null) {
            rule.onRoot().captureToImage().asAndroidBitmap()
        } else {
            // Pixel copies of a dialog window are cropped here, so its views are drawn directly.
            rule.runOnUiThread {
                val view = dialog.window!!.decorView
                Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888).also {
                    it.eraseColor(android.graphics.Color.GRAY)
                    view.draw(android.graphics.Canvas(it))
                }
            }
        }
        File(folder, "$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}

/** Opens every screen in several looks and checks what a screen reader and a finger need. */
@RunWith(ParameterizedRobolectricTestRunner::class)
class ScreensTest(private val look: Look, private val route: String) {
    enum class Look(val qualifiers: String, val theme: ThemeMode, val fontScale: Float = 1f, val engine: Boolean = true) {
        LightEn("en-w412dp-h915dp-xhdpi", ThemeMode.Light),
        BlackIdLargeText("in-w360dp-h740dp-xhdpi", ThemeMode.Black, 1.5f),
        DarkWide("en-w900dp-h700dp-mdpi", ThemeMode.Dark),
        LightNoEngine("in-w412dp-h915dp-xhdpi", ThemeMode.Light, engine = false),
    }

    companion object {
        private val routes = listOf(
            Route.WELCOME, Route.SETUP, Route.SIGN_IN, Route.FILES, Route.TRANSFERS, Route.BACKUP, Route.MORE, Route.ACCOUNTS, Route.BOTS, Route.CHANNELS,
            Route.ENCRYPTION, Route.TRASH, Route.OFFLINE, Route.STORAGE, Route.PERMISSIONS, Route.PROXY, Route.SETTINGS, Route.DIAGNOSTICS, Route.LICENSES,
            Route.PREVIEW,
        )

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0} {1}")
        fun cases() = Look.entries.flatMap { look -> routes.map { arrayOf<Any>(look, it) } }
    }

    @get:Rule
    val rule = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun opens() {
        RuntimeEnvironment.setQualifiers(look.qualifiers)
        RuntimeEnvironment.setFontScale(look.fontScale)
        rule.activityRule.scenario.recreate()
        val app = RuntimeEnvironment.getApplication()
        val gateway = if (look.engine) PreviewGateway(System.currentTimeMillis() / 1000) else UniFFIEngineGateway(app.filesDir, app.cacheDir) {}
        val session = Session(rule, gateway, AppSettings(theme = look.theme), route)
        if (route == Route.PREVIEW) {
            val files = runBlocking { PreviewGateway(NOW).query(Query.Folder(null)) }
            rule.runOnIdle { session.vm.preview.value = PreviewTarget.Stored(files.first { it.name == "notes.md" }, files) }
            rule.waitForIdle()
        }
        if (route == Route.LICENSES) rule.waitUntil(5_000) { rule.onAllNodes(hasText("Plus Jakarta", substring = true)).fetchSemanticsNodes().isNotEmpty() }
        assertEquals(route, session.nav.currentDestination?.route)
        session.shot("$route-$look")

        val least = 48 * rule.activity.resources.displayMetrics.density - 1
        for (node in rule.onAllNodes(androidx.compose.ui.test.hasClickAction()).fetchSemanticsNodes()) {
            val config = node.config
            val label = config.getOrNull(SemanticsProperties.Text)?.joinToString { it.text }.orEmpty() +
                config.getOrNull(SemanticsProperties.ContentDescription)?.joinToString().orEmpty() + config.getOrNull(SemanticsActions.OnClick)?.label.orEmpty()
            assertTrue("control without a name at ${node.boundsInRoot}", label.isNotBlank())
            val touch = node.touchBoundsInRoot
            assertTrue("$label is only ${touch.size}", maxOf(touch.width, node.size.width.toFloat()) >= least && maxOf(touch.height, node.size.height.toFloat()) >= least)
        }
        assertTrue(rule.onAllNodes(hasText("%1", substring = true)).fetchSemanticsNodes().isEmpty())
    }
}

/** Uses the app the way a person does. */
@RunWith(RobolectricTestRunner::class)
class FlowTest {
    @get:Rule
    val rule = createAndroidComposeRule<ComponentActivity>()

    private fun open(route: String, gateway: CoreEngineGateway = PreviewGateway(System.currentTimeMillis() / 1000)): Session {
        RuntimeEnvironment.setQualifiers("en-w412dp-h915dp-xhdpi")
        rule.activityRule.scenario.recreate()
        return Session(rule, gateway, route = route)
    }

    private fun click(text: String) = rule.onAllNodesWithText(text).onFirst().performClick()

    @Test
    fun `wallpaper color setting explains disabled accent choices`() {
        val session = open(Route.SETTINGS)
        val dynamic = rule.onNodeWithText(session.text(R.string.settings_dynamic))
        val accent = rule.onNodeWithText(session.text(R.string.palette_petrol))
        val note = rule.onAllNodesWithText(session.text(R.string.settings_palette_dynamic_note))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            dynamic.assertIsOff().performClick()
            rule.waitUntil(5_000) { note.fetchSemanticsNodes().isNotEmpty() }
            note.assertCountEquals(1)
            accent.assertIsNotEnabled()
        } else {
            dynamic.assertIsNotEnabled()
            note.assertCountEquals(0)
            accent.assertIsEnabled()
        }
    }

    @Test
    fun `adding an account is unavailable when phone auth is not wired`() {
        val app = RuntimeEnvironment.getApplication()
        val session = open(Route.ACCOUNTS, UniFFIEngineGateway(app.filesDir, app.cacheDir) {})
        rule.onNodeWithContentDescription(session.text(R.string.accounts_add)).assertIsNotEnabled()
        val add = rule.onNodeWithContentDescription(session.text(R.string.accounts_add)).fetchSemanticsNode()
        assertEquals(session.text(R.string.engine_missing_short), add.config[SemanticsProperties.StateDescription])
    }

    @Test
    fun `new folder dialog focuses its name field`() {
        val session = open(Route.FILES, FakeGateway())
        rule.onNodeWithContentDescription(session.text(R.string.files_new)).performClick()
        rule.onNodeWithText(session.text(R.string.files_new_folder)).performClick()
        // Inspect the dialog's Android accessibility tree directly, then close it before Compose idling.
        val dialog = requireNotNull(ShadowDialog.getLatestDialog()?.takeIf { it.isShowing })
        val focusedName = java.util.concurrent.atomic.AtomicBoolean()
        val nodesSeen = StringBuilder()
        val label = session.text(R.string.files_folder_name)
        rule.activityRule.scenario.onActivity {
            val nodes = java.util.ArrayDeque<android.view.accessibility.AccessibilityNodeInfo>()
            dialog.window?.decorView?.createAccessibilityNodeInfo()?.let(nodes::add)
            while (nodes.isNotEmpty()) {
                val node = nodes.removeFirst()
                val text = listOfNotNull(node.text?.toString(), node.hintText?.toString(), node.contentDescription?.toString())
                if (node.isEditable) {
                    nodesSeen.append("text=$text focused=${node.isFocused}; ")
                    if (text.any { label in it } && node.isFocused) focusedName.set(true)
                }
                for (index in 0 until node.childCount) node.getChild(index)?.let(nodes::addLast)
            }
            dialog.dismiss()
        }
        assertTrue("Expected the $label accessibility node to hold focus: $nodesSeen", focusedName.get())
    }

    @Test
    fun `phone sign in shows each step`() = with(open(Route.SIGN_IN)) {
        rule.onNodeWithText(text(R.string.auth_send_code)).assertIsNotEnabled()
        rule.onNode(hasSetTextAction()).performTextInput("+628120000001")
        rule.onNodeWithText(text(R.string.auth_send_code)).assertIsEnabled().performClick()
        val codeNotice = rule.onNodeWithText(text(R.string.auth_code_sent, "+62 *** 0001"))
        codeNotice.assertIsDisplayed()
        assertEquals(LiveRegionMode.Polite, codeNotice.fetchSemanticsNode().config.getOrNull(SemanticsProperties.LiveRegion))
        shot("flow-code")
        rule.onNode(hasSetTextAction()).performTextInput("12345")
        click(text(R.string.auth_check_code))
        rule.onNodeWithText(text(R.string.auth_submit_password)).assertIsNotEnabled()
        rule.onNode(hasSetTextAction()).performTextInput("secret")
        click(text(R.string.auth_submit_password))
        rule.onNodeWithText(text(R.string.auth_done)).assertIsDisplayed()
        Unit
    }

    @Test
    fun `auth moves focus to each newly requested credential`() {
        val gateway = FakeGateway(run = {
            when (it) {
                is Command.StartPhone -> Reply.CodeSent("+62 *** 0001", 60)
                is Command.SubmitCode -> Reply.PasswordNeeded
                else -> Reply.SignedIn
            }
        })
        val session = open(Route.SIGN_IN, gateway)

        rule.onNodeWithText(session.text(R.string.auth_phone)).performTextInput("+628120000001")
        click(session.text(R.string.auth_send_code))
        val code = rule.onNodeWithText(session.text(R.string.auth_code))
        assertTrue(code.fetchSemanticsNode().config.getOrNull(SemanticsProperties.Focused) == true)
        code.performTextInput("12345")
        code.performImeAction()
        val password = rule.onNodeWithText(session.text(R.string.auth_password))
        assertTrue(password.fetchSemanticsNode().config.getOrNull(SemanticsProperties.Focused) == true)
    }

    @Test
    fun `auth IME done submits phone code and password steps`() {
        val gateway = FakeGateway(run = {
            when (it) {
                is Command.StartPhone -> Reply.CodeSent("+62 *** 0001", 60)
                is Command.SubmitCode -> Reply.PasswordNeeded
                is Command.SubmitPassword -> Reply.SignedIn
                else -> Reply.Done
            }
        })
        val session = open(Route.SIGN_IN, gateway)

        val phone = rule.onNodeWithText(session.text(R.string.auth_phone))
        phone.performClick()
        phone.performTextInput("+628120000001")
        phone.performImeAction()
        rule.onNodeWithText(session.text(R.string.auth_code_sent, "+62 *** 0001")).assertIsDisplayed()
        val code = rule.onNodeWithText(session.text(R.string.auth_code))
        code.performClick()
        code.performTextInput("12345")
        code.performImeAction()
        val password = rule.onNodeWithText(session.text(R.string.auth_password))
        password.performClick()
        password.performTextInput("secret")
        password.performImeAction()
        rule.onNodeWithText(session.text(R.string.auth_done)).assertIsDisplayed()

        assertEquals(3, gateway.executed.size)
        assertEquals("+628120000001", (gateway.executed[0] as Command.StartPhone).phone.value)
        assertEquals("12345", (gateway.executed[1] as Command.SubmitCode).code.value)
        assertEquals("secret", (gateway.executed[2] as Command.SubmitPassword).password.value)
    }

    @Test
    fun `auth validation errors are exposed to accessibility services`() {
        val gateway = FakeGateway(run = { if (it is Command.StartPhone) Reply.CodeSent("+62 *** 0001", 60) else Reply.Done })
        val session = open(Route.SIGN_IN, gateway)

        val phone = rule.onNodeWithText(session.text(R.string.auth_phone))
        phone.performClick()
        phone.performTextInput("123")
        val phoneError = rule.onNode(hasSetTextAction()).fetchSemanticsNode().config.getOrNull(SemanticsProperties.Error)
        assertEquals(session.text(R.string.invalid_phone), phoneError)

        phone.performTextReplacement("+628120000001")
        phone.performImeAction()
        val code = rule.onNodeWithText(session.text(R.string.auth_code))
        code.performClick()
        code.performTextInput("12")
        val codeError = rule.onNode(hasSetTextAction()).fetchSemanticsNode().config.getOrNull(SemanticsProperties.Error)
        assertEquals(session.text(R.string.invalid_code), codeError)
    }

    @Test
    fun `phone IME does not submit when engine method is unavailable`() {
        val gateway = FakeGateway(unavailableFunctions = setOf(Fn.START_PHONE))
        val session = open(Route.SIGN_IN, gateway)
        val phone = rule.onNodeWithText(session.text(R.string.auth_phone))
        phone.performClick()
        phone.performTextInput("123")
        phone.performImeAction()
        assertTrue(gateway.executed.isEmpty())
        phone.performTextReplacement("+628120000001")
        phone.performImeAction()
        assertTrue(gateway.executed.isEmpty())
    }

    @Test
    fun `code IME does not submit when engine method is unavailable`() {
        val gateway = FakeGateway(
            run = { if (it is Command.StartPhone) Reply.CodeSent("+62 *** 0001", 60) else Reply.Done },
            unavailableFunctions = setOf(Fn.SUBMIT_CODE),
        )
        val session = open(Route.SIGN_IN, gateway)
        val phone = rule.onNodeWithText(session.text(R.string.auth_phone))
        phone.performClick()
        phone.performTextInput("+628120000001")
        phone.performImeAction()
        val code = rule.onNodeWithText(session.text(R.string.auth_code))
        code.performClick()
        code.performTextInput("12345")
        code.performImeAction()
        assertEquals(1, gateway.executed.size)
        assertTrue(gateway.executed.single() is Command.StartPhone)
    }

    @Test
    fun `password IME does not submit when engine method is unavailable`() {
        val gateway = FakeGateway(
            run = {
                when (it) {
                    is Command.StartPhone -> Reply.CodeSent("+62 *** 0001", 60)
                    is Command.SubmitCode -> Reply.PasswordNeeded
                    else -> Reply.Done
                }
            },
            unavailableFunctions = setOf(Fn.SUBMIT_PASSWORD),
        )
        val session = open(Route.SIGN_IN, gateway)
        val phone = rule.onNodeWithText(session.text(R.string.auth_phone))
        phone.performClick()
        phone.performTextInput("+628120000001")
        phone.performImeAction()
        val code = rule.onNodeWithText(session.text(R.string.auth_code))
        code.performClick()
        code.performTextInput("12345")
        code.performImeAction()
        val password = rule.onNodeWithText(session.text(R.string.auth_password))
        password.performClick()
        password.performTextInput("sample-password")
        password.performImeAction()
        assertEquals(2, gateway.executed.size)
        assertTrue(gateway.executed.none { it is Command.SubmitPassword })
    }

    @Test
    fun `password IME clears input after submission even when authentication fails`() {
        val gateway = FakeGateway(run = {
            when (it) {
                is Command.StartPhone -> Reply.CodeSent("+62 *** 0001", 60)
                is Command.SubmitCode -> Reply.PasswordNeeded
                is Command.SubmitPassword -> failure(ErrorCode.AuthPassword)
                else -> Reply.Done
            }
        })
        val session = open(Route.SIGN_IN, gateway)
        val phone = rule.onNodeWithText(session.text(R.string.auth_phone))
        phone.performClick()
        phone.performTextInput("+628120000001")
        phone.performImeAction()
        val code = rule.onNodeWithText(session.text(R.string.auth_code))
        code.performClick()
        code.performTextInput("12345")
        code.performImeAction()
        val password = rule.onNodeWithText(session.text(R.string.auth_password))
        password.performClick()
        password.performTextInput("sample-password")
        password.performImeAction()
        assertEquals("sample-password", (gateway.executed.last() as Command.SubmitPassword).password.value)
        password.performTextInput("retry")
        password.performImeAction()
        assertEquals("retry", (gateway.executed.last() as Command.SubmitPassword).password.value)
    }

    @Test
    fun `qr code is replaced by a new one after it expired`() {
        val gateway = FakeGateway()
        gateway.run = { if (it is Command.StartQr) Reply.Qr("h", Secret("tg://login?token=x"), System.currentTimeMillis() / 1000 + 60) else failure(ErrorCode.AuthQr) }
        val session = open(Route.SIGN_IN, FakeQr(gateway))
        click(session.text(R.string.auth_use_qr))
        session.shot("flow-qr")
        gateway.run = { failure(ErrorCode.AuthQr) }
        session.store.execute(Command.PollQr("h"))
        // The screen looks at the clock once a second.
        rule.mainClock.advanceTimeBy(1_500)
        rule.waitForIdle()
        val expiredNotice = rule.onNodeWithText(session.text(R.string.auth_qr_expired))
        expiredNotice.assertIsDisplayed()
        assertEquals(LiveRegionMode.Polite, expiredNotice.fetchSemanticsNode().config.getOrNull(SemanticsProperties.LiveRegion))
        rule.onNodeWithText(session.text(R.string.auth_qr_new)).assertIsEnabled()
    }

    /** Keeps the running QR login waiting. Only a poll sent by the test fails. */
    private class FakeQr(private val inner: FakeGateway) : CoreEngineGateway by inner {
        private var polls = 0
        override suspend fun execute(command: Command): Reply = if (command is Command.PollQr && polls++ == 0) Reply.QrPending else inner.execute(command)
    }

    @Test
    fun `folder selection opens the folder move contract and submits folder move`() {
        val gateway = FakeGateway()
        gateway.answer(Query.Folder(null), runBlocking { PreviewGateway(NOW).query(Query.Folder(null)) })
        val session = open(Route.FILES, gateway)

        rule.onNodeWithText("Sample folder").performClickLong()
        rule.onNodeWithContentDescription(session.text(R.string.file_move)).assertIsEnabled().performClick()
        rule.onNodeWithText(session.text(R.string.file_choose_destination)).assertIsDisplayed()
        rule.onNodeWithText(session.text(R.string.file_move_here)).performClick()
        rule.waitForIdle()

        assertEquals(Command.Move(listOf("d1"), null, folders = true), gateway.executed.last())
    }

    @Test
    fun `mixed file and folder selection cannot start a move`() = with(open(Route.FILES)) {
        rule.onNodeWithText("Sample folder").performClickLong()
        rule.onNodeWithText("sample-photo.jpg").performClickLong()
        assertEquals(setOf("d1", "f1"), vm.browse.value.selection)
        rule.onNodeWithContentDescription(text(R.string.file_move)).assertIsNotEnabled()
        rule.onNodeWithText(text(R.string.file_move_mixed_note)).assertIsDisplayed()
        Unit
    }

    @Test
    fun `selecting files offers actions and trash asks first`() = with(open(Route.FILES)) {
        rule.onNodeWithText("sample-photo.jpg").performClickLong()
        shot("flow-selection")
        val names = rule.onAllNodesWithText("sample-photo.jpg").fetchSemanticsNodes().size
        assertTrue(names > 0)
        assertEquals(setOf("f1"), vm.browse.value.selection)
        rule.onNodeWithContentDescription(text(R.string.file_to_trash)).performClick()
        shot("flow-trash")
        assertTrue(rule.onAllNodes(isRoot()).fetchSemanticsNodes().size > 1)
        Unit
    }

    private fun androidx.compose.ui.test.SemanticsNodeInteraction.performClickLong() {
        performSemanticsLong()
        rule.waitForIdle()
    }

    private fun androidx.compose.ui.test.SemanticsNodeInteraction.performSemanticsLong() {
        val action = fetchSemanticsNode().config.getOrNull(SemanticsActions.OnLongClick)?.action
        rule.runOnUiThread { assertTrue("no long press action", action?.invoke() == true) }
    }

    @Test
    fun `setup site explains when no browser can open it`() {
        val session = open(Route.SETUP)
        val noBrowser = object : ContextWrapper(RuntimeEnvironment.getApplication()) {
            override fun startActivity(intent: Intent) {
                throw ActivityNotFoundException("no handler")
            }
        }
        var fallbackShown = false
        openApiSite(noBrowser) {
            fallbackShown = true
            session.store.notify(Effect.Notify(R.string.setup_browser_unavailable, error = true))
        }

        assertTrue(fallbackShown)
        rule.onNodeWithText(session.text(R.string.setup_browser_unavailable)).assertIsDisplayed()
        session.shot("flow-setup-browser-unavailable")
    }

    @Test
    fun `search waits for typing to stop and shows matches`() = with(open(Route.FILES)) {
        rule.runOnIdle { vm.type("report") }
        rule.onNodeWithText(text(R.string.files_search)).assertIsDisplayed()
        assertEquals("", vm.browse.value.searched)
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(AppViewModel.SEARCH_DELAY + 50))
        assertEquals("report", vm.browse.value.searched)
        rule.waitForIdle()
        rule.onNodeWithText("sample-report.pdf").assertIsDisplayed()
        assertTrue(rule.onAllNodesWithText("sample-photo.jpg").fetchSemanticsNodes().isEmpty())
        shot("flow-search")
    }

    @Test
    fun `empty transfer filter explains and returns to all transfers`() {
        val gateway = FakeGateway()
        gateway.answer(Query.Transfers, listOf(Transfer("upload", TransferSource.Upload, "sample-upload.bin", TransferState.Queued, 0, 100)))
        val session = open(Route.TRANSFERS, gateway)

        rule.onNodeWithText(session.text(R.string.transfer_tab_downloads)).performClick()
        rule.onNodeWithText(session.text(R.string.transfers_filter_empty)).assertIsDisplayed()
        rule.onNodeWithText(session.text(R.string.transfers_filter_empty_body)).assertIsDisplayed()
        session.shot("flow-transfers-filter-empty")

        rule.onNodeWithText(session.text(R.string.transfers_show_all)).performClick()
        rule.onNodeWithText("sample-upload.bin").assertIsDisplayed()
    }

    @Test
    fun `pausing a transfer changes its actions`() = with(open(Route.TRANSFERS)) {
        val pause = rule.onAllNodes(androidx.compose.ui.test.hasContentDescription(text(R.string.transfer_pause)))
        assertEquals(1, pause.fetchSemanticsNodes().size)
        pause.onFirst().performClick()
        rule.waitForIdle()
        assertTrue(pause.fetchSemanticsNodes().isEmpty())
        assertEquals(0, store.state.value.activeTransfers)
    }

    @Test
    fun `no bot can be added when all seats are taken`() {
        val gateway = FakeGateway()
        gateway.answer(Query.Channels, listOf(Channel("c", "Sample", true, 0, null, 90, null)))
        gateway.answer(Query.Bots, listOf(Bot(1, "sample_bot", BotState.Healthy, null, 60, 5)))
        gateway.answer(Query.Quota("c"), AdminQuota(49, 50))
        val session = open(Route.BOTS, gateway)
        val add = rule.onNodeWithContentDescription(session.text(R.string.bots_add))
        add.assertIsEnabled()
        rule.onNodeWithText(session.text(R.string.bots_quota_warning, "50")).assertIsDisplayed()
        gateway.answer(Query.Quota("c"), AdminQuota(50, 50))
        session.store.load(Query.Quota("c"))
        rule.waitForIdle()
        add.assertIsNotEnabled()
        rule.onNodeWithText(session.text(R.string.bots_quota_full)).assertIsDisplayed()
        session.shot("flow-bots-full")
    }

    @Test
    fun `clearing previews asks first and leaves offline files out`() {
        val gateway = FakeGateway()
        gateway.answer(Query.StorageUse, runBlocking { PreviewGateway(NOW).query(Query.StorageUse) })
        val session = open(Route.STORAGE, gateway)
        val clear = rule.onAllNodesWithText(session.text(R.string.storage_clear))
        clear[1].performClick()
        assertTrue(gateway.executed.isEmpty())
        session.shot("flow-clear")
        val confirm = rule.onAllNodesWithText(session.text(R.string.storage_clear))
        confirm[confirm.fetchSemanticsNodes().lastIndex].performClick()
        rule.waitForIdle()
        assertEquals(listOf<Command>(Command.ClearCache(id.telrus.drive.core.CacheCategory.Previews)), gateway.executed)
    }

    @Test
    fun `controls without an engine function are off and explained`() {
        val app = RuntimeEnvironment.getApplication()
        val session = open(Route.SETUP, UniFFIEngineGateway(app.filesDir, app.cacheDir) {})
        rule.onNodeWithText(session.text(R.string.setup_api_id)).performTextInput("12345")
        rule.onAllNodes(hasSetTextAction())[1].performTextInput("0123456789abcdef0123456789abcdef")
        rule.onNodeWithText(session.text(R.string.setup_format_ok)).assertIsDisplayed()
        rule.onNodeWithText(session.text(R.string.action_save)).performScrollTo().assertIsNotEnabled()
        assertFalse(session.store.state.value.apiSaved)
    }

    @Test
    fun `failed list offers another try`() {
        val gateway = FakeGateway()
        val session = open(Route.PROXY, gateway)
        rule.onNodeWithText(session.text(R.string.error_network)).assertIsDisplayed()
        session.shot("flow-error")
        gateway.answer(Query.Proxies, emptyList())
        click(session.text(R.string.action_retry))
        rule.onNodeWithText(session.text(R.string.proxy_empty)).assertIsDisplayed()
    }

    @Test
    fun `magnet from another app is shown for review and not started`() {
        val gateway = FakeGateway()
        gateway.answer(Query.Transfers, emptyList())
        val session = open(Route.FILES, gateway)
        rule.runOnIdle { session.vm.incoming(android.net.Uri.parse("magnet:?xt=urn:btih:${"a".repeat(40)}")) }
        rule.waitForIdle()
        assertEquals(Route.TRANSFERS, session.nav.currentDestination?.route)
        rule.onNode(hasSetTextAction() and hasText("urn:btih", substring = true)).assertIsDisplayed()
        session.shot("flow-magnet")
        assertTrue(gateway.executed.none { it is Command.DownloadTorrent })
    }

    /** Opens sheets and dialogs that need a tap, for the visual review. */
    @Test
    fun `sheets open from their buttons`() = with(open(Route.FILES)) {
        rule.onNodeWithContentDescription(text(R.string.files_new)).performClick()
        shot("sheet-add")
        assertTrue(rule.onAllNodes(isRoot()).fetchSemanticsNodes().size > 1)
        Unit
    }

    @Test
    fun `proxy form refuses an impossible port`() = with(open(Route.PROXY)) {
        rule.onNodeWithContentDescription(text(R.string.proxy_add)).performClick()
        rule.waitForIdle()
        val fields = rule.onAllNodes(hasSetTextAction())
        fields[0].performTextInput("proxy.example")
        fields[1].performTextReplacement("70000")
        rule.onNodeWithText(text(R.string.invalid_port)).assertExists()
        shot("sheet-proxy")
        rule.onAllNodesWithText(text(R.string.action_save)).onFirst().assertIsNotEnabled()
        fields[1].performTextReplacement("1080")
        rule.onAllNodesWithText(text(R.string.action_save)).onFirst().assertIsEnabled()
        Unit
    }

    @Test
    fun `engine settings are shown and changed through the engine`() = with(open(Route.CHANNELS)) {
        val label = text(R.string.settings_auto_sync)
        rule.onNodeWithText(label).assertIsOn().performClick()
        rule.waitForIdle()
        rule.onNodeWithText(label).assertIsOff()
        assertEquals(false, store.state.value[Query.Settings].data?.autoSync)
        Unit
    }

    @Test
    fun `download limit is marked only after the engine accepted it`() {
        val gateway = FakeGateway()
        gateway.answer(Query.Transfers, runBlocking { PreviewGateway(NOW).query(Query.Transfers) })
        val session = open(Route.TRANSFERS, gateway)
        val name = session.text(R.string.transfer_limit)
        val save = session.text(R.string.action_save)
        val twoMib = "2.0 MB/s"

        fun choose() {
            rule.onAllNodesWithText(name).onFirst().performScrollTo().performClick()
            rule.onNodeWithText(save).assertIsNotEnabled()
            rule.onNodeWithText(twoMib).performClick()
            session.shot("sheet-limit")
            rule.onNodeWithText(save).performClick()
            rule.waitForIdle()
        }
        gateway.run = { failure(ErrorCode.InvalidArgument) }
        choose()
        assertEquals(null, session.store.state.value.speedLimit)
        gateway.run = { id.telrus.drive.core.Reply.Done }
        choose()
        assertEquals(2L shl 20, session.store.state.value.speedLimit)
        assertEquals(Command.LimitSpeed(2L shl 20), gateway.executed.last())
    }

    @Test
    fun `engine log is shown apart from the app log`() {
        val gateway = FakeGateway()
        gateway.answer(Query.EngineLog, listOf(id.telrus.drive.core.LogLine(NOW, "engine wrote this")))
        val session = open(Route.DIAGNOSTICS, gateway)
        rule.onNode(androidx.compose.ui.test.hasScrollToNodeAction()).performScrollToNode(hasText("engine wrote this", substring = true))
        rule.onNodeWithText("engine wrote this", substring = true).assertIsDisplayed()
        assertTrue(session.store.state.value.log.none { "engine wrote this" in it.text })
    }

    @Test
    fun `diagnostics disclose when the engine log is limited`() {
        val gateway = FakeGateway()
        gateway.answer(Query.EngineLog, List(108) { id.telrus.drive.core.LogLine(NOW + it, "engine line $it") })
        val session = open(Route.DIAGNOSTICS, gateway)

        val note = session.text(R.string.diag_logs_limited, 100, 108)
        rule.onNode(androidx.compose.ui.test.hasScrollToNodeAction()).performScrollToNode(hasText(note))
        rule.onNodeWithText(note).assertIsDisplayed()
    }

    @Test
    fun `engine parts have readable names`() = with(open(Route.DIAGNOSTICS)) {
        rule.onNode(androidx.compose.ui.test.hasScrollToNodeAction()).performScrollToNode(hasText(text(R.string.diag_part_mtproto)))
        rule.onNodeWithText(text(R.string.diag_part_mtproto)).assertIsDisplayed()
        assertTrue(rule.onAllNodes(hasText("mtproto")).fetchSemanticsNodes().isEmpty())
    }
}
