package id.telrus.drive.core

import androidx.annotation.StringRes
import id.telrus.drive.R

/** User message for a failure. The code itself stays visible in Diagnostics. */
@get:StringRes
val UiError.textRes: Int
    get() = when (code) {
        ErrorCode.InvalidArgument -> R.string.error_invalid_argument
        ErrorCode.AuthRequired -> R.string.error_auth_required
        ErrorCode.AuthCode -> R.string.error_auth_code
        ErrorCode.AuthPassword -> R.string.error_auth_password
        ErrorCode.AuthQr -> R.string.error_auth_qr
        ErrorCode.NotAuthorized -> R.string.error_not_authorized
        ErrorCode.Network -> R.string.error_network
        ErrorCode.Proxy -> R.string.error_proxy
        ErrorCode.DcMigrate -> R.string.error_dc_migrate
        ErrorCode.Rpc -> R.string.error_rpc
        ErrorCode.FloodWait -> R.string.error_flood_wait
        ErrorCode.Database -> R.string.error_database
        ErrorCode.NotFound -> R.string.error_not_found
        ErrorCode.Integrity -> R.string.error_integrity
        ErrorCode.Crypto -> R.string.error_crypto
        ErrorCode.KeyUnavailable -> R.string.error_key_unavailable
        ErrorCode.Io -> R.string.error_io
        ErrorCode.PathBlocked -> R.string.error_path_blocked
        ErrorCode.Cancelled -> R.string.error_cancelled
        ErrorCode.Shutdown -> R.string.error_shutdown
        ErrorCode.Conflict -> R.string.error_conflict
        ErrorCode.NotImplemented -> R.string.error_not_implemented
        ErrorCode.Unsupported -> R.string.error_unsupported
        ErrorCode.Internal -> R.string.error_internal
    }
