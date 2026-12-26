package id.telrus.drive.ui.screens

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.painter.BitmapPainter
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.core.graphics.createBitmap
import androidx.core.graphics.set
import androidx.core.net.toUri
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import id.telrus.drive.R
import id.telrus.drive.core.AuthStep
import id.telrus.drive.core.Command
import id.telrus.drive.core.Effect
import id.telrus.drive.core.Fn
import id.telrus.drive.core.Secret
import id.telrus.drive.core.Validate
import id.telrus.drive.platform.myTelegram
import id.telrus.drive.platform.open
import id.telrus.drive.ui.ActionButton
import id.telrus.drive.ui.Actions
import id.telrus.drive.ui.EngineButton
import id.telrus.drive.ui.Glyph
import id.telrus.drive.ui.InlineError
import id.telrus.drive.ui.Input
import id.telrus.drive.ui.Kind
import id.telrus.drive.ui.LocalVm
import id.telrus.drive.ui.MissingNote
import id.telrus.drive.ui.Muted
import id.telrus.drive.ui.Page
import id.telrus.drive.ui.Screen
import id.telrus.drive.ui.StatusLabel
import id.telrus.drive.ui.rememberFormat
import id.telrus.drive.ui.rememberNow
import id.telrus.drive.ui.success
import id.telrus.drive.ui.theme.Space
import id.telrus.drive.ui.theme.numbers
import id.telrus.drive.ui.warning
import kotlinx.coroutines.delay

/** Opens the API setup site and reports when no installed app can handle the link. */
internal fun openApiSite(context: Context, onUnavailable: () -> Unit) {
    if (!context.open(myTelegram)) onUnavailable()
}

@Composable
fun WelcomeScreen(onSetup: () -> Unit, onLater: () -> Unit) = Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
    Column(
        Modifier.verticalScroll(rememberScrollState()).systemBarsPadding().padding(Space.xl).widthIn(max = 560.dp),
        verticalArrangement = Arrangement.spacedBy(Space.l),
    ) {
        Text(stringResource(R.string.app_name), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.size(Space.xxl))
        Text(stringResource(R.string.onboarding_title), Modifier.semantics { heading() }, style = MaterialTheme.typography.displaySmall)
        Text(stringResource(R.string.onboarding_body), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
        Spacer(Modifier.size(Space.s))
        listOf(
            R.drawable.ic_key to R.string.onboarding_point_own,
            R.drawable.ic_hard_drive to R.string.onboarding_point_local,
            R.drawable.ic_schedule to R.string.onboarding_point_limits,
        ).forEach { (icon, text) ->
            Row(horizontalArrangement = Arrangement.spacedBy(Space.l)) {
                Glyph(icon, tint = MaterialTheme.colorScheme.primary)
                Text(stringResource(text), style = MaterialTheme.typography.bodyLarge)
            }
        }
        Spacer(Modifier.size(Space.l))
        ActionButton(R.string.onboarding_start, Modifier.fillMaxWidth(), Kind.Primary, onClick = onSetup)
        ActionButton(R.string.onboarding_later, Modifier.fillMaxWidth(), Kind.Quiet, onClick = onLater)
    }
}

@Composable
fun SetupScreen(onBack: () -> Unit, onSignIn: () -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    val context = LocalContext.current
    var id by remember { mutableStateOf("") }
    var hash by remember { mutableStateOf("") }
    val valid = Validate.apiId(id) == null && Validate.apiHash(hash) == null
    // The secret leaves this screen as soon as the engine has stored it.
    LaunchedEffect(state.apiSaved) { if (state.apiSaved) hash = "" }
    Screen(stringResource(R.string.setup_title), onBack) {
        Page {
            item { StatusLabel(R.drawable.ic_warning, stringResource(R.string.auth_mock_only), warning) }
            item { Muted(stringResource(R.string.setup_body)) }
            item {
                ActionButton(R.string.setup_open_site, icon = R.drawable.ic_open_in_new) {
                    openApiSite(context) { vm.store.notify(Effect.Notify(R.string.setup_browser_unavailable, error = true)) }
                }
            }
            item { Input(id, { id = it.filter(Char::isDigit).take(10) }, R.string.setup_api_id, problem = Validate.apiId(id), keyboard = KeyboardType.Number) }
            item { Input(hash, { hash = it.trim().take(64) }, R.string.setup_api_hash, problem = Validate.apiHash(hash), help = R.string.setup_security, secret = true) }
            if (valid) item { StatusLabel(R.drawable.ic_check, stringResource(R.string.setup_format_ok), MaterialTheme.colorScheme.onSurfaceVariant) }
            if (state.apiSaved) item { StatusLabel(R.drawable.ic_check_circle, stringResource(R.string.setup_saved), success) }
            item { MissingNote(Fn.SET_API) }
            item {
                Actions {
                    EngineButton(Fn.SET_API, R.string.action_save, kind = Kind.Primary, enabled = valid) {
                        vm.store.execute(Command.SetApi(id.toInt(), Secret(hash.lowercase())))
                    }
                    ActionButton(R.string.nav_signin, kind = Kind.Quiet, onClick = onSignIn)
                }
            }
        }
    }
}

@Composable
fun SignInScreen(onBack: () -> Unit, onSetup: () -> Unit, onChannels: () -> Unit) {
    val vm = LocalVm.current
    val state by vm.state.collectAsStateWithLifecycle()
    val now = rememberNow()
    val format = rememberFormat()
    val auth = state.auth
    val wait = auth.retryIn(now)
    val run: (Command) -> Unit = vm.store::execute
    Screen(stringResource(R.string.auth_title), onBack) {
        Page {
            item { StatusLabel(R.drawable.ic_warning, stringResource(R.string.auth_mock_only), warning) }
            when (val step = auth.step) {
                AuthStep.Phone -> item {
                    PhoneStep(wait == 0L, vm.store.provides(Fn.START_PHONE), vm.store.provides(Fn.START_QR), onSetup, run)
                }
                is AuthStep.Code -> item {
                    CodeStep(step, auth.resendIn(now), wait == 0L, vm.store.provides(Fn.SUBMIT_CODE), vm.store.provides(Fn.RESEND_CODE), run)
                }
                AuthStep.Password -> item { PasswordStep(wait == 0L, vm.store.provides(Fn.SUBMIT_PASSWORD), run) }
                is AuthStep.Qr -> item { QrStep(step, auth.qrExpired(now), run) }
                AuthStep.Done -> item {
                    Column(verticalArrangement = Arrangement.spacedBy(Space.m)) {
                        StatusLabel(R.drawable.ic_check_circle, stringResource(R.string.auth_done), success)
                        Muted(stringResource(R.string.auth_choose_channel))
                        ActionButton(R.string.auth_open_channels, kind = Kind.Primary, onClick = onChannels)
                    }
                }
            }
            auth.error?.let { item { InlineError(it) } }
            if (wait > 0) item { StatusLabel(R.drawable.ic_hourglass_top, stringResource(R.string.state_cooldown, format.duration(wait)), warning) }
            item { MissingNote(Fn.START_PHONE) }
            if ((auth.step is AuthStep.Code || auth.step == AuthStep.Password) && vm.store.provides(Fn.CANCEL_AUTH)) {
                item { EngineButton(Fn.CANCEL_AUTH, R.string.auth_cancel, kind = Kind.Quiet) { run(Command.CancelAuth) } }
            }
        }
    }
}

@Composable
private fun PhoneStep(ready: Boolean, canSubmit: Boolean, canUseQr: Boolean, onSetup: () -> Unit, run: (Command) -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(Space.m)) {
    var phone by remember { mutableStateOf("") }
    val number = Validate.phoneNumber(phone)
    val submit = { if (number != null && ready && canSubmit) run(Command.StartPhone(Secret(number))) }
    Input(
        phone, { phone = it.take(24) }, R.string.auth_phone, problem = Validate.phone(phone), help = R.string.auth_phone_help, keyboard = KeyboardType.Phone,
        onDone = submit,
    )
    EngineButton(Fn.START_PHONE, R.string.auth_send_code, Modifier.fillMaxWidth(), Kind.Primary, enabled = number != null && ready, onClick = submit)
    if (canUseQr) {
        EngineButton(Fn.START_QR, R.string.auth_use_qr, Modifier.fillMaxWidth(), icon = R.drawable.ic_qr_code_2, enabled = ready) { run(Command.StartQr) }
    } else {
        MissingNote(Fn.START_QR)
    }
    ActionButton(R.string.onboarding_start, kind = Kind.Quiet, onClick = onSetup)
}

@Composable
private fun CodeStep(step: AuthStep.Code, resendIn: Long, ready: Boolean, canSubmit: Boolean, canResend: Boolean, run: (Command) -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(Space.m)) {
    var code by remember { mutableStateOf("") }
    val focusRequester = remember { FocusRequester() }
    val problem = Validate.code(code)
    val submit = {
        if (problem == null && ready && canSubmit) {
            run(Command.SubmitCode(Secret(code)))
            code = ""
        }
    }
    LaunchedEffect(focusRequester) { focusRequester.requestFocus() }
    Muted(
        stringResource(R.string.auth_code_sent, step.phoneMasked),
        Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    )
    Input(
        code, { code = it.filter(Char::isDigit).take(6) }, R.string.auth_code,
        modifier = Modifier.focusRequester(focusRequester), problem = problem, keyboard = KeyboardType.NumberPassword, onDone = submit,
    )
    EngineButton(Fn.SUBMIT_CODE, R.string.auth_check_code, Modifier.fillMaxWidth(), Kind.Primary, enabled = problem == null && ready, onClick = submit)
    if (canResend && resendIn > 0) {
        Text(
            stringResource(R.string.auth_resend_in, rememberFormat().duration(resendIn)), color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodyMedium.numbers(),
        )
    } else if (canResend) {
        EngineButton(Fn.RESEND_CODE, R.string.auth_resend, kind = Kind.Quiet, enabled = ready) { run(Command.ResendCode) }
    } else {
        MissingNote(Fn.RESEND_CODE)
    }
}

@Composable
private fun PasswordStep(ready: Boolean, canSubmit: Boolean, run: (Command) -> Unit) = Column(verticalArrangement = Arrangement.spacedBy(Space.m)) {
    var password by remember { mutableStateOf("") }
    val focusRequester = remember { FocusRequester() }
    val submit = { if (password.isNotEmpty() && ready && canSubmit) { run(Command.SubmitPassword(Secret(password))); password = "" } }
    LaunchedEffect(focusRequester) { focusRequester.requestFocus() }
    Input(
        password, { password = it }, R.string.auth_password,
        modifier = Modifier.focusRequester(focusRequester), help = R.string.auth_password_help, secret = true, onDone = submit,
    )
    EngineButton(Fn.SUBMIT_PASSWORD, R.string.auth_submit_password, Modifier.fillMaxWidth(), Kind.Primary, enabled = password.isNotEmpty() && ready, onClick = submit)
}

@Composable
private fun QrStep(step: AuthStep.Qr, expired: Boolean, run: (Command) -> Unit) = Column(
    Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(Space.m), horizontalAlignment = Alignment.CenterHorizontally,
) {
    val context = LocalContext.current
    val store = LocalVm.current.store
    Muted(stringResource(R.string.auth_qr_help))
    if (expired) {
        StatusLabel(
            R.drawable.ic_schedule,
            stringResource(R.string.auth_qr_expired),
            warning,
            Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
        )
        EngineButton(Fn.START_QR, R.string.auth_qr_new, kind = Kind.Primary) { run(Command.StartQr) }
    } else {
        // Each call may wait inside the engine, so the next one starts only after the answer.
        LaunchedEffect(step.handle) {
            while (true) {
                store.call(Command.PollQr(step.handle))
                delay(3000)
            }
        }
        val picture = remember(step.url) { qrPainter(step.url.value) }
        // Scanners need dark modules on white, also in the dark theme.
        Surface(color = Color.White, shape = MaterialTheme.shapes.medium) {
            Image(picture, stringResource(R.string.auth_use_qr), Modifier.padding(Space.l).widthIn(max = 260.dp).fillMaxWidth().aspectRatio(1f))
        }
        Muted(stringResource(R.string.auth_qr_waiting))
        ActionButton(R.string.auth_qr_open, icon = R.drawable.ic_open_in_new) {
            // Only Telegram's own scheme is opened, whatever the engine returned.
            if (step.url.value.startsWith("tg://")) context.open(Intent(Intent.ACTION_VIEW, step.url.value.toUri()))
        }
    }
    EngineButton(Fn.CANCEL_AUTH, R.string.auth_use_phone, kind = Kind.Quiet) { run(Command.CancelAuth) }
}

private fun qrPainter(text: String): BitmapPainter {
    val matrix = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0, mapOf(EncodeHintType.MARGIN to 0))
    val bitmap = createBitmap(matrix.width, matrix.height)
    for (y in 0 until matrix.height) {
        for (x in 0 until matrix.width) bitmap[x, y] = if (matrix[x, y]) android.graphics.Color.BLACK else android.graphics.Color.WHITE
    }
    return BitmapPainter(bitmap.asImageBitmap(), filterQuality = FilterQuality.None)
}
