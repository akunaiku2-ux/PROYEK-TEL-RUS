package id.telrus.drive.platform

import android.content.Context
import androidx.activity.ComponentActivity
import androidx.annotation.StringRes
import androidx.biometric.AuthenticationRequest
import androidx.biometric.AuthenticationResult
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_WEAK
import androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import androidx.biometric.BiometricPrompt
import androidx.biometric.registerForAuthenticationResult
import id.telrus.drive.R
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Whether the interface is hidden. This is a gate on the screen, it does not encrypt anything. */
class AppLock(private val now: () -> Long) {
    data class State(val locked: Boolean = false, @param:StringRes val message: Int? = null)

    private val _state = MutableStateFlow(State())
    val state: StateFlow<State> = _state.asStateFlow()
    private var enabled = false
    private var leftAt: Long? = null

    /** Called with the stored setting. A fresh process starts locked. */
    fun configure(on: Boolean, freshStart: Boolean) {
        enabled = on
        if (!on) _state.value = State() else if (freshStart) _state.value = State(locked = true)
    }

    fun left() {
        leftAt = now()
    }

    fun returned() {
        val away = leftAt?.let { now() - it } ?: return
        leftAt = null
        // A clock that moved backwards counts as a long absence.
        if (enabled && (away >= GRACE_SECONDS || away < 0)) _state.value = State(locked = true)
    }

    fun succeeded() {
        _state.value = State()
    }

    fun failed(code: Int) {
        val message = when (code) {
            BiometricPrompt.ERROR_USER_CANCELED, BiometricPrompt.ERROR_CANCELED, BiometricPrompt.ERROR_NEGATIVE_BUTTON -> null
            BiometricPrompt.ERROR_LOCKOUT, BiometricPrompt.ERROR_LOCKOUT_PERMANENT -> R.string.lock_lockout
            BiometricPrompt.ERROR_NO_BIOMETRICS, BiometricPrompt.ERROR_NO_DEVICE_CREDENTIAL, BiometricPrompt.ERROR_HW_NOT_PRESENT ->
                R.string.lock_unavailable
            else -> R.string.lock_failed
        }
        _state.value = _state.value.copy(message = message)
    }

    companion object {
        const val GRACE_SECONDS = 30L

        fun available(context: Context) =
            BiometricManager.from(context).canAuthenticate(BIOMETRIC_WEAK or DEVICE_CREDENTIAL) == BiometricManager.BIOMETRIC_SUCCESS
    }
}

/** Shows the system prompt. Must be created before the activity starts. */
class BiometricGate(activity: ComponentActivity) {
    private var onResult: (Int?) -> Unit = {}

    private val launcher = activity.registerForAuthenticationResult { result ->
        when (result) {
            is AuthenticationResult.Success -> onResult(null)
            is AuthenticationResult.Error -> onResult(result.errorCode)
            is AuthenticationResult.CustomFallbackSelected -> onResult(BiometricPrompt.ERROR_CANCELED)
        }
    }

    /** [done] receives null on success, otherwise the error code. */
    fun ask(title: String, done: (Int?) -> Unit) {
        onResult = done
        launcher.launch(
            AuthenticationRequest.biometricRequest(title, AuthenticationRequest.Biometric.Fallback.DeviceCredential) {
                setMinStrength(AuthenticationRequest.Biometric.Strength.Class2)
                setIsConfirmationRequired(false)
            },
        )
    }
}
