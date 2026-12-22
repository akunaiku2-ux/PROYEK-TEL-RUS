package id.telrus.drive.core

import androidx.annotation.StringRes
import id.telrus.drive.R

/**
 * Checks for user input. Limits come from `docs/contracts/core-api-spec.md`.
 * Every function returns the message to show, or null when the value is fine.
 */
object Validate {
    const val NOTE_MAX = 64 * 1024
    const val TORRENT_MAX = 16L * 1024 * 1024
    const val PASSPHRASE_MIN = 12

    private val hex32 = Regex("[0-9a-fA-F]{32}")
    private val hex64 = Regex("[0-9a-fA-F]{64}")
    private val token = Regex("[0-9]{5,}:[A-Za-z0-9_-]{30,}")
    private val hostName = Regex("[A-Za-z0-9.:-]{1,253}")
    private val authority = Regex("(\\[[0-9a-fA-F:.]+]|[\\p{L}\\p{N}._-]+)(?::([0-9]{1,5}))?")
    private val stream = Regex("http://127\\.0\\.0\\.1:([0-9]{1,5})/[\\x21\\x23-\\x7E]+")
    private val v1 = Regex("urn:btih:([0-9a-fA-F]{40}|[A-Za-z2-7]{32})")
    private val v2 = Regex("urn:btmh:1220[0-9a-fA-F]{64}")

    @StringRes
    fun apiId(text: String): Int? = when {
        text.isBlank() -> R.string.invalid_required
        (text.trim().toIntOrNull() ?: 0) > 0 -> null
        else -> R.string.invalid_api_id
    }

    @StringRes
    fun apiHash(text: String): Int? = when {
        text.isBlank() -> R.string.invalid_required
        hex32.matches(text.trim()) -> null
        else -> R.string.invalid_api_hash
    }

    /** Number in E.164 form, or null. */
    fun phoneNumber(text: String): String? =
        text.filterNot { it in " -()" }.takeIf { Regex("\\+[1-9][0-9]{6,14}").matches(it) }

    @StringRes
    fun phone(text: String): Int? = when {
        text.isBlank() -> R.string.invalid_required
        phoneNumber(text) == null -> R.string.invalid_phone
        else -> null
    }

    @StringRes
    fun code(text: String): Int? = if (Regex("[0-9]{5,6}").matches(text.trim())) null else R.string.invalid_code

    @StringRes
    fun itemName(text: String): Int? {
        val name = text.trim()
        return when {
            name.isEmpty() -> R.string.invalid_required
            name.codePointCount(0, name.length) > 255 || name.any { it == '/' || it == '\\' || it.isISOControl() } || ".." in name -> R.string.invalid_name
            else -> null
        }
    }

    @StringRes
    fun channelTitle(text: String): Int? {
        val title = text.trim()
        return when (title.codePointCount(0, title.length)) {
            0 -> R.string.invalid_required
            in 1..128 -> null
            else -> R.string.invalid_title
        }
    }

    @StringRes
    fun botToken(text: String): Int? = if (token.matches(text.trim())) null else R.string.invalid_bot_token

    @StringRes
    fun passphrase(first: String, second: String): Int? = when {
        first.codePointCount(0, first.length) < PASSPHRASE_MIN -> R.string.invalid_passphrase_length
        first != second -> R.string.invalid_passphrase_match
        else -> null
    }

    /** 0 weak, 1 fair, 2 good. A rough hint from length and variety, never a guarantee. */
    fun passphraseStrength(text: String): Int {
        val unique = text.toSet().size
        return when {
            text.length >= 20 && unique >= 10 -> 2
            text.length >= 14 && unique >= 8 -> 1
            else -> 0
        }
    }

    /** A public download link. The engine repeats these checks and follows redirects itself. */
    @StringRes
    fun downloadUrl(text: String): Int? {
        val url = text.trim()
        if (url.isEmpty()) return R.string.invalid_required
        val scheme = url.substringBefore("://", "").lowercase()
        if (scheme != "http" && scheme != "https") return R.string.invalid_url_scheme
        if (url.any { it.isWhitespace() || it.isISOControl() }) return R.string.invalid_url_host
        val server = url.substringAfter("://").takeWhile { it !in "/?#\\" }
        if ('@' in server) return R.string.invalid_url_credentials
        val match = authority.matchEntire(server) ?: return R.string.invalid_url_host
        val port = match.groupValues[2]
        val host = match.groupValues[1].removeSurrounding("[", "]").trimEnd('.').lowercase()
        return when {
            port.isNotEmpty() && port.toInt() !in 1..65535 -> R.string.invalid_url_host
            host.isEmpty() || ".." in host -> R.string.invalid_url_host
            thisDevice(host) -> R.string.invalid_url_loopback
            else -> null
        }
    }

    private fun thisDevice(host: String): Boolean =
        host == "localhost" || host.endsWith(".localhost") || host == "::1" || host == "::" || host == "0.0.0.0" ||
            Regex("127(\\.[0-9]{1,3}){0,3}").matches(host) || host.startsWith("::ffff:127.")

    /** Stream links must be exactly the loopback address the engine binds, with a token. */
    fun isStreamUrl(url: String): Boolean = stream.matchEntire(url)?.let { it.groupValues[1].toInt() in 1..65535 } ?: false

    @StringRes
    fun magnet(text: String): Int? {
        val query = text.trim().takeIf { it.startsWith("magnet:?") }?.removePrefix("magnet:?") ?: return R.string.invalid_magnet
        val found = query.split('&').any { part ->
            val key = part.substringBefore('=')
            val value = part.substringAfter('=', "")
            (key == "xt" || key.startsWith("xt.")) && (v1.matches(value) || v2.matches(value))
        }
        return if (found) null else R.string.invalid_magnet
    }

    @StringRes
    fun sha256(text: String): Int? = if (text.isBlank() || hex64.matches(text.trim())) null else R.string.invalid_sha256

    @StringRes
    fun host(text: String): Int? = when {
        text.isBlank() -> R.string.invalid_required
        hostName.matches(text.trim()) -> null
        else -> R.string.invalid_host
    }

    @StringRes
    fun port(text: String): Int? = if ((text.trim().toIntOrNull() ?: 0) in 1..65535) null else R.string.invalid_port

    fun patterns(text: String): List<String> = text.lines().map { it.trim() }.filter { it.isNotEmpty() }

    @StringRes
    fun exclusions(text: String): Int? {
        val bad = patterns(text).any { p ->
            p.count { it == '[' } != p.count { it == ']' } || p.count { it == '{' } != p.count { it == '}' } ||
                ".." in p || p.startsWith("/") || p.startsWith("\\") || ':' in p
        }
        return if (bad) R.string.invalid_glob else null
    }

    @StringRes
    fun note(text: String): Int? = if (text.toByteArray().size <= NOTE_MAX) null else R.string.invalid_note_size
}
